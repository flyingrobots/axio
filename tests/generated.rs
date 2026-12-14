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
