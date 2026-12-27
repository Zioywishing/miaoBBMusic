//! Smoke test for trusted desktop binaries. Takes a module path and optionally
//! a method and JSON input, runs through the exact loader used by the app.
use anyhow::{Context, Result};
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let module = args.next().context("expected module path")?;
    let method = args.next().unwrap_or_else(|| "measure".into());
    let input = args.next().unwrap_or_else(|| "[0,0.25,-0.75,0.5]".into());
    let here = std::env::current_dir()?;
    let mut service = unsafe { mbx_runtime::Service::open(&[module.into()], &here, &here)? };
    let reply = service.call(&method, input.as_bytes())?;
    println!("{} {}", mbx_runtime::target(), String::from_utf8(reply)?);
    Ok(())
}
