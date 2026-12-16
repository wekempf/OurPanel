use std::process::Command;

fn main() {
    for input in [
        "web",
        "package.json",
        "package-lock.json",
        "tsconfig.json",
        "vite.config.js",
    ] {
        println!("cargo:rerun-if-changed={input}");
    }
    let status = Command::new("npm")
        .args(["run", "build"])
        .status()
        .expect("build the embedded shell with mise-managed Node.js");
    assert!(
        status.success(),
        "frontend build failed; run `mise run web:install` after dependency changes"
    );
}
