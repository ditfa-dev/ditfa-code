use ditfa_api::SearchCommands;
use schemars::r#gen::SchemaSettings;
use serde_json::Map;
use serde_json::Value;

/// Which of the search commands the provider's endpoint answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandSet {
    All,
    /// `search_query`, `open` and `find`, which is what Chat Completions providers offer.
    Basic,
}

const BASIC_COMMANDS: [&str; 3] = ["search_query", "open", "find"];

pub(crate) fn commands_schema(commands: CommandSet) -> Value {
    let schema = SchemaSettings::draft2019_09()
        .with(|settings| {
            settings.inline_subschemas = true;
            settings.option_add_null_type = false;
        })
        .into_generator()
        .into_root_schema_for::<SearchCommands>();
    let schema = match serde_json::to_value(schema) {
        Ok(schema) => schema,
        Err(err) => panic!("search commands schema should serialize: {err}"),
    };
    let Value::Object(mut schema) = schema else {
        unreachable!("search commands schema must be an object");
    };

    let mut tool_schema = Map::new();
    for key in [
        "properties",
        "required",
        "type",
        "additionalProperties",
        "$defs",
        "definitions",
    ] {
        if let Some(value) = schema.remove(key) {
            tool_schema.insert(key.to_string(), value);
        }
    }
    if commands == CommandSet::Basic
        && let Some(Value::Object(properties)) = tool_schema.get_mut("properties")
    {
        properties.retain(|name, _| BASIC_COMMANDS.contains(&name.as_str()));
    }
    Value::Object(tool_schema)
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;
