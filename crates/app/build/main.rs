//! Turns `design/tokens.json` into Rust, so that a wrong or missing token stops the build.

mod tokens;

use std::{env, error::Error, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let source = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../../design/tokens.json");
    println!("cargo::rerun-if-changed={}", source.display());
    println!("cargo::rerun-if-changed=build");

    let code = tokens::generate(&fs::read_to_string(&source)?)
        .map_err(|problem| format!("design/tokens.json: {problem}"))?;
    fs::write(Path::new(&env::var("OUT_DIR")?).join("tokens.rs"), code)?;
    Ok(())
}
