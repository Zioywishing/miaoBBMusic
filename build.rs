use rquickjs::{
    Context, Module, Runtime,
    module::{WriteOptions, WriteOptionsEndianness},
};
use std::{env, fs, path::PathBuf, process::Command};

fn compile_app(output: &std::path::Path) {
    let source = fs::read(output).expect("read application bundle");
    let rt = Runtime::new().expect("initialize application compiler");
    let context = Context::full(&rt).expect("initialize compiler context");
    let options = WriteOptions {
        endianness: match env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() {
            Ok("little") => WriteOptionsEndianness::Little,
            Ok("big") => WriteOptionsEndianness::Big,
            _ => panic!("unknown target byte order"),
        },
        strip_source: true,
        strip_debug: env::var("DEBUG").as_deref() == Ok("false"),
        ..Default::default()
    };
    // Parse without executing the application or installing any host bindings.
    let bytes = context
        .with(|ctx| Module::declare(ctx, "app.js", source)?.write(options))
        .expect("compile application module");
    fs::write(output.with_extension("qbc"), bytes).expect("write application bytecode");
}

fn git_output(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn emit_build_metadata() {
    println!("cargo:rerun-if-env-changed=LIM_GIT_SHA");
    println!("cargo:rerun-if-env-changed=LIM_COMMIT_TIME");
    if let Ok(head) = fs::read_to_string(".git/HEAD") {
        println!("cargo:rerun-if-changed=.git/HEAD");
        if let Some(rel) = head.trim().strip_prefix("ref: ") {
            let ref_path = PathBuf::from(".git").join(rel.trim());
            if ref_path.exists() {
                println!("cargo:rerun-if-changed={}", ref_path.display());
            }
        }
    }
    let sha = env::var("LIM_GIT_SHA")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| git_output(&["rev-parse", "--short=7", "HEAD"]))
        .unwrap_or_default();
    let commit_time = env::var("LIM_COMMIT_TIME")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| git_output(&["show", "-s", "--format=%ct", "HEAD"]))
        .unwrap_or_else(|| "0".to_owned());
    println!("cargo:rustc-env=LIM_GIT_SHA={}", sha.trim());
    println!("cargo:rustc-env=LIM_COMMIT_TIME={}", commit_time.trim());
}

fn main() {
    emit_build_metadata();
    let routes = Command::new("bun")
        .arg("app/router/cli.ts")
        .output()
        .expect("generate command-line routes with Bun");
    assert!(
        routes.status.success(),
        "{}",
        String::from_utf8_lossy(&routes.stderr)
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let source = String::from_utf8(routes.stdout).expect("UTF-8 route table");
    let (names, filters) = source
        .split_once("// search contracts")
        .expect("search schema");
    fs::write(out.join("routes.rs"), names).expect("write routes");
    fs::write(out.join("filters.rs"), filters).expect("write filters");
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
        .arg(&output)
        .status()
        .expect("install Bun and run bun install --frozen-lockfile");
    assert!(status.success(), "application bundle failed: {status}");
    compile_app(&output);
}
