use super::*;
use pretty_assertions::assert_eq;
use std::path::Path;
use tempfile::TempDir;

fn write_config(root: &Path, contents: &str) -> std::path::PathBuf {
    let path = root.join("config.toml");
    std::fs::write(&path, contents).expect("config");
    path
}

#[test]
fn converts_codex_config_sandbox_mode() {
    let root = TempDir::new().expect("tempdir");
    let config_path = write_config(
        root.path(),
        "sandbox_mode = \"workspace-write\"\nmodel = \"gpt-5\"\n",
    );

    let settings = CodexSource::effective_settings(root.path(), &config_path)
        .expect("settings")
        .expect("settings present");
    let migrated = CodexSource::build_config(&settings).expect("build config");

    assert_eq!(
        migrated,
        toml::Value::Table(
            [(
                "sandbox_mode".to_string(),
                toml::Value::String("workspace-write".to_string()),
            )]
            .into_iter()
            .collect()
        )
    );
}

#[test]
fn ignores_unknown_codex_sandbox_mode() {
    let root = TempDir::new().expect("tempdir");
    let config_path = write_config(root.path(), "sandbox_mode = \"custom\"\n");

    let settings = CodexSource::effective_settings(root.path(), &config_path)
        .expect("settings")
        .expect("settings present");
    let migrated = CodexSource::build_config(&settings).expect("build config");

    assert_eq!(migrated, toml::Value::Table(Default::default()));
}

#[test]
fn migrates_codex_stdio_mcp_servers() {
    let root = TempDir::new().expect("tempdir");
    write_config(
        root.path(),
        "sandbox_mode = \"read-only\"\n\
         [mcp_servers.docs]\n\
         command = \"npx\"\n\
         args = [\"-y\", \"docs-server\"]\n\
         [mcp_servers.docs.env]\n\
         DOCS_TOKEN = \"unused\"\n\
         [mcp_servers.disabled]\n\
         command = \"old\"\n\
         enabled = false\n\
         [mcp_servers.remote]\n\
         url = \"https://example.test/mcp\"\n",
    );

    let migrated = CodexSource::build_mcp_config(root.path()).expect("mcp config");
    let servers = migrated
        .get("mcp_servers")
        .and_then(toml::Value::as_table)
        .expect("mcp servers");
    assert_eq!(
        servers.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["docs"]
    );
    let docs = servers["docs"].as_table().expect("docs table");
    assert_eq!(
        docs.get("command").and_then(toml::Value::as_str),
        Some("npx")
    );
    assert_eq!(
        docs.get("args")
            .and_then(toml::Value::as_array)
            .map(|args| args
                .iter()
                .filter_map(toml::Value::as_str)
                .collect::<Vec<_>>()),
        Some(vec!["-y", "docs-server"])
    );
    assert_eq!(
        docs.get("env")
            .and_then(toml::Value::as_table)
            .and_then(|env| env.get("DOCS_TOKEN"))
            .and_then(toml::Value::as_str),
        Some("unused")
    );
}

#[test]
fn missing_codex_config_yields_no_settings_or_mcp() {
    let root = TempDir::new().expect("tempdir");
    let config_path = root.path().join("config.toml");

    assert_eq!(
        CodexSource::effective_settings(root.path(), &config_path).expect("settings"),
        None
    );
    assert_eq!(
        CodexSource::build_mcp_config(root.path()).expect("mcp config"),
        toml::Value::Table(Default::default())
    );
}
