//! Copies the refusal census this crate embeds without its comment lines.
//!
//! `docs/contracts/hardening/refusals.yaml` stays a commented YAML document, where people read and
//! edit it. Its comments are for them and need not ship in the binary, whose core build has a size
//! budget (ADR-0912). The copy must read as the same document, or the build stops.

use std::path::PathBuf;

fn main() {
    let manifest = env_path("CARGO_MANIFEST_DIR");
    let out = env_path("OUT_DIR");
    let from = manifest.join("../../docs/contracts/hardening/refusals.yaml");
    println!("cargo:rerun-if-changed={}", from.display());
    let Ok(yaml) = std::fs::read_to_string(&from) else {
        fail(&format!("cannot read {}", from.display()));
    };
    let mut kept = String::with_capacity(yaml.len());
    for line in yaml.lines() {
        if !line.trim_start().starts_with('#') {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    let read = |text: &str| serde_yaml_ng::from_str::<serde_yaml_ng::Value>(text).ok();
    if read(&yaml).is_none() || read(&yaml) != read(&kept) {
        fail(&format!(
            "{} does not read the same without its comment lines",
            from.display()
        ));
    }
    if let Err(error) = std::fs::write(out.join("refusals.yaml"), kept) {
        fail(&format!("cannot write the refusal census: {error}"));
    }
}

fn env_path(name: &str) -> PathBuf {
    match std::env::var_os(name) {
        Some(value) => PathBuf::from(value),
        None => fail(&format!("cargo did not set {name}")),
    }
}

/// A build defect: said once, on stderr, and the build stops.
#[allow(
    clippy::disallowed_macros,
    reason = "a build script reports to cargo, which always reads its stderr (issue #163)"
)]
fn fail(message: &str) -> ! {
    eprintln!("error: {message}");
    std::process::exit(1)
}
