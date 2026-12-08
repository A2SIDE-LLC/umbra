<!-- ---- modaisdk ---- AI 용 SDK 틀 안내 (손으로 쓴 부분). 함수 목록은 쓰지 않는다 — 빌드 때 mods-sdk/sdkdoc.rs 가 소스에서 뽑는다.
     쓰는 곳: 月蝕 운영 서버(비공개)의 AI 지시와 런처 MCP 안내. -->
## 틀 A — 클라 모드 (HUD·키·화면·ui2·이펙트·모델·애니·렌더): `Mod` 트레이트 + `mc189_mod!`
```rust
#![no_std]
extern crate alloc;
use alloc::format;
use mc189_mod_sdk::{client, hud, keys, mc189_mod, sub, subscribe, ui2, Mod};
struct M { key: keys::KeyId, was: bool, on: bool }
impl Mod for M {
    fn init() -> Self { subscribe(sub::HUD | sub::TICK); M { key: keys::register("켜고 끄기", 35), was: false, on: true } }
    fn tick(&mut self) {
        let d = keys::is_down(self.key); // 사용자가 바꾼 키도 따른다
        if d && !self.was { self.on = !self.on; }
        self.was = d;
    }
    fn hud(&mut self, _partial: f32, _gw: u32, _gh: u32) {
        if !self.on { return; }
        let c = client();
        ui2::rect(2.0, 2.0, 70.0, 14.0, ui2::Radii::all(4.0), 0x9010_1018);
        hud::text(6.0, 5.0, 0xFFFF_FFFF, true, &format!("FPS {}", c.fps));
    }
}
mc189_mod!(M, abi = 4, id = "my_mod", name = "이름", version = "1.0.0", description = "설명", authors = ["me"], groups = ["base", "ui"]);
```
- `Mod`: `init()`(키 등록·`subscribe` 는 여기서) · `tick()` 20Hz(`sub::TICK`) · `hud(partial, gw, gh)`(`sub::HUD`) · `event(ev) -> bool`(true = 취소) · `world(partial)`(`sub::WORLD`, world::line/bbox/text) · `shutdown()`.
- 키는 `sub::KEY` 를 구독하면 `Event::Key{code,down}` 로, 또는 `tick` 에서 `keys::is_down(id)` 로 (눌린 순간 = 이전 값과 비교).
- 모드 화면: `ui::open(번호)` → `Event::ScreenDraw{gw,gh,mx,my,..}` 에서 그리기, `ScreenMouse{button,down,x,y}`(휠 = button 8/9)·`ScreenKey`·`ScreenClose`. 「모드」 목록 「설정」 단추 = `Event::OpenSettings` (구독 없이 온다).
- 허브 설정 표는 **타입 있는 표로** (키·기본값·탭을 컴파일 때 검사, 읽기도 같은 상수):
  ```rust
  use mc189_mod_sdk::settings::{Category, Check, Choice, Color, Icon, Slider, Table};
  const SHOW: Check = Check::new("show", "표시", true);
  const SIZE: Choice = Choice::new("size", "크기", &[("1", "작게"), ("2", "보통")], "2");          // .dropdown() 이면 펼침 목록
  const ALPHA: Slider = Slider::new("bg_alpha", "배경 진하기", 0.0, 100.0, 5.0, 60.0).unit("%").tab(1);
  const COLOR: Color = Color::new("color", "글자 색", 0xFFFFFF).tab(1);                        // settings::Key::new(키, 이름, 코드) 도 있다
  const SETTINGS: Table = Table::new(Category::Hud, Icon::Gauge).tabs(&["일반", "모양"]).items(&[SHOW.item(), SIZE.item(), ALPHA.item(), COLOR.item()]);
  mc189_mod_sdk::mc189_settings!(SETTINGS);
  // 읽기 (hud·tick 에서 — 허브가 바꾼 값이 바로 보인다): SHOW.get() -> bool · SIZE.get() -> &str · ALPHA.get() -> f32 · COLOR.get() -> 0xRRGGBB · COLOR.argb(0xFF)
  ```
  Category = Hud·Combat·Screen·Util, Icon = Gauge·Keyboard·Shirt·Flask·Pin·Run·Zoom·Clock·Crosshair·Waves·Chat·Film·Map·Compass·Signal·Bolt·Eye·Cube.
  키는 `[a-z0-9_.]`, 겹치면 컴파일 오류. 옛 JSON 글 꼴 `mc189_settings!(r##"{…}"##)` 도 그대로 된다 (값은 `config::get("키")` 문자열).
- HUD 배치 조각: `mc189_hud_parts!("fps" = "FPS");` + 그리기 전에 `hud::part(0)`.
- `abi = 4` 만 `groups` 를 받는다 (ui2·fx·render·anim 은 abi 4 필요). 권한 기능 caps 인수는 쓰지 않는다.

## 틀 B — 콘텐츠·서버 모드 (블록·아이템·조합법·몹·컨테이너 GUI·저장소·서버 명령/사건·모드 패킷): `mc189_mod_v5!`
같은 wasm 이 클라와 서버(isrv, 싱글도 내장 서버)에서 돈다. `Mod` 트레이트(HUD·키)는 없다 — HUD 가 필요하면 별도 틀 A 모드로.
```rust
mc189_mod_v5!(id = "my_mod", name = "이름", version = "1.0.0", description = "설명", authors = ["me"],
    groups = ["base", "content", "server"], common = common, client = client, server_tick = tick, block_hook = on_block,
    item_hook = on_item, ent_hook = on_ent, server_init = srv_init, event = on_event, net_recv = on_net,
    container_hook = on_container, container_draw = draw_container);
```
- 인수는 **이 순서 그대로**. `common = …` 은 **꼭 있어야 한다** (등록할 게 없으면 `fn common() {}`), 그 뒤는 필요한 것만 (`side = "both"` 는 groups 와 common 사이, 보통 생략).
- 함수 모양: `common()`·`client()`·`tick()`·`srv_init()` = `fn()`; `on_block(&srvblock::Hook) -> i32`; `on_item(&srvitem::Hook) -> i32`; `on_ent(&srvent::Hook) -> i32`;
  `on_event(&srvevent::Event) -> bool`(true = 막기); `on_net(&[u8])`(클라가 서버 쪽 `net::send_to` 를 받음); `on_container(&container::Hook) -> i32`; `draw_container(&container::Draw)`(클라 창 그리기, hud 함수 사용).
- 블록·아이템·몹·조합법은 **`decl` 표에 한 번만** 적는다 — 등록(common)·모양(client)·훅 번호가 같이 나온다:
  ```rust
  use mc189_mod_sdk::decl::{Block, Content, Item, Mob};
  const CONTENT: Content = Content::new()
      .blocks(&[Block::new("glow", r#"{"light":15,"hooks":["use"]}"#).cube("glow.png")])        // .model(m, tex) · .per_meta(&[..], tex) · Block::basic(이름)
      .items(&[Item::new("gem", r#"{"display":"보석"}"#).texture("gem.png")])                  // Item::basic(이름) = 모양만 있는 재료
      .mobs(&[Mob::new("puff", r#"{"width":0.6,"height":0.8}"#).model("puff.bbmodel", "puff.png").clips("puff.animation.json", "idle", "walk")])
      .recipes(&[r#"{"type":"smelting","input":"minecraft:coal","result":"my_mod:gem","xp":0.5}"#]);
  mc189_mod_sdk::mc189_content!(CONTENT);            // 이름 겹침·글자·정의의 name 을 컴파일 때 검사
  const GLOW: u32 = CONTENT.block("glow");            // 훅 번호 (없는 이름이면 컴파일 오류) — h.blk == GLOW
  const GEM: u32 = CONTENT.item("gem");               // h.item == GEM
  fn common() { CONTENT.common(); }
  fn client() { CONTENT.client(); }
  ```
  정의 JSON 에 `"name"` 은 안 적는다 (표 이름이 들어간다). 훅 번호는 블록·아이템·몹을 **합친** 등록 순번이니 손으로 세지 말고 `CONTENT.block/item/mob` 을 쓴다.
- 직접 부를 때: `common()` 은 `reg::*` 등록만 — 클라·서버 양쪽에서 **같은 순서로 조건 없이**. `client()` 는 `block::model`·`item::model`·`ent::model`. 서버 함수(srv*·container·store)는 훅·`server_tick`·`event` 안에서만.
- 서버 사건: `srv_init` 에서 `srvevent::subscribe(srvevent::kind::CHAT, srvevent::PRE, 0)`. 사건 칸은 `e.int(0)`(eid 등, 순서는 요약표 `srvevent::kind::*` 설명의 [] 안)·`e.num(k)`·`e.text()`.
  막기 = `event` 함수가 `true` 를 돌려주거나 자유 함수 `srvevent::cancel(true)` (Event 의 메서드가 아니다).
  명령: `let n = srvdata::register_command("home", 0)` (번호를 돌려줌) → 사건 `kind::CMD_RUN` 이 구독 없이 온다: `e.int(0)` = 친 플레이어 eid, `e.int(1)` = 그 번호, `e.text()` = 인수 줄, `srvevent::args(e)` = 인수 나눔.

## groups (모드가 쓰는 권한 묶음 — 쓰는 모듈의 묶음을 **전부** 적는다. 빠지면 게임이 링크를 거부, 남는 건 괜찮다)
base = hud·ui·config·keys·chat·inv·ents·world·board·cam·model·pose·anim·modapi·ctl·res·client()/player() · fx = fx · render = render · ui = ui2
content = reg·block·item·ent·p4 · server = srv·srvblock·srvitem·srvent·srvdata·srvevent·net(서버 쪽) · container = container · store = store
- 자동 승인: base·fx·render·ui·store 만 쓰고 `chat::send`·`ctl::channel_send`·`ctl::freelook` 을 안 쓰는 모드.
- 그 밖(content·server·container 묶음, 입력·송신 함수)을 쓰면 summary 에 **「사이트에 올려 공개 서버에서 쓰려면 사람 승인 검토가 필요해요」** 를 한 문장 넣는다.
  gameplay(입력·충돌)·net(바깥 네트워크) 묶음은 SDK 에 아직 함수가 없다. 직접 만든 모드는 싱글·허락한 서버에서는 바로 돈다.

## 여러 버전 서버 (1.7.10·1.8.9·1.12.2…) — ExtendVERSION 의존
月蝕은 여러 버전 서버에 들어간다. 모드는 **1.8.9 기준으로** 쓰되, 정품 HUD·인벤토리 옆에 붙이는 UI 나 소리는 버전마다 자리·이름이 다르니
(1.9+ 오프핸드 칸·공격 쿨다운 표시·조합법 책 단추·HUD 물약 아이콘, 1.9 에서 소리 이름 전부 바뀜) 직접 숫자를 박지 말고 공식 모드 ExtendVERSION 에 물어본다.
```rust
use mc189_mod_sdk::ev::{self, Ev, Side};
struct M { ev: Ev }
impl Mod for M {
    fn init() -> Self { subscribe(sub::HUD | sub::JOIN); M { ev: Ev::new() } }
    fn event(&mut self, e: Event<'_>) -> bool { if self.ev.event(&e) { return false; } /* 내 이벤트 처리 */ false }
    fn hud(&mut self, _p: f32, gw: u32, gh: u32) {
        // 정품 핫바 오른쪽 — 그 버전 정품 요소(1.12.2 공격 표시 등)는 피해서 자리를 준다. 답 오기 전(첫 틱 전)엔 None
        let Some(r) = self.ev.place("hotbar", Side::Right, 40, 12, 2, gw, gh) else { return };
        hud::rect(r.x as f32, r.y as f32, (r.x + r.w) as f32, (r.y + r.h) as f32, 0x9020_0810);
    }
}
mc189_mod!(M, abi = 4, id = "my_mod", name = "이름", version = "1.0.0", description = "설명", authors = ["me"], groups = ["base"], depends = ["extendversion@>=1.0"]);
```
- `depends = [...]` 는 `groups` 뒤 맨 끝 (abi 4). 게임은 ExtendVERSION 을 먼저 켜고, 없으면 이 모드를 켜지 않고 「ExtendVERSION 이 필요해요」. 런처는 받을 때 같이 받는다.
- `ev.rect("inventory"|"hotbar"|"offhand"|"boss_bar"|"title"…, gw, gh)` 정품 요소 자리(없는 버전이면 None) · `ev.place(요소, Side::Left|Right|Above|Below, w, h, 틈, gw, gh)` 옆에 붙이기 ·
  `ev.has("offhand"|"attack_cooldown"|"recipe_book"|"title"|"action_bar"…)` · `ev.version()` · `ev.play("random.levelup", 1.0, 1.0)` (1.8.9 소리 이름으로 — 그 버전 이름으로 바꿔 낸다, 없으면 안 냄).
- 그리기·소리는 내 모드가 한다. ExtendVERSION 은 자리·이름만 준다 (권한을 빌려 쓸 수 없다). 정품 위치에 붙일 일이 없는 모드(구석 HUD 등)는 의존하지 않는다.
- 다른 모드 함수 부르기(`modapi::call`)도 같은 규칙: 대상이 내게 없는 권한 묶음(content·server·gameplay…)이나 입력·송신 함수를 쓰면 답 코드 8(거부).

## 패닉
- `unwrap()`·`expect("…")`·`panic!` 은 그 모드만 끈다. 게임 알림·로그에 「패닉(src/lib.rs:줄:칸: 메시지) — 함수 (mc_hud 안)」 이 나온다 — 사용자에게 그 줄을 알려 달라고 하면 고치기 쉽다.

## no_std 주의
- `std::` 금지. `String`·`Vec`·`ToString`·`vec!`·`format!` 은 prelude 에 없다 — **쓰는 것마다 `use alloc::string::String; use alloc::vec::Vec; use alloc::format;` 처럼 꼭 가져온다**. `f32::sin/cos/sqrt/powf/floor/round` 같은 float 메서드는 없다 (`abs`·`min`·`max`·`clamp` 는 된다) → `pose::sin/cos/sqrt`, `ui2::ease::*`, 직접 계산. `{:.1}` 같은 format 은 된다.
- 색은 `0xAARRGGBB` (u32, fx 는 `v4::Argb(0x…)`, 위치는 `v4::Vec3::new(x,y,z)`). `Event` match 에는 늘 `_ => {}`.
- AI 는 그림·소리·글꼴 파일을 만들 수 없다: hud·ui2 도형, 정품 파티클(fx)·정품 소리(`ctl::sound("random.click",1.0,1.0)`)로 만든다. ui2 글자(`Font`)는 글꼴 파일이 필요하니 글은 `hud::text`.
  블록·아이템 텍스처가 필요하면 summary 에 「프로젝트 assets 폴더에 png 를 넣으면 붙일 수 있다」고 안내하고, 사용자가 넣었다고 한 파일만 `mc189_res!("a.png" => include_bytes!("../assets/a.png"));` 로 쓴다.
- `mc189_settings!(r##"…"##)` 같은 raw 문자열 안에서는 따옴표를 `\"` 로 이스케이프하지 않는다 (그대로 JSON 이 들어간다).
- 블록 정의의 `fallback` 은 바닐라 클라용 자리일 뿐 月蝕 클라 겉모습이 아니다. 정의 JSON 은 아래 「정의 JSON 칸」 표에 있는 칸·값만 쓴다 (모르는 값은 등록 실패).
- 정적 상태는 구조체 필드에 둔다 (`static mut` 쓰지 말 것, 틀 B 는 `core::sync::atomic` 또는 `store`).

