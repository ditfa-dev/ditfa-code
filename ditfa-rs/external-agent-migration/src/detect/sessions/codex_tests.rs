use super::*;
use crate::migration_source::ExternalAgentSource;
use crate::sessions::ExternalAgentSessionMigration;
use crate::sessions::prepare_validated_session_import;
use pretty_assertions::assert_eq;
use serde_json::Value as JsonValue;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use tempfile::TempDir;

const SESSION_ID: &str = "01a28352-6a75-7881-a534-d414c7289317";

fn session_meta(cwd: &Path) -> JsonValue {
    serde_json::json!({
        "timestamp": "2026-12-17T09:25:44.480Z",
        "type": "session_meta",
        "payload": {
            "session_id": SESSION_ID,
            "id": SESSION_ID,
            "cwd": cwd,
        },
    })
}

fn response_message(role: &str, block_type: &str, text: &str) -> JsonValue {
    serde_json::json!({
        "timestamp": "2026-12-17T09:25:45.000Z",
        "type": "response_item",
        "payload": {
            "type": "message",
            "role": role,
            "content": [{"type": block_type, "text": text}],
        },
    })
}

fn session_records(cwd: &Path) -> Vec<JsonValue> {
    vec![
        session_meta(cwd),
        serde_json::json!({
            "timestamp": "2026-12-17T09:25:44.500Z",
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "developer",
                "content": [{"type": "input_text", "text": "system instructions"}],
            },
        }),
        response_message(
            "user",
            "input_text",
            "# AGENTS.md instructions\n\n<INSTRUCTIONS>repo rules</INSTRUCTIONS>",
        ),
        response_message("user", "input_text", "first request"),
        serde_json::json!({
            "timestamp": "2026-12-17T09:25:45.000Z",
            "type": "event_msg",
            "payload": {"type": "user_message", "message": "first request"},
        }),
        serde_json::json!({
            "timestamp": "2026-12-17T09:25:45.000Z",
            "type": "turn_context",
            "payload": {"cwd": cwd},
        }),
        response_message("assistant", "output_text", "first answer"),
    ]
}

fn jsonl(records: &[JsonValue]) -> String {
    records
        .iter()
        .map(JsonValue::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn write_session(
    external_agent_home: &Path,
    project_root: &Path,
    file_name: &str,
    compressed: bool,
) -> PathBuf {
    let session_dir = external_agent_home.join("sessions/2026/12/17");
    fs::create_dir_all(project_root).expect("project root");
    fs::create_dir_all(&session_dir).expect("sessions dir");
    let path = session_dir.join(file_name);
    let contents = jsonl(&session_records(project_root));
    if compressed {
        fs::write(
            &path,
            zstd::encode_all(contents.as_bytes(), 3).expect("compress"),
        )
        .expect("session");
    } else {
        fs::write(&path, contents).expect("session");
    }
    path
}

#[test]
fn detects_codex_sessions_from_plain_jsonl() {
    let root = TempDir::new().expect("tempdir");
    let external_agent_home = root.path().join(".codex");
    let project_root = root.path().join("repo");
    let session_path = write_session(
        &external_agent_home,
        &project_root,
        &format!("rollout-2026-12-17T09-25-44-{SESSION_ID}.jsonl"),
        false,
    );

    let sessions = detect_recent_codex_sessions(&external_agent_home, root.path()).expect("detect");

    assert_eq!(
        sessions,
        vec![ExternalAgentSessionMigration {
            path: session_path,
            cwd: project_root,
            title: Some("first request".to_string()),
        }]
    );
}

#[test]
fn detects_and_imports_zstd_codex_sessions() {
    let root = TempDir::new().expect("tempdir");
    let external_agent_home = root.path().join(".codex");
    let project_root = root.path().join("repo");
    let ditfa_home = root.path().join(".ditfa");
    let session_path = write_session(
        &external_agent_home,
        &project_root,
        &format!("rollout-2026-12-17T09-25-44-{SESSION_ID}.jsonl.zst"),
        true,
    );

    let sessions = detect_recent_codex_sessions(&external_agent_home, &ditfa_home).expect("detect");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].path, session_path);
    assert_eq!(sessions[0].cwd, project_root);
    assert_eq!(sessions[0].title.as_deref(), Some("first request"));

    let pending = prepare_validated_session_import(&ditfa_home, sessions[0].clone())
        .expect("prepare")
        .expect("pending import");
    assert_eq!(pending.session.cwd, project_root);
    assert_eq!(
        pending.session.first_user_message.as_deref(),
        Some("first request")
    );
    let visible_events = pending
        .session
        .rollout_items
        .iter()
        .filter_map(|item| match item {
            ditfa_protocol::protocol::RolloutItem::EventMsg(
                ditfa_protocol::protocol::EventMsg::UserMessage(event),
            ) => Some(event.message.as_str()),
            ditfa_protocol::protocol::RolloutItem::EventMsg(
                ditfa_protocol::protocol::EventMsg::AgentMessage(event),
            ) => Some(event.message.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(visible_events, vec!["first request", "first answer"]);
}

#[test]
fn skips_codex_sessions_without_existing_cwd() {
    let root = TempDir::new().expect("tempdir");
    let external_agent_home = root.path().join(".codex");
    let missing_cwd = root.path().join("missing");
    write_session(
        &external_agent_home,
        &missing_cwd,
        &format!("rollout-2026-12-17T09-25-44-{SESSION_ID}.jsonl"),
        false,
    );
    fs::remove_dir_all(&missing_cwd).expect("remove cwd");

    assert!(
        detect_recent_codex_sessions(&external_agent_home, root.path())
            .expect("detect")
            .is_empty()
    );
}

#[test]
fn routes_migration_source_names() {
    assert_eq!(
        ExternalAgentSource::from_migration_source(Some("codex")),
        ExternalAgentSource::Codex
    );
    assert_eq!(
        ExternalAgentSource::from_migration_source(Some("CODEX")),
        ExternalAgentSource::Codex
    );
    assert_eq!(
        ExternalAgentSource::from_migration_source(Some("cursor")),
        ExternalAgentSource::Cur
    );
    assert_eq!(
        ExternalAgentSource::from_migration_source(Some("unknown")),
        ExternalAgentSource::Cla
    );
    assert_eq!(
        ExternalAgentSource::from_migration_source(None),
        ExternalAgentSource::Cla
    );
}
