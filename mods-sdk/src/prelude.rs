//! ---- sdkfriendly ---- 모드 맨 위 한 줄: `use mc189_mod_sdk::prelude::*;`
//!
//! - `format!`·`vec!`·`String`·`Vec`·`Box`·`ToString`·`ToOwned` — 모드는 `#![no_std]` 라 원래는
//!   `extern crate alloc;` + `use alloc::format;` 를 적어야 했다. 이 한 줄이면 필요 없다.
//! - [`Mod`]·[`Event`]·[`sub`]·[`subscribe`]·[`log`]·[`player`]·[`client`] 와 매크로 [`veil_mod!`](crate::veil_mod)·`mc189_settings!` 등.
//! - 자주 쓰는 모듈 이름(`hud`·`ui2`·`keys`·`chat`·`config`·`settings`·`inv`·`ents`·`world`·`fx` … 서버 쪽 `srvdata`·`srvevent` …).
//! - 설정 표 타입(`Check`·`Slider`·`Color`·`Choice`·`Table`·`Category`·`Icon`)과 콘텐츠 표 타입(`Content`·`Block`·`Item`·`Mob`).
//!
//! 권한 심사가 붙는 모듈(`input`·`caps`)은 일부러 넣지 않았다 — 쓰려면 `use mc189_mod_sdk::input;` 처럼 따로 적는다.
//! 이름이 내 코드와 겹치면 내 것이 이긴다 (glob 가져오기 규칙).

pub use alloc::borrow::ToOwned;
pub use alloc::boxed::Box;
pub use alloc::string::{String, ToString};
pub use alloc::vec::Vec;
pub use alloc::{format, vec};

pub use crate::{client, log, now_ms, player, subscribe, ClientV1, Event, Mod, PlayerV1};
pub use crate::{kind, sub};
pub use crate::{mc189_content, mc189_hud_parts, mc189_res, mc189_settings, veil_mod};

// 클라 모듈
pub use crate::{anim, animlib, board, cam, chat, config, ctl, draw3, ents, fx, hud, inv, json, keys, model, modapi, pose, render, res, settings, sound, ui2, ver, world};
// 콘텐츠·서버 모듈
pub use crate::{body, container, decl, net, reg, srvblock, srvdata, srvent, srvevent, srvitem, srvpack, store};

pub use crate::decl::{Block, Content, Item, Mob, Variant};
pub use crate::settings::{Category, Check, Choice, Color, Icon, Slider, Table};
