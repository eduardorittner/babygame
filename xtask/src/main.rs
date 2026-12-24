//! The project's own tooling, run as `cargo xtask <task>` (an alias in
//! `.cargo/config.toml`). Plain Rust, so it runs the same on every machine
//! that can build the game.
//!
//! ```text
//! cargo xtask assets           # generate the 3D models in assets/
//! cargo xtask assets --check   # exit 1 if the committed models are stale
//! ```

mod assets;
mod blocks;
mod character;
mod items;
mod json;
mod sdf;
mod village;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask assets [--check]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // xtask/ sits at the workspace root.
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask/ is inside the workspace");
    match args[..] {
        ["assets"] => assets::run(workspace, false),
        ["assets", "--check"] => assets::run(workspace, true),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
