use std::{env, path::PathBuf, process::Command};

fn main() {
    for input in [
        "app",
        "package.json",
        "bun.lock",
        "tsconfig.json",
        "lim/bindings/js/ui-core/src",
        "lim/bindings/js/signals-runtime/src",
        "lim/bindings/js/signals-widgets/src",
    ] {
        println!("cargo:rerun-if-changed={input}");
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.js");
    let status = Command::new("bun")
        .args([
            "build",
            "app/main.ts",
            "--format=iife",
            "--target=browser",
            "--minify",
            "--outfile",
        ])
        .arg(output)
        .status()
        .expect("install Bun and run bun install --frozen-lockfile");
    assert!(status.success(), "application bundle failed: {status}");
}
