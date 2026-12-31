use super::InstructionSourceGroup;
use super::build_config;
use super::is_non_empty_text_file;
use crate::RewriteProfile;
use crate::import_subagents_with_rewrite_profile;
use crate::invalid_data_error;
use ditfa_core_plugins::CommandDescriptionMode;
use ditfa_core_plugins::CommandMigrationProfile;
use ditfa_core_plugins::CommandRewriteProfile;
use ditfa_core_plugins::count_missing_commands_with_profile;
use ditfa_core_plugins::import_commands_with_profile;
use ditfa_core_plugins::missing_command_names_with_profile;
use serde_json::Value as JsonValue;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use toml::Value as TomlValue;

pub struct CodexSource;

impl CodexSource {
    pub const CONFIG_DIR: &'static str = ".codex";
    pub const MIGRATION_SOURCE: &'static str = "codex";
    pub const CONFIG_FILE: &'static str = "config.toml";
    pub const SESSIONS_DIR: &'static str = "sessions";
    pub const REWRITE_PROFILE: RewriteProfile =
        RewriteProfile::new("AGENTS.md", &["codex"]).with_case_sensitive_term_variants(&["Codex"]);

    pub fn effective_settings(
        _source_config_dir: &Path,
        source_settings: &Path,
    ) -> io::Result<Option<JsonValue>> {
        let Some(config) = read_config_toml(source_settings)? else {
            return Ok(None);
        };
        Ok(Some(toml_to_json(&config)))
    }

    pub fn build_config(settings: &JsonValue) -> io::Result<TomlValue> {
        build_config(settings, Self::append_config)
    }

    pub fn append_config(
        root: &mut toml::map::Map<String, TomlValue>,
        settings: &serde_json::Map<String, JsonValue>,
    ) {
        let Some(sandbox_mode) = settings.get("sandbox_mode").and_then(JsonValue::as_str) else {
            return;
        };
        if matches!(
            sandbox_mode,
            "read-only" | "workspace-write" | "danger-full-access"
        ) {
            root.insert(
                "sandbox_mode".to_string(),
                TomlValue::String(sandbox_mode.to_string()),
            );
        }
    }

    pub fn build_mcp_config(source_dir: &Path) -> io::Result<TomlValue> {
        let Some(config) = read_config_toml(&source_dir.join(Self::CONFIG_FILE))? else {
            return Ok(TomlValue::Table(Default::default()));
        };
        let Some(servers) = config.get("mcp_servers").and_then(TomlValue::as_table) else {
            return Ok(TomlValue::Table(Default::default()));
        };
        let mut migrated_servers = toml::map::Map::new();
        for (server_name, server) in servers {
            let Some(server) = server.as_table() else {
                continue;
            };
            if server.get("enabled").and_then(TomlValue::as_bool) == Some(false) {
                continue;
            }
            // Only stdio servers are portable; Codex's rmcp/http shapes are skipped.
            let Some(command) = server.get("command").and_then(TomlValue::as_str) else {
                continue;
            };
            let mut table = toml::map::Map::new();
            table.insert(
                "command".to_string(),
                TomlValue::String(command.to_string()),
            );
            if let Some(args) = server.get("args").and_then(TomlValue::as_array) {
                let args = args
                    .iter()
                    .filter_map(TomlValue::as_str)
                    .map(|arg| TomlValue::String(arg.to_string()))
                    .collect::<Vec<_>>();
                if !args.is_empty() {
                    table.insert("args".to_string(), TomlValue::Array(args));
                }
            }
            if let Some(env) = server.get("env").and_then(TomlValue::as_table) {
                let env = env
                    .iter()
                    .filter_map(|(key, value)| {
                        value
                            .as_str()
                            .map(|value| (key.clone(), TomlValue::String(value.to_string())))
                    })
                    .collect::<toml::map::Map<_, _>>();
                if !env.is_empty() {
                    table.insert("env".to_string(), TomlValue::Table(env));
                }
            }
            migrated_servers.insert(server_name.clone(), TomlValue::Table(table));
        }
        if migrated_servers.is_empty() {
            return Ok(TomlValue::Table(Default::default()));
        }
        let mut root = toml::map::Map::new();
        root.insert(
            "mcp_servers".to_string(),
            TomlValue::Table(migrated_servers),
        );
        Ok(TomlValue::Table(root))
    }

    pub fn repo_instruction_source_groups(
        _repo_root: &Path,
    ) -> io::Result<Vec<InstructionSourceGroup>> {
        // Codex reads the repository's AGENTS.md directly, which is already Ditfa's target file.
        Ok(Vec::new())
    }

    pub fn home_instruction_sources(external_agent_home: &Path) -> io::Result<Vec<PathBuf>> {
        let path = external_agent_home.join("AGENTS.md");
        Ok(is_non_empty_text_file(&path)?
            .then_some(path)
            .into_iter()
            .collect())
    }

    pub fn read_instruction_source(path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }

    pub fn import_subagents(source_agents: &Path, target_agents: &Path) -> io::Result<Vec<String>> {
        import_subagents_with_rewrite_profile(source_agents, target_agents, Self::REWRITE_PROFILE)
    }

    pub fn import_source_commands(
        source_commands: &Path,
        target_skills: &Path,
    ) -> io::Result<Vec<String>> {
        import_commands_with_profile(source_commands, target_skills, command_migration_profile())
    }

    pub fn count_missing_source_commands(
        source_commands: &Path,
        target_skills: &Path,
    ) -> io::Result<usize> {
        count_missing_commands_with_profile(
            source_commands,
            target_skills,
            command_migration_profile(),
        )
    }

    pub fn missing_source_command_names(
        source_commands: &Path,
        target_skills: &Path,
    ) -> io::Result<Vec<String>> {
        missing_command_names_with_profile(
            source_commands,
            target_skills,
            command_migration_profile(),
        )
    }

    pub fn hook_event_names(_source_dir: &Path, _target_hooks: &Path) -> io::Result<Vec<String>> {
        // Codex hooks live in config.toml with a different event model; skipping is intentional.
        Ok(Vec::new())
    }

    pub fn import_hooks(_source_dir: &Path, _target_hooks: &Path) -> io::Result<bool> {
        Ok(false)
    }
}

fn command_migration_profile() -> CommandMigrationProfile {
    CommandMigrationProfile::new(
        CommandRewriteProfile::new(
            CodexSource::REWRITE_PROFILE.doc_file_name(),
            CodexSource::REWRITE_PROFILE.term_variants(),
        )
        .with_case_sensitive_term_variants(
            CodexSource::REWRITE_PROFILE.case_sensitive_term_variants(),
        ),
        CommandDescriptionMode::RequireFrontmatter,
    )
}

fn read_config_toml(path: &Path) -> io::Result<Option<TomlValue>> {
    if !path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path)?;
    toml::from_str(&raw)
        .map(Some)
        .map_err(|err| invalid_data_error(format!("invalid Codex config: {err}")))
}

fn toml_to_json(value: &TomlValue) -> JsonValue {
    match value {
        TomlValue::String(value) => JsonValue::String(value.clone()),
        TomlValue::Integer(value) => JsonValue::from(*value),
        TomlValue::Float(value) => serde_json::Number::from_f64(*value)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        TomlValue::Boolean(value) => JsonValue::Bool(*value),
        TomlValue::Datetime(value) => JsonValue::String(value.to_string()),
        TomlValue::Array(items) => JsonValue::Array(items.iter().map(toml_to_json).collect()),
        TomlValue::Table(table) => JsonValue::Object(
            table
                .iter()
                .map(|(key, value)| (key.clone(), toml_to_json(value)))
                .collect(),
        ),
    }
}

#[cfg(test)]
#[path = "codex_tests.rs"]
mod tests;
