//! Maintainers can inspect the generated Parley-vous command binding in source control.
#![forbid(unsafe_code)]

#[test]
fn generated_binding_identifies_the_parley_vous_emitter() -> std::io::Result<()> {
    let source = std::fs::read_to_string("src/generated.rs").map_err(|error| {
        std::io::Error::new(
            error.kind(),
            format!("cannot read src/generated.rs: {error}"),
        )
    })?;
    assert!(
        source.lines().next().is_some_and(|header| {
            header.contains("wesley-cli-rust") && header.contains("--parley-vous")
        }),
        "src/generated.rs should identify wesley-cli-rust --parley-vous"
    );
    Ok(())
}

#[test]
fn binding_matches_wesley_output_byte_for_byte() -> Result<(), Box<dyn std::error::Error>> {
    let expected = wesley_cli_rust::generate(
        include_str!("../schemas/axio.graphql"),
        wesley_cli_rust::Target::ParleyVous,
    )?;
    assert_eq!(
        include_str!("../src/generated.rs"),
        expected,
        "regenerate with wesley-cli-rust --parley-vous schemas/axio.graphql -o src/generated.rs"
    );
    Ok(())
}

#[cfg(unix)]
#[path = "../src/generated.rs"]
pub mod generated;

#[cfg(unix)]
mod native {
    use super::generated::{self, Command};
    use serde_json::{Value, json};

    #[allow(
        clippy::expect_used,
        reason = "fixture must expose its declared command"
    )]
    fn check() -> Command {
        *generated::lookup("check").expect("Axio declares the check command")
    }

    #[allow(clippy::expect_used, reason = "fixture must contain valid JSON")]
    fn schema() -> Value {
        serde_json::from_str(include_str!("../schemas/check.json")).expect("valid check schema")
    }

    #[test]
    fn missing_result_schema_blocks_declaration() {
        let declaration = check().declaration(&[], &[], generated::lifecycle(), |_| None);
        assert!(declaration.is_none(), "missing result schema was accepted");
    }

    #[test]
    fn unrelated_result_identity_blocks_declaration() {
        let mut wrong = schema();
        wrong["properties"]["_schema"]["const"]["id"] = json!("another.result");
        let declaration =
            check().declaration(&[], &[], generated::lifecycle(), |_| Some(wrong.clone()));
        assert!(
            declaration.is_none(),
            "unrelated result identity was accepted"
        );
    }

    #[test]
    fn altered_command_effects_block_declaration() {
        let command = Command {
            network: true,
            ..check()
        };
        let declaration = command.declaration(&[], &[], generated::lifecycle(), |_| Some(schema()));
        assert!(
            declaration.is_none(),
            "undeclared network access was accepted"
        );
    }
}
