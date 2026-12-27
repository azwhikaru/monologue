use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-env-changed=MONOLOGUE_GIT_SHA");
    println!("cargo:rerun-if-env-changed=MONOLOGUE_BUILD_CHANNEL");
    println!("cargo:rerun-if-env-changed=MONOLOGUE_BUILD_TIME");

    let git_sha = std::env::var("MONOLOGUE_GIT_SHA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("GITHUB_SHA")
                .ok()
                .map(|s| s.trim().chars().take(7).collect::<String>())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            let out = Command::new("git")
                .args(["rev-parse", "--short=7", "HEAD"])
                .output()
                .ok()?;
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
            None
        })
        .unwrap_or_else(|| "dev".to_string());

    let channel = std::env::var("MONOLOGUE_BUILD_CHANNEL")
        .ok()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".to_string());

    let build_time = std::env::var("MONOLOGUE_BUILD_TIME")
        .ok()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    println!("cargo:rustc-env=MONOLOGUE_GIT_SHA={git_sha}");
    println!("cargo:rustc-env=MONOLOGUE_BUILD_CHANNEL={channel}");
    println!("cargo:rustc-env=MONOLOGUE_BUILD_TIME={build_time}");

    tauri_build::build()
}
