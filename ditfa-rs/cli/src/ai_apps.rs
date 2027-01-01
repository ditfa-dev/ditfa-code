//! `ditfa codex`, `ditfa claude` and `ditfa agy`: open another AI app on the
//! user's Ditfa models for one session.
//!
//! The app's saved settings are never changed. The key comes from the stored
//! Ditfa sign-in and is never put on a command line, where every process on
//! the computer could read it. The same settings, applied for good, are
//! written by "Integrations > AI models" on chat.ditfa.com.

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use clap::Parser;
use ditfa_login::DitfaAppGateway;
use ditfa_login::DitfaAuth;
use ditfa_login::ditfa_app_gateway;
use ditfa_utils_cli::CliConfigOverrides;
use serde_json::Value;
use serde_json::json;

use crate::exit_status::handle_exit_status;
use crate::login::load_config_or_exit;

/// The model name that stands for "the model Ditfa picks for this account".
const AUTO_MODEL: &str = "ditfa";
const KEY_ENV_VAR: &str = "DITFA_API_KEY";
/// What the apps assume when the model does not say how much it can hold.
const DEFAULT_CONTEXT_WINDOW: u64 = 128_000;

#[derive(Debug, Parser)]
pub struct AiAppCommand {
    /// Everything after the app's name goes to the app as it is.
    #[arg(value_name = "ARGS", allow_hyphen_values = true, last = true)]
    args: Vec<OsString>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiApp {
    Codex,
    Claude,
    Agy,
}

impl AiApp {
    /// The command a user types, both for the app itself and after `ditfa`.
    pub fn command(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Agy => "agy",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Agy => "Antigravity CLI",
        }
    }
}

/// Puts `--` after the app's name, so flags both programs know (`-c`, `-m`,
/// `--help`) reach the app instead of being read by `ditfa`.
pub fn pass_app_args_through(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut args: Vec<OsString> = args.into_iter().collect();
    let is_app = args.get(1).is_some_and(|name| {
        [AiApp::Codex, AiApp::Claude, AiApp::Agy]
            .iter()
            .any(|app| name == app.command())
    });
    if is_app && args.get(2).is_none_or(|arg| arg != "--") {
        args.insert(2, "--".into());
    }
    args
}

/// How one app is started: its own arguments, then the user's.
#[derive(Debug, PartialEq, Eq)]
struct Launch {
    args: Vec<OsString>,
    env: Vec<(&'static str, String)>,
    /// Settings that hold the key, so they go through a private file.
    settings_file: Option<Value>,
}

fn launch(app: AiApp, gateway: &DitfaAppGateway, api_key: &str) -> Launch {
    let base_url = &gateway.base_url;
    let context_window = gateway.context_window.unwrap_or(DEFAULT_CONTEXT_WINDOW);
    match app {
        AiApp::Codex => {
            // A name of its own: the user's config may already have a provider called `ditfa`.
            let provider = "model_providers.ditfa_session";
            let overrides = [
                format!("model=\"{AUTO_MODEL}\""),
                "model_provider=\"ditfa_session\"".to_string(),
                format!("{provider}.name=\"Ditfa\""),
                format!("{provider}.base_url=\"{base_url}\""),
                format!("{provider}.model_catalog_url=\"{base_url}/codex/models\""),
                format!("{provider}.wire_api=\"responses\""),
                format!("{provider}.env_key=\"{KEY_ENV_VAR}\""),
                // With `env_key`, Codex reads the model list only when this is on.
                "features.api_key_model_discovery=true".to_string(),
            ];
            Launch {
                args: overrides
                    .into_iter()
                    .flat_map(|value| ["-c".into(), value.into()])
                    .collect(),
                env: vec![(KEY_ENV_VAR, api_key.to_string())],
                settings_file: None,
            }
        }
        AiApp::Claude => {
            let auto = || AUTO_MODEL.to_string();
            let env = vec![
                // Claude Code adds `/v1` itself.
                (
                    "ANTHROPIC_BASE_URL",
                    base_url.trim_end_matches("/v1").to_string(),
                ),
                ("ANTHROPIC_AUTH_TOKEN", api_key.to_string()),
                // A key of another company would otherwise be sent along.
                ("ANTHROPIC_API_KEY", String::new()),
                ("ANTHROPIC_CUSTOM_MODEL_OPTION", auto()),
                ("ANTHROPIC_DEFAULT_HAIKU_MODEL", auto()),
                ("ANTHROPIC_DEFAULT_SONNET_MODEL", auto()),
                ("ANTHROPIC_DEFAULT_OPUS_MODEL", auto()),
                ("ANTHROPIC_DEFAULT_FABLE_MODEL", auto()),
                ("CLAUDE_CODE_MAX_CONTEXT_TOKENS", context_window.to_string()),
                ("CLAUDE_CODE_USE_BEDROCK", "0".to_string()),
                ("CLAUDE_CODE_USE_VERTEX", "0".to_string()),
            ];
            let settings_env: serde_json::Map<String, Value> = env
                .iter()
                .map(|(name, value)| (name.to_string(), value.clone().into()))
                .collect();
            Launch {
                args: Vec::new(),
                // Both ways are needed: values in the user's own settings win over variables, and in a
                // terminal of Claude's desktop app variables win over every settings file.
                env,
                settings_file: Some(json!({ "model": AUTO_MODEL, "env": settings_env })),
            }
        }
        AiApp::Agy => {
            let settings = json!({
                "modelProvider": "gemini",
                "customModelsConfig": { "customModels": { AUTO_MODEL: {
                    "modelName": format!("gemini-api://{AUTO_MODEL}"),
                    "label": "Ditfa",
                    "maxTokens": context_window,
                    // The API's own tool calls; agy's default writes them as XML in the text.
                    "toolFormatterType": "TOOL_FORMATTER_TYPE_NONE",
                }}}
            });
            Launch {
                args: vec![
                    "--settings".into(),
                    settings.to_string().into(),
                    "--model".into(),
                    AUTO_MODEL.into(),
                ],
                env: vec![
                    ("GEMINI_API_KEY", api_key.to_string()),
                    ("GOOGLE_GEMINI_BASE_URL", format!("{base_url}/gemini")),
                ],
                settings_file: None,
            }
        }
    }
}

/// The app's program on `PATH`. npm installs `.cmd` files on Windows, which a
/// bare name does not find there.
fn find_program(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    let extensions: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd"]
    } else {
        &[""]
    };
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| {
            extensions
                .iter()
                .map(move |ext| dir.join(format!("{name}{ext}")))
        })
        .find(|candidate| candidate.is_file())
}

/// Written with access for the owner only, next to the stored sign-in, and
/// removed when the app closes.
fn private_file(ditfa_home: &Path, settings: &Value) -> std::io::Result<tempfile::NamedTempFile> {
    let mut file = tempfile::Builder::new()
        .prefix("session-")
        .suffix(".json")
        .tempfile_in(ditfa_home)?;
    file.write_all(settings.to_string().as_bytes())?;
    file.flush()?;
    Ok(file)
}

pub async fn run_ai_app(
    app: AiApp,
    command: AiAppCommand,
    config_overrides: CliConfigOverrides,
) -> anyhow::Result<()> {
    let name = app.command();
    let label = app.label();
    let Some(program) = find_program(name, &std::env::var_os("PATH").unwrap_or_default()) else {
        anyhow::bail!(
            "{label} was not found: no `{name}` on your PATH. Install it, or if you already have it, open a terminal where `{name}` runs (with nvm, switch to the Node version it was installed with), then run `ditfa {name}` again."
        );
    };

    let config = load_config_or_exit(config_overrides).await;
    let auth = DitfaAuth::from_auth_storage(
        &config.ditfa_home,
        config.cli_auth_credentials_store_mode,
        Some(&config.chatgpt_base_url),
        config.auth_keyring_backend_kind(),
        &config.auth_route_config(),
    )
    .await?;
    let Some(api_key) = auth.as_ref().and_then(DitfaAuth::api_key) else {
        anyhow::bail!("Sign in to Ditfa first: ditfa login");
    };
    let gateway = ditfa_app_gateway(api_key).await?;

    let launch = launch(app, &gateway, api_key);
    let mut child = tokio::process::Command::new(program);
    child.args(launch.args).envs(launch.env);
    let settings_file = launch
        .settings_file
        .map(|settings| private_file(&config.ditfa_home, &settings))
        .transpose()?;
    if let Some(file) = &settings_file {
        child.arg("--settings").arg(file.path());
    }
    let mut child = child.args(command.args).spawn()?;
    let status = loop {
        tokio::select! {
            biased;
            // Ctrl-C belongs to the app; leaving here would drop its terminal and keep the file.
            _ = tokio::signal::ctrl_c() => {}
            status = child.wait() => break status?,
        }
    };
    // `handle_exit_status` exits the process, which skips destructors.
    drop(settings_file);
    handle_exit_status(status)
}

#[cfg(test)]
#[path = "ai_apps_tests.rs"]
mod tests;
