//! ---- sdkfriendly ---- 매크로 하나로 모드 만들기: [`veil_mod!`](crate::veil_mod).
//!
//! 옛 두 갈래(`mc189_mod!` = 클라 `Mod` 트레이트, `mc189_mod_v5!` = 함수 이름 꽂기)를 한 매크로로 합친다.
//! 둘 다 그대로 동작한다 — 이 매크로는 **새 길을 더할 뿐**이고, 만드는 wasm 의 export·커스텀 섹션 모양은 옛 매크로와 같다.
//!
//! ```ignore
//! #![no_std]
//! use mc189_mod_sdk::prelude::*;
//!
//! struct M;
//! impl Mod for M {
//!     fn init() -> Self { subscribe(sub::HUD); M }
//!     fn hud(&mut self, _p: f32, _w: u32, _h: u32) { hud::text(4.0, 4.0, 0xFFFFFFFF, true, "안녕"); }
//! }
//!
//! veil_mod! {
//!     id: "hello", name: "Hello", version: "0.1.0",
//!     main: M,
//! }
//! ```
//!
//! 판(`mc_abi`)은 적지 않으면 매크로가 정한다:
//! - 블록·아이템·서버 칸(`content`·`common`·`client`·`server_*`·`*_hook`·`event`·`net_recv`·`container_*`)이 하나라도 있으면 **5**
//!   (클라+서버 한 wasm). 서버 몸·모드 소리(`body`·`sound`·`srvpack`)를 쓰면 `abi: 7` 을 적는다.
//! - 없으면(`main` 만) **4** — 클라 기능(HUD·키·인벤토리 읽기·자세·모델·fx·render·ui2 …) 전부를 쓸 수 있는 가장 낮은 판.
//! - `abi: N` 을 적으면 그 판 그대로 (예전처럼 1·2·3 으로 낮춰 낼 수 있다).
//!
//! 칸 순서는 자유다. 칸 이름이 틀리면 컴파일 오류가 어느 칸인지 말해 준다.

/// 모드 하나를 선언한다 — exports(`mc_abi`·`mc_alloc`·`mc_init`·… / `mc_common_init`·훅들)와 `mc189-mod` 커스텀 섹션을 만든다.
///
/// | 칸 | 뜻 |
/// |---|---|
/// | `id: "my_mod"` | **꼭**. `[a-z0-9_]{1,32}` |
/// | `name: "내 모드"`, `version: "0.1.0"` | **꼭** |
/// | `description: "…"`, `authors: ["나"]` | 없으면 빈 값 |
/// | `main: 타입` | [`Mod`](crate::Mod) 를 구현한 클라 쪽 본체 (HUD·틱·키·이벤트·월드 그리기) |
/// | `abi: N` | 판을 직접 (1·2·3·4·5·7). 없으면 위 규칙 |
/// | `groups: ["base", "ui"]` | 권한 묶음 (v6 묶음 `ui`·`container`·`store`·`gameplay` 를 쓰면 적어야 한다) |
/// | `caps: [..]`, `depends: [..]`, `side: "both"`, `category: "hud"` | 매니페스트 칸 그대로 |
/// | `settings: 표` | [`mc189_settings!`](crate::mc189_settings) 와 같다 (`settings::Table` 상수나 JSON 글) |
/// | `hud_parts: ["main" = "이름", …]` | [`mc189_hud_parts!`](crate::mc189_hud_parts) 와 같다 |
/// | `res: ["a.png" => include_bytes!(…), …]` | [`mc189_res!`](crate::mc189_res) 와 같다 |
/// | `content: 표` | [`decl::Content`](crate::decl::Content) 상수 — 등록(양쪽)·모양(클라)·컴파일 검사를 알아서 |
/// | `common: f`, `client: f` | v5 `mc_common_init`(양쪽 등록)·`mc_client_init`(클라만) 에 더할 함수 |
/// | `server_init`·`server_tick`·`event`·`net_recv` | 서버 시작·서버 틱·서버 사건 버스(`fn(&srvevent::Event) -> bool`)·모드 패킷 받기 |
/// | `block_hook`·`item_hook`·`ent_hook`·`client_te`·`container_hook`·`container_draw` | `mc189_mod_v5!` 의 같은 이름 칸 |
///
/// 문자열에는 `"` 와 `\` 를 넣지 않는다 (JSON 으로 그대로 들어간다).
#[macro_export]
macro_rules! veil_mod {
    // ── 끝: 빠진 칸 채우기 (description·authors 는 없으면 빈 값)
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt [] $a:tt ;) => {
        $crate::veil_mod!(@go [$($j)* , ",\"description\":\"\""] $ab $t $v $c $cl [yes] $a ;);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt [] ;) => {
        $crate::veil_mod!(@go [$($j)* , ",\"authors\":[]"] $ab $t $v $c $cl $d [yes] ;);
    };
    // ── 끝: 할 일이 없는 모드
    (@go $j:tt $ab:tt [] [] $c:tt $cl:tt $d:tt $a:tt ;) => {
        compile_error!("veil_mod!: 할 일이 없다 — 클라 본체 `main: 타입` (Mod 트레이트) 이나 블록·서버 칸(content·common·server_init·event …) 중 하나는 있어야 한다");
    };
    // ── 끝: 만들기
    (@go [$($j:tt)*] [$($abi:literal)?] [$($ty:ty)?] [$($v5:ident)?] $c:tt [$($cl:tt)*] [yes] [yes] ;) => {
        const _: () = {
            const JSON: &str = concat!("{\"sdk\":\"0.5.2\"" $($j)*, "}");
            const _: () = $crate::__private::veil_check_json(JSON);
            #[link_section = "mc189-mod"]
            static INFO: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);

            const ABI: u32 = {
                #[allow(unused_mut, unused_assignments)]
                let mut a: u32 = 4;
                $( a = 5; let _ = stringify!($v5); )?
                $( a = $abi; )?
                a
            };
            const V5: bool = {
                #[allow(unused_mut, unused_assignments)]
                let mut v = false;
                $( v = true; let _ = stringify!($v5); )?
                v
            };
            const _: () = $crate::__private::veil_check_abi(ABI, V5);

            #[no_mangle]
            pub extern "C" fn mc_abi() -> u32 {
                ABI
            }
            #[no_mangle]
            pub extern "C" fn mc_alloc(len: u32) -> u32 {
                $crate::rt::event_buf(len)
            }
        };
        $crate::veil_mod!(@common [$($v5)?] $c);
        $crate::veil_mod!(@client [$($cl)*]);
        $( $crate::veil_mod!(@main $ty); )?
    };
    (@common [] $c:tt) => {};
    (@common [$v5:ident] [$($c:tt)*]) => {
        const _: () = {
            /// v5: 등록 (클라·서버 양쪽에서 같은 순서로)
            #[no_mangle]
            pub extern "C" fn mc_common_init() {
                $($c)*
            }
        };
    };
    (@client []) => {};
    (@client [$($cl:tt)+]) => {
        const _: () = {
            /// v5: 클라에서만 (모양·그림)
            #[no_mangle]
            pub extern "C" fn mc_client_init() {
                $($cl)+
            }
        };
    };
    // ── `main: 타입` → mc_init·mc_tick·mc_hud·mc_event·mc_world·mc_shutdown (mc189_mod! 의 몸통과 같다)
    (@main $ty:ty) => {
        const _: () = {
            static SLOT: $crate::__private::Slot<$ty> = $crate::__private::Slot::new();
            #[no_mangle]
            pub extern "C" fn mc_init() {
                SLOT.set(<$ty as $crate::Mod>::init());
            }
            #[no_mangle]
            pub extern "C" fn mc_tick() {
                if let Some(m) = SLOT.get() {
                    <$ty as $crate::Mod>::tick(m);
                }
            }
            #[no_mangle]
            pub extern "C" fn mc_hud(partial: f32, gw: u32, gh: u32) {
                if let Some(m) = SLOT.get() {
                    <$ty as $crate::Mod>::hud(m, partial, gw, gh);
                }
            }
            #[no_mangle]
            pub extern "C" fn mc_world(partial: f32) {
                if let Some(m) = SLOT.get() {
                    <$ty as $crate::Mod>::world(m, partial);
                }
            }
            #[no_mangle]
            pub extern "C" fn mc_event(kind: u32, ptr: u32, len: u32) -> u32 {
                if kind == $crate::kind::INPUT {
                    if let Some(m) = SLOT.get() {
                        <$ty as $crate::Mod>::input(m);
                    }
                    $crate::rt::event_done();
                    return 0;
                }
                let data: &[u8] = if len == 0 { &[] } else { unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) } };
                let r = match (SLOT.get(), $crate::__private::parse_event(kind, data)) {
                    (Some(m), Some(ev)) => <$ty as $crate::Mod>::event(m, ev) as u32,
                    _ => 0,
                };
                $crate::rt::event_done();
                r
            }
            #[no_mangle]
            pub extern "C" fn mc_shutdown() {
                if let Some(m) = SLOT.get() {
                    <$ty as $crate::Mod>::shutdown(m);
                }
            }
        };
    };

    // ── 칸 하나씩 (순서 자유)
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; id: $x:literal $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"id\":\"", $x, "\""] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; name: $x:literal $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"name\":\"", $x, "\""] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; version: $x:literal $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"version\":\"", $x, "\""] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt [] $a:tt ; description: $x:literal $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"description\":\"", $x, "\""] $ab $t $v $c $cl [yes] $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt [] ; authors: [] $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"authors\":[]"] $ab $t $v $c $cl $d [yes] ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt [] ; authors: [$x0:literal $(, $x:literal)* $(,)?] $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"authors\":[\"", $x0, "\"" $(, ",\"", $x, "\"")*, "]"] $ab $t $v $c $cl $d [yes] ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; side: $x:literal $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"side\":\"", $x, "\""] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; category: $x:literal $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"category\":\"", $x, "\""] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    // groups·caps·depends: 글 배열 (빈 배열도)
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; groups: [] $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"groups\":[]"] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; groups: [$x0:literal $(, $x:literal)* $(,)?] $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"groups\":[\"", $x0, "\"" $(, ",\"", $x, "\"")*, "]"] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; caps: [] $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"caps\":[]"] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; caps: [$x0:literal $(, $x:literal)* $(,)?] $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"caps\":[\"", $x0, "\"" $(, ",\"", $x, "\"")*, "]"] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go [$($j:tt)*] $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; depends: [$x0:literal $(, $x:literal)* $(,)?] $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go [$($j)* , ",\"depends\":[\"", $x0, "\"" $(, ",\"", $x, "\"")*, "]"] $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    // abi: 5·7 은 v5 틀(mc_common_init) 을 같이 만든다
    (@go $j:tt [] $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; abi: 5 $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go $j [5] $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt [] $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; abi: 7 $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go $j [7] $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt [] $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; abi: $x:literal $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go $j [$x] $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt [] $v:tt $c:tt $cl:tt $d:tt $a:tt ; main: $x:ty $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go $j $ab [$x] $v $c $cl $d $a ; $($($r)*)?);
    };
    // 곧바로 내보내는 칸
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; settings: $x:literal $(, $($r:tt)*)?) => {
        $crate::mc189_settings!($x);
        $crate::veil_mod!(@go $j $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; settings: $x:path $(, $($r:tt)*)?) => {
        $crate::mc189_settings!($x);
        $crate::veil_mod!(@go $j $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; hud_parts: [$($pi:literal = $pn:literal),+ $(,)?] $(, $($r:tt)*)?) => {
        $crate::mc189_hud_parts!($($pi = $pn),+);
        $crate::veil_mod!(@go $j $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; res: [$($rn:literal => $rb:expr),* $(,)?] $(, $($r:tt)*)?) => {
        $crate::mc189_res!($($rn => $rb),*);
        $crate::veil_mod!(@go $j $ab $t $v $c $cl $d $a ; $($($r)*)?);
    };
    // v5 칸 (블록·아이템·서버) — 판을 5 로 올린다
    (@go $j:tt $ab:tt $t:tt $v:tt [$($c:tt)*] [$($cl:tt)*] $d:tt $a:tt ; content: $x:path $(, $($r:tt)*)?) => {
        $crate::mc189_content!($x);
        $crate::veil_mod!(@go $j $ab $t [yes] [$($c)* { let _ = $x.common(); }] [$($cl)* { let _ = $x.client(); }] $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt [$($c:tt)*] $cl:tt $d:tt $a:tt ; common: $x:path $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go $j $ab $t [yes] [$($c)* $x();] $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt [$($cl:tt)*] $d:tt $a:tt ; client: $x:path $(, $($r:tt)*)?) => {
        $crate::veil_mod!(@go $j $ab $t [yes] $c [$($cl)* $x();] $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; server_init: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// isrv 가 mc_common_init 바로 뒤 한 번 (구독·명령 등록 자리 — 클라에서는 안 불림)
            #[no_mangle]
            pub extern "C" fn mc_server_init() {
                $x();
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; server_tick: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// isrv 가 틱마다 (예산 2 ms)
            #[no_mangle]
            pub extern "C" fn mc_server_tick() {
                $x();
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; event: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// isrv 사건 버스 — 함수는 `fn(&srvevent::Event) -> bool` (true = 막기)
            #[no_mangle]
            pub extern "C" fn mc_server_event(_kind: i32, _phase: i32) -> i32 {
                match $crate::srvevent::current() {
                    Some(e) => $x(&e) as i32,
                    None => 0,
                }
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; net_recv: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// 클라가 같은 모드 서버 쪽 바이트를 받을 때 — 함수는 `fn(&[u8])`
            #[no_mangle]
            pub extern "C" fn mc_net_recv(p: i32, n: i32) {
                let data: &[u8] = if n <= 0 { &[] } else { unsafe { core::slice::from_raw_parts(p as usize as *const u8, n as usize) } };
                $x(data);
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; block_hook: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// isrv 블록 훅 — 함수는 `fn(&srvblock::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_block_hook(ev: i32, blk: i32, x: i32, y: i32, z: i32, meta: i32, a: i32, b: i32) -> i32 {
                $x(&$crate::srvblock::Hook { ev, blk: blk as u32, x, y, z, meta: meta as u8, a, b })
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; client_te: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// 클라가 `gesshoku:te` 를 받을 때 — 함수는 `fn(blk: u32, x, y, z, data: &[u8])`
            #[no_mangle]
            pub extern "C" fn mc_client_te(blk: i32, x: i32, y: i32, z: i32, p: i32, n: i32) {
                let data: &[u8] = if n <= 0 { &[] } else { unsafe { core::slice::from_raw_parts(p as usize as *const u8, n as usize) } };
                $x(blk as u32, x, y, z, data);
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; item_hook: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// isrv 아이템 훅 — 함수는 `fn(&srvitem::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_item_hook(ev: i32, item: i32, eid: i32, x: i32, y: i32, z: i32, c: i32, damage: i32) -> i32 {
                $x(&$crate::srvitem::Hook { ev, item: item as u32, eid, x, y, z, c, damage })
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; ent_hook: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// isrv 몹 훅 — 함수는 `fn(&srvent::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_ent_hook(ev: i32, ent: i32, eid: i32, src: i32, by: i32, amount: f32) -> i32 {
                $x(&$crate::srvent::Hook { ev, ent: ent as u32, eid, src, by, amount })
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; container_hook: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// isrv 컨테이너 사건 — 함수는 `fn(&container::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_container_hook(ev: i32, blk: i32, x: i32, y: i32, z: i32, a: i32, b: i32) -> i32 {
                $x(&$crate::container::Hook { ev, blk: blk as u32, x, y, z, a, b })
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; container_draw: $x:path $(, $($r:tt)*)?) => {
        const _: () = {
            /// 클라가 내 컨테이너 창을 그릴 때 — 함수는 `fn(&container::Draw)`
            #[no_mangle]
            pub extern "C" fn mc_container_draw(blk: i32, x: i32, y: i32, z: i32, left: i32, top: i32, mx: i32, my: i32) {
                $x(&$crate::container::Draw { blk: blk as u32, x, y, z, left, top, mx, my });
            }
        };
        $crate::veil_mod!(@go $j $ab $t [yes] $c $cl $d $a ; $($($r)*)?);
    };
    // ── 두 번 쓴 칸·모르는 칸·모양이 틀린 칸
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; $k:ident : $($r:tt)*) => {
        compile_error!(concat!(
            "veil_mod!: 칸 `", stringify!($k), "` 를 못 읽었다 — 이름이 틀렸거나 두 번 썼거나 값 모양이 다르다. ",
            "쓸 수 있는 칸: id name version description authors main abi groups caps depends side category settings hud_parts res ",
            "content common client server_init server_tick event net_recv block_hook item_hook ent_hook client_te container_hook container_draw ",
            "(글은 \"…\", 목록은 [\"…\", …], 함수·타입·상수는 이름만)"
        ));
    };
    (@go $j:tt $ab:tt $t:tt $v:tt $c:tt $cl:tt $d:tt $a:tt ; $($r:tt)+) => {
        compile_error!(concat!("veil_mod!: `", stringify!($($r)+), "` 를 못 읽었다 — 칸은 `이름: 값,` 꼴로 쓴다 (예: id: \"my_mod\",)"));
    };
    // ── 시작
    ($($all:tt)*) => {
        $crate::veil_mod!(@go [] [] [] [] [] [] [] [] ; $($all)*);
    };
}
