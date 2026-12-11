//! 빌드 표식 (`/version` 이 보여 준다): 환경값 `MC189_BUILD` → 없으면 git 짧은 sha(이 폴더가 저장소 안일 때만) → 없으면 비움.
//! 어느 쪽이든 실패해도 빌드는 계속 간다 (소스를 git archive 로 풀어 .git 이 없는 곳에서도 빌드된다).
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let dir = std::env::var("CARGO_MANIFEST_DIR").ok()?;
    let o = Command::new("git").arg("-C").arg(&dir).args(args).output().ok()?;
    if !o.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn main() {
    println!("cargo:rerun-if-env-changed=MC189_BUILD");
    println!("cargo:rerun-if-changed=build.rs");
    let mut id = std::env::var("MC189_BUILD").unwrap_or_default().trim().to_string();
    if id.is_empty() {
        // 위쪽 다른 저장소의 sha 를 잘못 집지 않게: 이 폴더가 저장소 안의 server/isrv/ 일 때만
        if git(&["rev-parse", "--show-prefix"]).as_deref() == Some("server/isrv/") {
            id = git(&["rev-parse", "--short=8", "HEAD"]).unwrap_or_default();
            if let Some(p) = git(&["rev-parse", "--git-path", "HEAD"]) {
                let p = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join(p);
                if p.exists() {
                    println!("cargo:rerun-if-changed={}", p.display());
                }
            }
        }
    }
    let id: String = id.chars().filter(|c| !c.is_control()).take(40).collect();
    println!("cargo:rustc-env=UMBRA_BUILD={id}");
}
