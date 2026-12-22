use pretty_assertions::assert_eq;

use super::CommandSet;
use super::commands_schema;

#[test]
fn basic_commands_are_the_ones_chat_providers_answer() {
    let names = |commands| {
        commands_schema(commands)["properties"]
            .as_object()
            .expect("properties")
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };
    let mut basic = names(CommandSet::Basic);
    basic.sort();
    assert_eq!(basic, vec!["find", "open", "search_query"]);
    assert!(names(CommandSet::All).contains(&"weather".to_string()));
}
