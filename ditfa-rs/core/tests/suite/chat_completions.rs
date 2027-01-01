//! Pins what a model behind a `chat` provider receives during a tool loop.

use anyhow::Result;
use core_test_support::responses::sse_response;
use core_test_support::skip_if_no_network;
use core_test_support::test_ditfa::TestDitfaHarness;
use core_test_support::test_ditfa::test_ditfa;
use core_test_support::wait_for_event;
use ditfa_model_provider_info::WireApi;
use ditfa_protocol::protocol::EventMsg;
use ditfa_protocol::protocol::Op;
use ditfa_protocol::user_input::UserInput;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;
use wiremock::Mock;
use wiremock::Request;
use wiremock::ResponseTemplate;
use wiremock::matchers::method;
use wiremock::matchers::path_regex;

const PATCH: &str = "*** Begin Patch\n*** Add File: created.txt\n+hello\n*** End Patch";

fn chat_sse(chunks: &[Value]) -> String {
    let frames: String = chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .collect();
    format!("{frames}data: [DONE]\n\n")
}

/// Runs one turn in which the model edits a file and then answers. Returns both request bodies.
async fn edit_turn(supports_reasoning_replay: bool) -> Result<Vec<Value>> {
    let builder = test_ditfa()
        .with_model_info_override("gpt-5.4", move |model| {
            model.apply_patch_tool_type = None;
            model.supports_reasoning_replay = supports_reasoning_replay;
        })
        .with_config(|config| {
            config.model_provider.name = "Test chat server".to_string();
            config.model_provider.wire_api = WireApi::Chat;
            config.model_provider.supports_websockets = false;
        });
    let harness = Box::pin(TestDitfaHarness::with_auto_env_builder(builder)).await?;

    let arguments = json!({ "input": PATCH }).to_string();
    let bodies = [
        chat_sse(&[
            json!({ "id": "c1", "choices": [{ "delta": { "reasoning_content": "Add it." } }] }),
            json!({ "id": "c1", "choices": [{
                "delta": { "tool_calls": [{
                    "index": 0,
                    "id": "call_1",
                    "function": { "name": "apply_patch", "arguments": arguments },
                }] },
                "finish_reason": "tool_calls",
            }] }),
        ]),
        chat_sse(&[json!({ "id": "c2", "choices": [{
            "delta": { "content": "Done." },
            "finish_reason": "stop",
        }] })]),
    ];
    for body in bodies {
        Mock::given(method("POST"))
            .and(path_regex(".*/chat/completions$"))
            .respond_with(sse_response(body))
            .up_to_n_times(1)
            .expect(1)
            .mount(harness.server())
            .await;
    }

    harness.test().submit_turn("create the file").await?;
    assert_eq!(harness.read_file_text("created.txt").await?, "hello\n");

    let requests = harness.server().received_requests().await;
    requests
        .unwrap_or_default()
        .iter()
        .filter(|request| request.url.path().ends_with("/chat/completions"))
        .map(|request| Ok(serde_json::from_slice(&request.body)?))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chat_model_edits_with_apply_patch_and_keeps_its_history() -> Result<()> {
    skip_if_no_network!(Ok(()));

    for supports_reasoning_replay in [false, true] {
        let requests = edit_turn(supports_reasoning_replay).await?;
        assert_eq!(requests.len(), 2);

        let apply_patch = requests[0]["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|tool| tool["function"]["name"] == "apply_patch")
            .expect("apply_patch should be offered");
        assert_eq!(
            apply_patch["function"]["description"],
            "The `apply_patch` tool can be used to edit files.\n\nPass the raw tool input as the `input` string argument."
        );

        let messages = |request: &Value| request["messages"].as_array().cloned().expect("messages");
        let (first, second) = (messages(&requests[0]), messages(&requests[1]));
        assert_eq!(second.len(), first.len() + 2);
        assert_eq!(second[..first.len()], first[..]);

        let mut assistant = json!({
            "role": "assistant",
            "content": null,
            "tool_calls": [{
                "id": "call_1",
                "type": "function",
                "function": {
                    "name": "apply_patch",
                    "arguments": json!({ "input": PATCH }).to_string(),
                },
            }],
        });
        if supports_reasoning_replay {
            assistant["reasoning_content"] = "Add it.".into();
        }
        assert_eq!(second[first.len()], assistant);
        assert_eq!(second[first.len() + 1]["role"], "tool");
        assert_eq!(second[first.len() + 1]["tool_call_id"], "call_1");
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unknown_chat_model_warns_about_the_substitute() -> Result<()> {
    skip_if_no_network!(Ok(()));

    let builder = test_ditfa()
        .with_model("no-such-model")
        .with_config(|config| {
            config.model_provider.name = "Test chat server".to_string();
            config.model_provider.wire_api = WireApi::Chat;
            config.model_provider.supports_websockets = false;
        });
    let harness = Box::pin(TestDitfaHarness::with_auto_env_builder(builder)).await?;
    Mock::given(method("GET"))
        .and(path_regex(".*/models$"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": "real-model" }] })),
        )
        .with_priority(1)
        .mount(harness.server())
        .await;
    Mock::given(method("POST"))
        .and(path_regex(".*/chat/completions$"))
        .respond_with(|request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
            if body["model"] == "real-model" {
                sse_response(chat_sse(&[json!({ "id": "c1", "choices": [{
                    "delta": { "content": "Done." },
                    "finish_reason": "stop",
                }] })]))
            } else {
                ResponseTemplate::new(404)
                    .set_body_json(json!({ "error": { "code": "model_not_found" } }))
            }
        })
        .mount(harness.server())
        .await;

    let ditfa = &harness.test().ditfa;
    ditfa
        .submit(Op::UserInput {
            items: vec![UserInput::Text {
                text: "hi".to_string(),
                text_elements: Vec::new(),
            }],
            final_output_json_schema: None,
            responsesapi_client_metadata: None,
            additional_context: Default::default(),
            thread_settings: Default::default(),
        })
        .await?;

    let warning = wait_for_event(ditfa, |event| {
        matches!(event, EventMsg::Warning(warning) if warning.message.contains("no-such-model"))
    })
    .await;
    let EventMsg::Warning(warning) = warning else {
        unreachable!("wait_for_event returned another event");
    };
    assert_eq!(
        warning.message,
        "Model `no-such-model` is not available from this provider, so `real-model` was used instead. Check the model name you chose."
    );
    wait_for_event(ditfa, |event| matches!(event, EventMsg::TurnComplete(_))).await;
    Ok(())
}
