<!-- ---- modaisdk ---- AI 용 SDK 틀 안내 (손으로 씀 — 함수 목록은 빌드 때 mods-sdk/sdkdoc.rs 가 뽑는다).
     쓰는 곳: 月蝕 운영 서버(비공개)의 AI 지시와 런처 MCP 안내. -->
**자바 에디션 모드가 아니다** — Forge·Fabric·Bukkit·자바·Gradle 은 쓰지 않는다(돌아가지 않는다). 러스트 `#![no_std]` + `mc189_mod_sdk` 하나.
## 새 틀 (권장) — `veil_mod!` 하나 + `prelude`
```rust
#![no_std]
use mc189_mod_sdk::prelude::*;   // format!·String·Vec·vec!·Mod·hud·ui2·keys·config·settings·Check… 전부 (extern crate alloc 필요 없음)
struct M;
impl Mod for M { fn init() -> Self { subscribe(sub::HUD); M } fn hud(&mut self, _p: f32, _w: u32, _h: u32) { hud::text(4.0, 4.0, 0xFFFF_FFFF, true, &format!("FPS {}", client().fps)); } }
veil_mod! { id: "my_mod", name: "이름", version: "1.0.0", description: "설명", authors: ["me"], main: M, groups: ["base", "ui"] }
```
- 칸은 `이름: 값,` 이고 순서 자유. 판(abi)은 안 적는다 — `main` 만이면 4, `content`·`common`·`client`·`server_init`·`server_tick`·`event`·`net_recv`·`block_hook`·`item_hook`·`ent_hook`·`container_hook`·`container_draw` 중 하나라도 있으면 5 (`main` 과 같이 써도 된다). `body`·`sound` 를 쓰면 `abi: 7`.
- `settings: 표`·`hud_parts: ["main" = "이름"]`·`res: ["a.png" => include_bytes!("../assets/a.png")]`·`content: CONTENT`(decl 표 — 등록·모양·검사를 알아서, `fn common`/`client` 불필요)·`depends: [..]`.
- 표 밖 값: `config::get_bool("k", true)`·`get_i32`·`get_f32`·`get_color("k", 0xFFFFFF)`·`set_bool`·`set_i32`.
- 아래 옛 틀 둘도 그대로 빌드된다 (같은 함수 모양·칸 이름, `=` 가 `:` 로 바뀐 것뿐).

## 옛 틀 A — 클라 모드: `Mod` 트레이트 + `mc189_mod!` (위 새 틀의 `main` 과 같은 트레이트)
`mc189_mod!(M, abi = 4, id = "my_mod", name = "이름", version = "1.0.0", description = "설명", authors = ["me"], groups = ["base", "ui"]);` — 인수 순서 고정.
- `Mod`: `init()`(키 등록·`subscribe` 는 여기서) · `tick()` 20Hz(`sub::TICK`) · `hud(partial, gw, gh)`(`sub::HUD`) · `event(ev) -> bool`(true = 취소) · `world(partial)`(`sub::WORLD`, world::line/bbox/text) · `shutdown()`.
- 키는 `sub::KEY` 를 구독하면 `Event::Key{code,down}` 로, 또는 `tick` 에서 `keys::is_down(id)` 로 (눌린 순간 = 이전 값과 비교).
- 모드 화면: `ui::open(번호)` → `Event::ScreenDraw{gw,gh,mx,my,..}` 에서 그리기, `ScreenMouse{button,down,x,y}`(휠 = button 8/9)·`ScreenKey`·`ScreenClose`. 「모드」 목록 「설정」 단추 = `Event::OpenSettings` (구독 없이 온다).
- 허브 설정 표는 **타입 있는 표로** (키·기본값·탭을 컴파일 때 검사, 읽기도 같은 상수):
  ```rust
  const SHOW: Check = Check::new("show", "표시", true);
  const SIZE: Choice = Choice::new("size", "크기", &[("1", "작게"), ("2", "보통")], "2");          // .dropdown() 이면 펼침 목록
  const ALPHA: Slider = Slider::new("bg_alpha", "배경 진하기", 0.0, 100.0, 5.0, 60.0).unit("%").tab(1);
  const COLOR: Color = Color::new("color", "글자 색", 0xFFFFFF).tab(1);                        // settings::Key::new(키, 이름, 코드) 도 있다
  const SETTINGS: Table = Table::new(Category::Hud, Icon::Gauge).tabs(&["일반", "모양"]).items(&[SHOW.item(), SIZE.item(), ALPHA.item(), COLOR.item()]);
  // veil_mod! 의 settings: SETTINGS 칸 (옛 틀: mc189_mod_sdk::mc189_settings!(SETTINGS);)
  // 읽기 (hud·tick 에서, 허브가 바꾼 값이 바로 보임): SHOW.get() -> bool · SIZE.get() -> &str · ALPHA.get() -> f32 · COLOR.get() -> 0xRRGGBB · COLOR.argb(0xFF)
  ```
  Category = Hud·Combat·Screen·Util, Icon = Gauge·Keyboard·Shirt·Flask·Pin·Run·Zoom·Clock·Crosshair·Waves·Chat·Film·Map·Compass·Signal·Bolt·Eye·Cube.
  키는 `[a-z0-9_.]`, 겹치면 컴파일 오류. 옛 JSON 글 꼴 `mc189_settings!(r##"{…}"##)` 도 그대로 된다 (값은 `config::get("키")` 문자열).
- HUD 배치 조각: `mc189_hud_parts!("fps" = "FPS");` + 그리기 전에 `hud::part(0)`.
- `abi = 4` 만 `groups` 를 받는다 (ui2·fx·render·anim 은 abi 4 필요). 권한 기능 caps 인수는 쓰지 않는다.

## 옛 틀 B — 콘텐츠·서버 모드 (블록·아이템·조합법·몹·컨테이너 GUI·저장소·서버 명령/사건·모드 패킷): `mc189_mod_v5!`
같은 wasm 이 클라와 서버(싱글은 내장 서버)에서 돈다. 옛 틀 B 에는 `Mod` 트레이트가 없다 — HUD 도 같이 쓰려면 새 틀(`main` + 서버 칸).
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
- 총처럼 손 아이템을 모드가 3D 로: `client()` 에서 `item::hand("gun", item::hand_mode::MOD)` (엔진 1·3인칭 손 그림 끔) → `world()` 에서 3인칭은 `mesh.draw_ent(eid, tex, Some(&m), 0, draw3::flag::HAND)` (손 자리, `HAND12` = 1.12 자리).
  `pose::set` 의 `pos` 는 정품 회전점에 더할 **오프셋**(0 = 그대로, 절대 회전점 금지). `world()` 에서 매 프레임: 기울기 `cam::camera_roll` · 걸음 흔들림 끄기 `cam::no_bob(cam::bob::VIEW)`(손까지 `| HAND`) · 흔들림(각만) `cam::view_add` · 십자 끄기 `hud::hide_crosshair()`. 이번 프레임 카메라·FOV `cam::frame()` (`player()` 는 한 틱 늦음). 조준경: `ctl::set_zoom(1.0/배율.sqrt())` + `cam::lens(&cam::Lens{cx:0.5,cy:0.5,r:0.18,mag:배율.sqrt(),..Default::default()})` — 렌즈에 총이 안 비치게 `world_only: true` + 총 몸체 `draw3::flag::VIEW`, 접안 모양 안에만 `mask: true` + 접안 메시 `LENS_MASK`, 눈금 `OVER_LENS`. 쏘는 동안 달리기 끄기: `tick()` 마다 `ctl::stop_sprint()`(사람 심사). F1 이면 1인칭 그림 끄기 `client().hide_gui()`(`VIEW`·`draw3::arm` 은 엔진이 뺌). 세계에 정품 아이템 `draw3::item`. 시선 끝 엔티티 `ents::pick_look(512.0, ents::pick::BLOCKS | ents::pick::SKIP_VEHICLE)`(리치 제한 없음). 물약 틱 `srvdata::potion_ticks`. 모델 JSON 블록에 `"opacity":0` 우회는 필요 없다. 블록 아이템 탭 그림: 정의 `"item_display":{"gui":{"rotation":[30,-135,0],"scale":[0.3,0.3,0.3]}}` (모양 변환일 뿐 이름 아님). 보이는 이름: 블록·아이템 둘 다 정의 `"display":"이름"`, 언어별은 리소스 팩 `assets/<ns>/lang/ko_KR.lang` 에 `tile.<모드id>:<이름>.name=…`/`item.<모드id>:<이름>.name=…` (예제 names_demo).
  좌석 카메라: `world()` 에서 매 프레임 `cam::camera_abs([x,y,z], yaw, pitch, 0.0, cam::abs::NO_HAND)` (내 몸 숨김, 조준은 따로). 탑승자 숨김: `cam::hide_ent(eid)` (-1 = 나).
  탈것 상자(서버): `container::ent::open(player, key, vehicle_eid, 27, "이름")` — key = 몹 데이터에 적은 고정 번호, 사건은 `h.entity()`, 부서지면 `ent::spill` 뒤 `ent::free`. 54 칸 넘거나 원본 그림이면 `ent::open_def(player, key, eid, r#"{"cols":17,"rows":6,"gui":{"background":"huge.png",…}}"#, "이름")`.
- 서버 사건: `srv_init` 에서 `srvevent::subscribe(srvevent::kind::CHAT, srvevent::PRE, 0)`. 사건 칸은 `e.int(0)`(eid 등, 순서는 요약표 `srvevent::kind::*` 설명의 [] 안)·`e.num(k)`·`e.text()`.
  막기 = `event` 함수가 `true` 를 돌려주거나 자유 함수 `srvevent::cancel(true)` (Event 의 메서드가 아니다).
  명령: `let n = srvdata::register_command("home", 0)` (번호를 돌려줌) → 사건 `kind::CMD_RUN` 이 구독 없이 온다: `e.int(0)` = 친 플레이어 eid, `e.int(1)` = 그 번호, `e.text()` = 인수 줄, `srvevent::args(e)` = 인수 나눔.
  정품 몹에도: `srvent::set_target`·`data_set`. 폭발 사건 `e.int(0)` = 주인(TNT 점화자). 블록 `"push":"block"` · `"flammability"` + 훅 `caught_fire`.

## 키프레임 애니메이션 (`animlib` — 몸·몹 모션, 모든 abi, 묶음 base · 서버 쪽은 server)
클립 = 묶음에 넣은 Bedrock `*.animation.json` (Blockbench 「Export Bedrock Animation」, Emotecraft `bend`/`axis`, GeckoLib 이징) 또는 `*.bbmodel`.
뼈 이름: 사람꼴(플레이어·좀비·좀비 피그맨·스켈레톤·엔더맨) `head body right_arm left_arm right_leg left_leg` · 몸 전체 `root` (모든 종류 — 발 기준 기울이기·옮기기) ·
주민 `head body arms right_leg left_leg` · 철 골렘 `head body waist right_arm left_arm right_leg left_leg` · 네발(돼지·소·양)·크리퍼 `head body leg0..leg3` (= right_hind_leg·left_hind_leg·right_front_leg·left_front_leg) ·
늑대 + `tail mane` · 닭 `head beak chin body right_leg left_leg right_wing left_wing` · 거미 `head neck body leg0..leg7`. camelCase·`bipedRightArm` 도 알아듣는다. 회전 도·위치 px (Blockbench 그대로).
```rust
use mc189_mod_sdk::animlib::{self, Play};
mc189_mod_sdk::mc189_res!("knight.animation.json" => include_bytes!("res/knight.animation.json"), "sounds/slash.ogg" => include_bytes!("res/slash.ogg"));
// 클라 (틀 A): 내 몸(-1)·아무 엔티티 id. 칸 0..15 · 우선순위 · 페이드 · .mirror() 왼손 · .looped() · .hold() · .additive() · .no_live() · .restart()
Play::new("animation.knight.slash").prio(10).fade(0.08, 0.15).no_live().restart().on(-1);
animlib::set_mask(eid, 0, "right_arm,left_arm:0.5,*:0");   animlib::stop_all(eid, 0.3);
for e in animlib::events() { if e.name == "hit" { /* timeline 사건 */ } }   // 소리 사건 = 묶음의 같은 이름 .ogg 를 엔진이 그 자리에서 낸다
// 서버 (틀 B, event 안): 보는 月蝕 클라 모두에게 (늦게 본 사람도 진행 위치부터) — 같은 wasm 이 클라에도 있어야 한다
animlib::srv::play(&Play::new("animation.knight.slash").fade(0.1, 0.2), eid);
// 서버 사건 시각: kind::ANIM_EVENT (구독 없이) → animlib::srv::event_of(e) → {eid, slot, t, kind, name}
```
- 보이는 것만 바꾼다 (히트박스·피해·이동 없음). 피해는 서버 사건 시각에 모드가 직접 판정한다.

## groups (모드가 쓰는 권한 묶음 — 쓰는 모듈의 묶음을 **전부** 적는다. 빠지면 게임이 링크를 거부, 남는 건 괜찮다)
base = hud·ui·config·keys·chat·inv·ents·world·board·cam·model·pose·anim·animlib·modapi·ctl·res·client()/player() · fx = fx · render = render · ui = ui2
content = reg·block·item·ent·p4 · server = srv·srvblock·srvitem·srvent·srvdata·srvevent·animlib::srv·net · container = container · store = store
- 자동 승인: base·fx·render·ui·store 만 쓰고 `chat::send`·`ctl::channel_send`·`ctl::freelook` 을 안 쓰는 모드.
- 그 밖(content·server·container 묶음, 입력·송신 함수)을 쓰면 summary 에 **「사이트에 올려 공개 서버에서 쓰려면 사람 승인 검토가 필요해요」** 를 한 문장 넣는다.
  gameplay(입력·충돌)·net(바깥 네트워크) 묶음은 SDK 에 아직 함수가 없다. 직접 만든 모드는 싱글·허락한 서버에서는 바로 돈다.

## 여러 버전 서버 (1.7.10·1.8.9·1.12.2…) — ExtendVERSION 의존
月蝕은 여러 버전 서버에 들어간다. 모드는 **1.8.9 기준으로** 쓰되, 정품 HUD·인벤토리 옆 UI·소리는 버전마다 자리·이름이 다르니
(1.9+ 오프핸드·공격 쿨다운, 1.9 에서 소리 이름 바뀜) 숫자를 박지 말고 공식 모드 ExtendVERSION 에 묻는다.
```rust
use mc189_mod_sdk::ev::{self, Ev, Side};
struct M { ev: Ev }
impl Mod for M {
    fn init() -> Self { subscribe(sub::HUD | sub::JOIN); M { ev: Ev::new() } }
    fn event(&mut self, e: Event<'_>) -> bool { if self.ev.event(&e) { return false; } /* 내 이벤트 처리 */ false }
    fn hud(&mut self, _p: f32, gw: u32, gh: u32) {
        // 정품 핫바 오른쪽 (그 버전 정품 요소는 피한다). 답 오기 전엔 None
        let Some(r) = self.ev.place("hotbar", Side::Right, 40, 12, 2, gw, gh) else { return };
        hud::rect(r.x as f32, r.y as f32, (r.x + r.w) as f32, (r.y + r.h) as f32, 0x9020_0810);
    }
}
mc189_mod!(M, abi = 4, id = "my_mod", name = "이름", version = "1.0.0", description = "설명", authors = ["me"], groups = ["base"], depends = ["extendversion@>=1.0"]);
```
- `depends = [...]` 는 `groups` 뒤 맨 끝 (abi 4). 게임은 ExtendVERSION 을 먼저 켜고, 없으면 이 모드를 켜지 않고 「ExtendVERSION 이 필요해요」. 런처가 같이 받는다.
- `ev.rect("inventory"|"hotbar"|"offhand"|"boss_bar"|"title"…, gw, gh)` 정품 요소 자리(없는 버전이면 None) · `ev.place(요소, Side::Left|Right|Above|Below, w, h, 틈, gw, gh)` 옆에 붙이기 ·
  `ev.has("offhand"|"attack_cooldown"|"recipe_book"|"title"|"action_bar"…)` · `ev.version()` · `ev.play("random.levelup", 1.0, 1.0)` (1.8.9 소리 이름으로 — 그 버전 이름으로 바꿔 낸다, 없으면 안 냄).
- 그리기·소리는 내 모드가 한다. ExtendVERSION 은 자리·이름만 준다 (권한은 못 빌린다). 정품 위치에 붙일 일이 없는 모드(구석 HUD 등)는 의존하지 않는다.
- 다른 모드 함수 부르기(`modapi::call`)도: 대상이 쓰는 사람 심사 묶음(caps·content·server·container·gameplay·net)을 내 모드가 **실제로 import 해 쓰지 않거나**, 대상이 입력·송신 함수를 쓰면 답 코드 8 = `modapi::E_PERM`(거부). 게임 로그 `[mods] 나 → 대상 호출 거절 … 부르는 쪽에 없는 권한 그룹 …` 에 모자란 묶음이 나온다. 답 코드: 0 OK · 1 그 모드 없음 · 2 그 함수 없음 · 3 순환 · 4 깊이 · 5 시간 · 6 너무 큼 · 7 상대 실패 · 8 권한 밖. content·server 함수를 import 하려면 abi 5 이상(`veil_mod!` 에 `main:` + `abi: 7`) — 옛 `mc189_mod!` abi 4 는 링크 거부. **공개 함수**: 대상이 `mc189_mod_sdk::mc189_public!("이름", …)` 로 내놓은 함수는 권한 판정 없이 누구나 부른다 (답만 돌려주는 읽기 전용). 공개 함수가 도는 동안 그 모드가 사람 심사 묶음 함수·입력·송신(`chat_send`·`channel_send`·`action`·`set_hold` …)을 부르면 그 모드가 꺼지고 부른 쪽은 7. rtm 의 info·rails_near·signals_near·cab·version 은 공개 (새 rtm 만 — mods-examples/rtm/README.md).

## 패닉
- `unwrap()`·`expect("…")`·`panic!` 은 그 모드만 끈다. 게임 알림·로그에 「패닉(src/lib.rs:줄:칸: 메시지) — 함수 (mc_hud 안)」 이 나온다 — 사용자에게 그 줄을 알려 달라고 하면 고치기 쉽다.

## no_std 주의
- `std::` 금지. `String`·`Vec`·`ToString`·`vec!`·`format!` 은 `use mc189_mod_sdk::prelude::*;` 가 준다 (옛 틀은 `use alloc::…` 로 가져온다). `f32::sin/cos/sqrt/powf/floor/round` 같은 float 메서드는 없다 (`abs`·`min`·`max`·`clamp` 는 된다) → `pose::sin/cos/sqrt`, `ui2::ease::*`, 직접 계산. `{:.1}` 같은 format 은 된다.
- 색은 `0xAARRGGBB` (u32, fx 는 `v4::Argb(0x…)`, 위치는 `v4::Vec3::new(x,y,z)`). `Event` match 에는 늘 `_ => {}`.
- AI 는 그림·소리·글꼴 파일을 만들 수 없다: hud·ui2 도형, 정품 파티클(fx)·정품 소리(`ctl::sound("random.click",1.0,1.0)`)로 만든다. ui2 글자(`Font`)는 글꼴 파일이 필요하니 글은 `hud::text`.
  블록·아이템 텍스처가 필요하면 summary 에 「프로젝트 assets 폴더에 png 를 넣으면 붙일 수 있다」고 안내하고, 사용자가 넣었다고 한 파일만 `mc189_res!("a.png" => include_bytes!("../assets/a.png"));` 로 쓴다.
- `mc189_settings!(r##"…"##)` 같은 raw 문자열 안에서는 따옴표를 `\"` 로 이스케이프하지 않는다 (그대로 JSON 이 들어간다).
- 블록 정의의 `fallback` 은 바닐라 클라용 자리일 뿐 月蝕 클라 겉모습이 아니다. 정의 JSON 은 아래 「정의 JSON 칸」 표에 있는 칸·값만 쓴다 (모르는 값은 등록 실패).
- 정적 상태는 구조체 필드에 둔다 (`static mut` 쓰지 말 것, 틀 B 는 `core::sync::atomic` 또는 `store`).

