//! 시험용 v5 모드 WAT 만들기 (isrv 시험·클라 시험이 같이 쓴다). 실제 게임 코드는 안 쓴다.
#![doc(hidden)]

/// 시험 모드 설정
#[derive(Clone, Debug, Default)]
pub struct T<'a> {
    pub id: &'a str,
    pub version: &'a str,
    pub blocks: &'a [&'a str],
    pub items: &'a [&'a str],
    /// `mc_reg.block_def` 로 낼 블록 정의 JSON (2단계)
    pub defs: &'a [&'a str],
    /// 매니페스트에 더할 JSON 칸 (`,"side":"server"` 처럼 쉼표로 시작)
    pub extra_json: &'a str,
    /// 더할 import 줄
    pub imports: &'a str,
    /// mc_server_tick 몸통 (None = export 없음)
    pub server_tick: Option<&'a str>,
    /// mc_client_init 몸통
    pub client_init: Option<&'a str>,
    /// mc_common_init 끝에 더할 명령
    pub common_extra: &'a str,
    /// mc_abi 값 (0 = 5)
    pub abi: u32,
    /// 더할 몸통(func 등)
    pub body: &'a str,
}

/// WAT 문자열 (wat::parse_str 로 바꿔 쓴다)
pub fn wat(t: &T) -> String {
    let mut data = String::new();
    let mut calls = String::new();
    let mut off = 64;
    for (k, list) in [("block", t.blocks), ("item", t.items)] {
        for n in list {
            data.push_str(&format!("  (data (i32.const {off}) \"{n}\")\n"));
            calls.push_str(&format!("    (drop (call $reg_{k} (i32.const {off}) (i32.const {})))\n", n.len()));
            off += n.len().max(1) + 8;
        }
    }
    for j in t.defs {
        let esc = j.replace('\\', "\\\\").replace('"', "\\\"");
        data.push_str(&format!("  (data (i32.const {off}) \"{esc}\")\n"));
        calls.push_str(&format!("    (drop (call $reg_def (i32.const {off}) (i32.const {})))\n", j.len()));
        off += j.len().max(1) + 8;
    }
    let info = format!(r#"{{"id":"{}","name":"{} 시험","version":"{}","description":"v5 시험","authors":["shino"]{}}}"#, t.id, t.id, if t.version.is_empty() { "1.0.0" } else { t.version }, t.extra_json);
    let info = info.replace('\\', "\\\\").replace('"', "\\\"");
    let tick = t.server_tick.map(|b| format!("  (func (export \"mc_server_tick\") {b})\n")).unwrap_or_default();
    let cinit = t.client_init.map(|b| format!("  (func (export \"mc_client_init\") {b})\n")).unwrap_or_default();
    format!(
        r#"(module
  (import "mc_reg" "block" (func $reg_block (param i32 i32) (result i32)))
  (import "mc_reg" "item" (func $reg_item (param i32 i32) (result i32)))
  {def_import}
  {imports}
  (memory (export "memory") 1)
{data}  (func (export "mc_abi") (result i32) i32.const {abi})
  (func (export "mc_alloc") (param i32) (result i32) i32.const 4096)
  (func (export "mc_common_init")
{calls}    {common_extra})
{tick}{cinit}  {body}
  (@custom "mc189-mod" "{info}")
)"#,
        imports = t.imports,
        def_import = if t.defs.is_empty() { "" } else { r#"(import "mc_reg" "block_def" (func $reg_def (param i32 i32) (result i32)))"# },
        abi = if t.abi == 0 { 5 } else { t.abi },
        common_extra = t.common_extra,
        body = t.body,
    )
}

/// 예제 모드(`mods-examples/<이름>`)를 wasm 으로 빌드해 바이트를 준다 (cargo 가 바뀐 것만 다시 빌드).
/// 빌드 폴더 = `MC189_V5_EXAMPLE_TARGET` 또는 `mods-examples/<이름>/target`. 빌드가 안 되면 시험 실패 (건너뛰지 않는다)
pub fn example_wasm(name: &str) -> Vec<u8> {
    use std::path::{Path, PathBuf};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods-examples").join(name);
    let tdir = std::env::var("MC189_V5_EXAMPLE_TARGET").map(PathBuf::from).unwrap_or_else(|_| root.join("target"));
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let st = std::process::Command::new(cargo)
        .args(["build", "--release", "--target", "wasm32-unknown-unknown", "-j", "2", "--manifest-path"])
        .arg(root.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &tdir)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .expect("예제 빌드 cargo 실행");
    assert!(st.success(), "예제 {name} 빌드 실패");
    std::fs::read(tdir.join("wasm32-unknown-unknown/release").join(format!("{name}.wasm"))).expect("예제 wasm")
}

/// 동작(블록·아이템 규칙)을 보는 시험용 서버 설정 — 모드 틱 예산 50 ms (epoch 마감 150 ms).
/// 기본 2 ms 예산은 훅이 쓴 **스레드 CPU 시간**으로 잰다. 시험 수백 개가 한 프로세스에서 같이 돌고 기계도 바쁘면
/// 갓 올린 wasm 의 첫 호출(쪽 폴트·커널 시간 포함)만으로 2 ms 창을 넘겨, 그 뒤 훅이 조용히 건너뛰어지거나(6 ms 넘으면)
/// 모드가 「너무 오래 걸려」 로 내려가 시험이 부하에 따라 깨졌다. 예산·마감 자체는 v6/tests.rs·logic_tests 트랩 시험이 본다
pub fn roomy_props() -> crate::props::Props {
    let mut p = crate::props::Props::default();
    p.raw.insert("v5.tick_budget_ms".into(), "50".into());
    p
}
