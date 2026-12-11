# 月蝕 Eklise 모드 프로젝트 — AI 도구용 안내

- **자바 에디션 모드가 아니다.** Forge·Fabric·Quilt·Bukkit·Spigot·Paper 플러그인, 자바(`.java`)·Gradle·`mods.toml`·`fabric.mod.json` 은 쓰지 않고 月蝕 에서 돌아가지도 않는다. 만들지 말 것.
- 언어는 러스트 하나. `src/lib.rs` 가 모드 전부이고 `#![no_std]` + `mc189_mod_sdk` 만 쓴다.
- 빌드: `cargo build --release --target wasm32-unknown-unknown` (또는 `mc189 mod dev` 를 켜 두면 저장할 때마다 빌드해 게임에 갈아 끼운다).
- SDK 문서: https://mods.eklise.xyz/docs (한국어가 원본).
- 판정·입력을 바꾸는 모드(리치·히트박스·자동 클릭·벽 너머 보기 등)는 만들지 않는다.

# Eklise mod project — notes for AI tools

- **This is not a Java Edition mod.** Forge, Fabric, Quilt, Bukkit, Spigot, Paper, Java, Gradle, `mods.toml` and `fabric.mod.json` are not used and will not run. Do not create them.
- The only language is Rust: `src/lib.rs` with `#![no_std]` and `mc189_mod_sdk`.
- Build with `cargo build --release --target wasm32-unknown-unknown`, or keep `mc189 mod dev` running to rebuild and hot-swap on save.
