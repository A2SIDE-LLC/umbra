//! __MOD_NAME__ — HUD 모드 틀 (`mc189 mod new --template hud`).
//! 고치고 `mc189 mod dev` 를 켜 두면 저장할 때마다 빌드·설치되고, 게임이 바로 다시 불러온다.
#![no_std]
extern crate alloc;

use alloc::format;
use mc189_mod_sdk::settings::{Category, Check, Color, Icon, Slider, Table};
use mc189_mod_sdk::{client, hud, keys, mc189_hud_parts, mc189_mod, mc189_settings, sub, subscribe, ui2, Mod};

// ---- 허브 설정 (컴파일 때 검사되는 표 — 키를 상수로 읽으니 오타가 없다)
const SHOW: Check = Check::new("show", "표시", true);
const COLOR: Color = Color::new("color", "글자 색", 0xFFFFFF).tab(1);
const ALPHA: Slider = Slider::new("bg_alpha", "배경 진하기", 0.0, 100.0, 5.0, 55.0).unit("%").tab(1);
const SETTINGS: Table = Table::new(Category::Hud, Icon::Gauge).tabs(&["일반", "모양"]).items(&[SHOW.item(), COLOR.item(), ALPHA.item()]);
mc189_settings!(SETTINGS);
// ---- HUD 배치 편집기에 보일 조각
mc189_hud_parts!("main" = "__MOD_NAME__");

struct M {
    key: keys::KeyId,
    was: bool,
    on: bool,
}

impl Mod for M {
    fn init() -> Self {
        subscribe(sub::HUD | sub::TICK);
        M { key: keys::register("__MOD_NAME__ 켜고 끄기", 0), was: false, on: true }
    }

    fn tick(&mut self) {
        let d = keys::is_down(self.key);
        if d && !self.was {
            self.on = !self.on;
        }
        self.was = d;
    }

    fn hud(&mut self, _partial: f32, _gw: u32, _gh: u32) {
        if !self.on || !SHOW.get() {
            return;
        }
        hud::part(0);
        let c = client();
        let a = (ALPHA.get() * 2.55) as u32;
        ui2::rect(2.0, 2.0, 74.0, 14.0, ui2::Radii::all(4.0), a << 24 | 0x10_1018);
        hud::text(6.0, 5.0, COLOR.argb(0xFF), true, &format!("FPS {}", c.fps));
    }
}

mc189_mod!(M, abi = 4, id = "__MOD_ID__", name = "__MOD_NAME__", version = "0.1.0", description = "__MOD_NAME__", authors = ["__AUTHOR__"], groups = ["base", "ui"]);
