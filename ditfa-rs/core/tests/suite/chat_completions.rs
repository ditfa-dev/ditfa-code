//! Pins what a model behind a `chat` provider receives during a tool loop.

use anyhow::Result;
use core_test_support::responses::sse_response;
use core_test_support::skip_if_no_network;
use core_test_support::test_ditfa::TestDitfaHarness;
use core_test_support::test_ditfa::test_ditfa;
use ditfa_model_provider_info::WireApi;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;
use wiremock::Mock;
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
