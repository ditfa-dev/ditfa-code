//! Model catalogs from OpenAI-compatible `GET /models` listings.
//!
//! Hosted chat providers such as Ditfa answer `/models` with
//! `{"object":"list","data":[{"id":…}]}` rather than the full catalog format.
//! Each entry becomes a pickable model with generic metadata, refined by the
//! optional fields Ditfa includes (`name`, `description`, `context_window`,
//! `supports_vision`, `supports_reasoning_replay`, `supports_parallel_tool_calls`,
//! `supports_reasoning_effort`, `available`, `default`).

use ditfa_protocol::openai_models::InputModality;
use ditfa_protocol::openai_models::ModelInfo;
use ditfa_protocol::openai_models::ModelVisibility;
use ditfa_protocol::openai_models::ReasoningEffort;
use ditfa_protocol::openai_models::ReasoningEffortPreset;
use serde::Deserialize;
use serde_json::Value;

use crate::model_info::generic_model_info;

/// Context window assumed when the listing does not state one.
const DEFAULT_CONTEXT_WINDOW: i64 = 128_000;

#[derive(Deserialize)]
struct Listing {
    #[serde(alias = "models")]
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default, alias = "display_name")]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default, alias = "contextWindow")]
    context_window: Option<Value>,
    #[serde(default, alias = "supportsVision")]
    supports_vision: Option<bool>,
    #[serde(default, alias = "supportsReasoningReplay")]
    supports_reasoning_replay: Option<bool>,
    #[serde(default, alias = "supportsParallelToolCalls")]
    supports_parallel_tool_calls: Option<bool>,
    #[serde(default, alias = "supportsReasoningEffort")]
    supports_reasoning_effort: Option<bool>,
    /// `false` for a model the account's plan does not include.
    #[serde(default)]
    available: Option<bool>,
    #[serde(default, alias = "isDefault", alias = "default")]
    is_default: Option<bool>,
}

/// The efforts a Chat Completions request can ask for.
fn reasoning_efforts() -> Vec<ReasoningEffortPreset> {
    [
        (ReasoningEffort::Low, "Faster, with less thinking"),
        (ReasoningEffort::Medium, "Balances speed and thinking"),
        (ReasoningEffort::High, "Thinks longer about hard problems"),
    ]
    .map(|(effort, description)| ReasoningEffortPreset {
        effort,
        description: description.to_string(),
    })
    .to_vec()
}

/// Token count from a number or a label such as `"128k"` or `"1M"`.
fn parse_context_window(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => {
            let text = text.trim().to_ascii_lowercase();
            let (digits, scale) = match text.chars().last()? {
                'k' => (&text[..text.len() - 1], 1_000.0),
                'm' => (&text[..text.len() - 1], 1_000_000.0),
                _ => (text.as_str(), 1.0),
            };
            let tokens = digits.trim().parse::<f64>().ok()? * scale;
            (tokens >= 1.0).then_some(tokens as i64)
        }
        _ => None,
    }
    .filter(|tokens| *tokens > 0)
}

/// Parses an OpenAI-compatible listing. Returns `None` when `body` is not one.
pub fn models_from_compatible_listing(body: &[u8]) -> Option<Vec<ModelInfo>> {
    let listing: Listing = serde_json::from_slice(body).ok()?;
    let mut entries: Vec<Entry> = listing
        .data
        .into_iter()
        .filter(|entry| !entry.id.trim().is_empty())
        .collect();
    // The default model leads the list when the plan has it; otherwise the server's order stands.
    entries
        .sort_by_key(|entry| !entry.is_default.unwrap_or(false) || entry.available == Some(false));
    Some(
        entries
            .into_iter()
            .enumerate()
            .map(|(index, entry)| {
                let mut model = generic_model_info(&entry.id);
                if let Some(name) = entry.name.filter(|name| !name.trim().is_empty()) {
                    model.display_name = name;
                }
                model.description = entry.description.filter(|text| !text.trim().is_empty());
                model.visibility = if entry.available == Some(false) {
                    ModelVisibility::Hide
                } else {
                    ModelVisibility::List
                };
                model.priority = i32::try_from(index).unwrap_or(i32::MAX);
                let context_window = entry
                    .context_window
                    .as_ref()
                    .and_then(parse_context_window)
                    .unwrap_or(DEFAULT_CONTEXT_WINDOW);
                model.context_window = Some(context_window);
                model.max_context_window = Some(context_window);
                if entry.supports_vision == Some(false) {
                    model.input_modalities = vec![InputModality::Text];
                }
                model.supports_reasoning_replay = entry.supports_reasoning_replay.unwrap_or(false);
                model.supports_parallel_tool_calls =
                    entry.supports_parallel_tool_calls.unwrap_or(false);
                if entry.supports_reasoning_effort == Some(true) {
                    model.supported_reasoning_levels = reasoning_efforts();
                    model.default_reasoning_level = Some(ReasoningEffort::Medium);
                }
                model.used_fallback_model_metadata = false;
                model
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn ditfa_listing_becomes_a_pickable_catalog() {
        let body = br#"{"object":"list","data":[
            {"id":"helixfa-pro","object":"model","name":"Helixfa Pro","context_window":"200k"},
            {"id":"helixfa-flash","object":"model","name":"Helixfa Flash","is_default":true,
             "supports_vision":false,"description":"Fast"}
        ]}"#;
        let models = models_from_compatible_listing(body).expect("listing");
        let summary: Vec<(&str, &str, i32, Option<i64>)> = models
            .iter()
            .map(|m| {
                (
                    m.slug.as_str(),
                    m.display_name.as_str(),
                    m.priority,
                    m.context_window,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("helixfa-flash", "Helixfa Flash", 0, Some(128_000)),
                ("helixfa-pro", "Helixfa Pro", 1, Some(200_000)),
            ]
        );
        assert_eq!(models[0].input_modalities, vec![InputModality::Text]);
        assert_eq!(models[0].description.as_deref(), Some("Fast"));
        assert_eq!(models[0].visibility, ModelVisibility::List);
        assert!(!models[0].used_fallback_model_metadata);
    }

    #[test]
    fn reasoning_replay_is_opt_in() {
        let body = br#"{"data":[
            {"id":"unset"},
            {"id":"null","supports_reasoning_replay":null},
            {"id":"snake","supports_reasoning_replay":true},
            {"id":"camel","supportsReasoningReplay":true}
        ]}"#;
        let models = models_from_compatible_listing(body).expect("listing");
        let replay: Vec<(&str, bool)> = models
            .iter()
            .map(|m| (m.slug.as_str(), m.supports_reasoning_replay))
            .collect();
        assert_eq!(
            replay,
            vec![
                ("unset", false),
                ("null", false),
                ("snake", true),
                ("camel", true),
            ]
        );
    }

    #[test]
    fn plan_and_abilities_come_from_the_listing() {
        let body = br#"{"data":[
            {"id":"plain"},
            {"id":"locked","available":false},
            {"id":"able","default":true,"available":true,
             "supports_parallel_tool_calls":true,"supports_reasoning_effort":true},
            {"id":"locked-default","default":true,"available":false}
        ]}"#;
        let models = models_from_compatible_listing(body).expect("listing");
        let abilities: Vec<(&str, ModelVisibility, bool, usize, Option<ReasoningEffort>)> = models
            .iter()
            .map(|m| {
                (
                    m.slug.as_str(),
                    m.visibility,
                    m.supports_parallel_tool_calls,
                    m.supported_reasoning_levels.len(),
                    m.default_reasoning_level.clone(),
                )
            })
            .collect();
        assert_eq!(
            abilities,
            vec![
                (
                    "able",
                    ModelVisibility::List,
                    true,
                    3,
                    Some(ReasoningEffort::Medium)
                ),
                ("plain", ModelVisibility::List, false, 0, None),
                ("locked", ModelVisibility::Hide, false, 0, None),
                ("locked-default", ModelVisibility::Hide, false, 0, None),
            ]
        );
    }

    #[test]
    fn full_catalogs_are_not_mistaken_for_listings() {
        assert!(models_from_compatible_listing(br#"{"models":[{"slug":"x"}]}"#).is_none());
    }

    #[test]
    fn context_window_labels() {
        assert_eq!(parse_context_window(&Value::from("128k")), Some(128_000));
        assert_eq!(parse_context_window(&Value::from("1M")), Some(1_000_000));
        assert_eq!(parse_context_window(&Value::from(32_768)), Some(32_768));
        assert_eq!(parse_context_window(&Value::from("n/a")), None);
    }
}
