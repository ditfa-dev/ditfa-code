use super::*;
use pretty_assertions::assert_eq;

const KEY: &str = "dt-secret";

fn gateway() -> DitfaAppGateway {
    DitfaAppGateway {
        base_url: "https://api.ditfa.com/api/v1".to_string(),
        context_window: Some(200_000),
    }
}

fn passed_through(args: &[&str]) -> Vec<OsString> {
    pass_app_args_through(args.iter().map(OsString::from))
}

#[test]
fn flags_after_the_app_name_reach_the_app() {
    assert_eq!(
        passed_through(&["ditfa", "claude", "-c", "--help"]),
        ["ditfa", "claude", "--", "-c", "--help"]
    );
    assert_eq!(
        passed_through(&["ditfa", "codex", "--", "exec"]),
        ["ditfa", "codex", "--", "exec"]
    );
    assert_eq!(
        passed_through(&["ditfa", "exec", "claude"]),
        ["ditfa", "exec", "claude"]
    );
    assert_eq!(passed_through(&["ditfa"]), ["ditfa"]);

    let parsed = AiAppCommand::parse_from(["claude", "--", "-c", "--help", "fix it"]);
    assert_eq!(parsed.args, ["-c", "--help", "fix it"]);
}

#[test]
fn the_key_is_never_on_a_command_line() {
    for app in [AiApp::Codex, AiApp::Claude, AiApp::Agy] {
        let launch = launch(app, &gateway(), KEY);
        assert!(
            !launch
                .args
                .iter()
                .any(|arg| arg.to_string_lossy().contains(KEY))
        );
    }
}

#[test]
fn codex_overrides_are_valid_toml() {
    let launch = launch(AiApp::Codex, &gateway(), KEY);
    let overrides: Vec<String> = launch
        .args
        .iter()
        .filter(|arg| *arg != "-c")
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let parsed: toml::Value = toml::from_str(&overrides.join("\n")).expect("valid TOML");
    assert_eq!(
        parsed,
        toml::toml! {
            model = "ditfa"
            model_provider = "ditfa_session"
            [model_providers.ditfa_session]
            name = "Ditfa"
            base_url = "https://api.ditfa.com/api/v1"
            model_catalog_url = "https://api.ditfa.com/api/v1/codex/models"
            wire_api = "responses"
            env_key = "DITFA_API_KEY"
            [features]
            api_key_model_discovery = true
        }
        .into()
    );
}

#[test]
fn settings_with_the_key_are_private_and_removed() {
    let home = tempfile::tempdir().expect("temporary home");
    let settings = launch(AiApp::Claude, &gateway(), KEY)
        .settings_file
        .expect("Claude Code gets a settings file");
    assert_eq!(
        settings["env"]["ANTHROPIC_BASE_URL"],
        "https://api.ditfa.com/api"
    );
    let file = private_file(home.path(), &settings).expect("write settings");
    let path = file.path().to_path_buf();
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("JSON");
    assert_eq!(written, settings);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    drop(file);
    assert!(!path.exists());
}
