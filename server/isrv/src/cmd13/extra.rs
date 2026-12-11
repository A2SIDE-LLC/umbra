//! ---- iscmd ---- 다른 레인이 1.13+ 명령을 붙이는 자리. 함수 하나 = 나무에 노드 더하기.
//!
//! ```ignore
//! // 내 레인 파일 (예: cmd13/dpack.rs 또는 crate::datapack::cmd13)
//! use crate::cmd13::{args::ArgT, tree::{Ctx, Out, Tree}, reader::CmdErr};
//! pub fn register(t: &mut Tree) {
//!     let k = t.lit(0, "function");          // 0 = 뿌리
//!     t.perm(k, 2);                           // requires(hasPermission(2))
//!     let a = t.arg(k, "name", ArgT::Res);    // 인수 꼴은 cmd13/args.rs ArgT (declare.rs 가 S11 파서 이름으로 옮긴다)
//!     t.exec(a, run);
//! }
//! fn run(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> Result<i32, CmdErr> { … crate::cmd13::ok(out, &ctx.src, 성분, true); Ok(1) }
//! ```
//! 그리고 아래 `EXTRA` 에 `crate::…::register` 를 한 줄 더한다. 나무에 이름이 생기면 cmd.rs dispatch 가 1.13+ 서버에서
//! 그 명령을 cmd13 으로 보내고, S11 명령 트리에도 저절로 실린다. 같은 이름의 글자 노드는 합쳐진다(CommandNode.addChild).
//! 도움 함수: cmds::{ents, one, has_lit, legacy} · super::{name_comp, ok, tr} · data::table().

use super::tree::Tree;

/// 나무를 처음 만들 때 차례로 부른다 (cmds::build 끝)
pub const EXTRA: &[fn(&mut Tree)] = &[
    // ---- iscmd2 ---- 1.16.5 나머지 명령 — 숨은 옛 명령(cmd16 끝)보다 먼저 걸어야 같은 이름이 숨지 않는다
    super::c16s::register,
    super::c16c::register,
    super::c16w::register,
    // ---- isdpack2 ---- function·datapack·reload·clear + 숨은 옛 명령 (datapack/cmd16.rs)
    crate::datapack::cmd16::register,
];
