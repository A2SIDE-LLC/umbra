//! ---- animlib ---- 클립 형식·보간·사건 시각·패킷 시험 (docs/lanes/animlib.md §8)
use super::*;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

pub(super) const BED: &str = r#"{"format_version":"1.8.0","animations":{
 "animation.t.swing":{"loop":false,"animation_length":1.0,
   "bones":{
     "rightArm":{"rotation":{"0.0":[0,0,0],"0.5":[-90,10,20],"1.0":[0,0,0]},"position":{"0.0":[0,0,0],"1.0":[1,2,3]}},
     "body":{"rotation":{"0.0":{"post":[0,0,0],"lerp_mode":"step"},"0.5":[30,0,0]},"bend":{"0.0":0,"1.0":[60]},"axis":90},
     "head":{"rotation":["math.sin(q.anim_time)",0,0]}
   },
   "timeline":{"0.25":"hit"},
   "sound_effects":{"0.5":{"effect":"slash"},"1.0":[{"effect":"a"},{"effect":"b"}]},
   "particle_effects":{"0.75":{"effect":"spark","locator":"hand"}}
 },
 "animation.t.loop":{"loop":true,"animation_length":2.0,"bones":{"left_leg":{"rotation":{"0":[0,0,0],"1":[40,0,0],"2":[0,0,0]}}},"timeline":{"0.0":"step0","1.0":"step1"}},
 "animation.t.gecko":{"loop":"hold_on_last_frame","bones":{"head":{"rotation":{"0.0":[0,0,0],"1.0":{"vector":[90,0,0],"easing":"easeInQuad"}}}}}
}}"#;

#[test]
fn 베드락_읽기_부호와_이름() {
    let c = parse(BED.as_bytes(), &LoadOpts::default()).unwrap();
    assert_eq!(c.len(), 3);
    let s = c.iter().find(|c| c.name == "animation.t.swing").unwrap();
    assert_eq!(s.mode, LoopMode::Once);
    assert!(near(s.length, 1.0));
    // rightArm → right_arm, 회전 도 → 라디안 (부호 그대로), 위치 y 뒤집기
    let ra = s.bone("right_arm").unwrap();
    let r = ra.rot.as_ref().unwrap().sample(0.5);
    assert!(near(r[0], -90f32.to_radians()) && near(r[1], 10f32.to_radians()) && near(r[2], 20f32.to_radians()));
    let p = ra.pos.as_ref().unwrap().sample(1.0);
    assert_eq!(p, [1.0, -2.0, 3.0]);
    // 선형 가운데
    let r = ra.rot.as_ref().unwrap().sample(0.25);
    assert!(near(r[0], -45f32.to_radians()));
    // step: 0~0.5 사이는 앞 값
    let b = s.bone("body").unwrap();
    assert!(near(b.rot.as_ref().unwrap().sample(0.49)[0], 0.0));
    assert!(near(b.rot.as_ref().unwrap().sample(0.5)[0], 30f32.to_radians()));
    // 굽힘 [60] → x 성분, 축 상수 90°
    assert!(s.has_bend);
    assert!(near(b.bend.as_ref().unwrap().sample(0.5)[0], 30f32.to_radians()));
    assert!(near(b.axis.as_ref().unwrap().sample(0.3)[0], 90f32.to_radians()));
    // Molang 식 뼈는 빠진다
    assert!(s.bone("head").is_none());
    // 사건: 시간 순, 배열은 둘
    let names: Vec<_> = s.events.iter().map(|e| (e.t, e.kind, e.name.as_str())).collect();
    assert_eq!(names, vec![(0.25, EvKind::Timeline, "hit"), (0.5, EvKind::Sound, "slash"), (0.75, EvKind::Particle, "spark"), (1.0, EvKind::Sound, "a"), (1.0, EvKind::Sound, "b")]);
    assert_eq!(s.events[2].locator, "hand");
    let g = c.iter().find(|c| c.name == "animation.t.gecko").unwrap();
    assert_eq!(g.mode, LoopMode::Hold);
    assert!(near(g.length, 1.0), "길이 없으면 마지막 키");
    // easeInQuad: 0.5 → 0.25
    assert!(near(g.bone("head").unwrap().rot.as_ref().unwrap().sample(0.5)[0], 22.5f32.to_radians()));
}

#[test]
fn 보간_캐트멀롬과_이징() {
    let k = |t: f32, v: f32, i: Interp| Key { t, pre: [v; 3], post: [v; 3], interp: i, ease: None };
    let tr = Track { keys: vec![k(0.0, 0.0, Interp::CatmullRom), k(1.0, 10.0, Interp::CatmullRom), k(2.0, 20.0, Interp::CatmullRom)] };
    // 균일한 선 위의 catmull 은 선형과 같다
    assert!(near(tr.sample(0.5)[0], 5.0 - 0.625), "끝 키 반복이라 첫 구간은 휜다: {}", tr.sample(0.5)[0]);
    assert!(near(tr.sample(1.0)[0], 10.0));
    let tr = Track { keys: vec![k(0.0, 0.0, Interp::Linear), k(1.0, 1.0, Interp::Linear), k(2.0, 2.0, Interp::Linear), k(3.0, 3.0, Interp::Linear)] };
    assert!(near(tr.sample(1.5)[0], 1.5));
    // 이징
    for (n, t, want) in [("easeInSine", 0.5, 1.0 - (core::f32::consts::FRAC_PI_4).cos()), ("easeOutQuad", 0.5, 0.75), ("easeInOutCubic", 0.25, 0.0625), ("easeOutBounce", 1.0, 1.0), ("easeInBack", 0.0, 0.0)] {
        assert!(near(Ease::parse(n).unwrap().apply(t), want), "{n}");
    }
    assert!(Ease::parse("linear").is_none());
    // pre/post: 그 시각에 건너뛴다
    let tr = Track { keys: vec![Key { t: 0.0, pre: [0.0; 3], post: [0.0; 3], interp: Interp::Linear, ease: None }, Key { t: 1.0, pre: [1.0; 3], post: [5.0; 3], interp: Interp::Linear, ease: None }, k(2.0, 5.0, Interp::Linear)] };
    assert!(near(tr.sample(0.999)[0], 0.999) && near(tr.sample(1.0)[0], 5.0));
}

#[test]
fn 사건_시각_한번과_반복() {
    let c = parse(BED.as_bytes(), &LoadOpts::default()).unwrap();
    let s = c.iter().find(|c| c.name == "animation.t.swing").unwrap();
    let mut got = vec![];
    s.events_between(-0.001, 0.3, LoopMode::Once, |e, t| got.push((e.name.clone(), t)));
    s.events_between(0.3, 0.5, LoopMode::Once, |e, t| got.push((e.name.clone(), t)));
    s.events_between(0.5, 2.0, LoopMode::Once, |e, t| got.push((e.name.clone(), t)));
    let n: Vec<_> = got.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(n, vec!["hit", "slash", "spark", "a", "b"], "경계 (t0,t1] 에 한 번씩");
    let l = c.iter().find(|c| c.name == "animation.t.loop").unwrap();
    let mut got = vec![];
    l.events_between(-0.001, 0.0, LoopMode::Loop, |e, t| got.push((e.name.clone(), t)));
    l.events_between(0.0, 2.5, LoopMode::Loop, |e, t| got.push((e.name.clone(), t)));
    l.events_between(2.5, 3.5, LoopMode::Loop, |e, t| got.push((e.name.clone(), t)));
    assert_eq!(got, vec![("step0".into(), 0.0), ("step1".into(), 1.0), ("step0".into(), 2.0), ("step1".into(), 3.0)]);
    assert!(near(l.local_time(5.5, LoopMode::Loop), 1.5) && near(l.local_time(5.5, LoopMode::Once), 2.0));
}

#[test]
fn 블록벤치_bbmodel_애니와_사건() {
    let bb = r#"{"meta":{"format_version":"4.5"},"groups":[{"uuid":"u-ra","name":"RightArm"}],
     "animations":[{"name":"wave","loop":"loop","length":2,"animators":{
       "u-ra":{"type":"bone","keyframes":[
         {"channel":"rotation","time":0,"data_points":[{"x":0,"y":0,"z":0}],"interpolation":"linear"},
         {"channel":"rotation","time":1,"data_points":[{"x":"-120","y":0,"z":"15"}],"interpolation":"catmullrom"}]},
       "effects":{"type":"effect","keyframes":[{"channel":"sound","time":0.5,"data_points":[{"effect":"whoosh"}]},{"channel":"timeline","time":1.5,"data_points":[{"script":"done"}]}]}
     }}]}"#;
    let c = parse(bb.as_bytes(), &LoadOpts::default()).unwrap();
    assert_eq!(c[0].name, "wave");
    assert_eq!(c[0].mode, LoopMode::Loop);
    let r = c[0].bone("right_arm").unwrap().rot.as_ref().unwrap().sample(1.0);
    assert!(near(r[0], -120f32.to_radians()) && near(r[2], 15f32.to_radians()));
    assert_eq!(c[0].events.len(), 2);
    assert_eq!((c[0].events[0].kind, c[0].events[0].name.as_str()), (EvKind::Sound, "whoosh"));
}

#[test]
fn 이름_맞추기와_선택() {
    assert_eq!(canon("rightArm", false), "right_arm");
    assert_eq!(canon("RightLeg", false), "right_leg");
    assert_eq!(canon("bipedLeftArm", false), "left_arm");
    assert_eq!(canon("torso", false), "body");
    assert_eq!(canon("body", true), "root", "PlayerAnimator: body = 몸 전체");
    assert_eq!(canon("torso", true), "body");
    assert_eq!(canon("leg0", false), "leg0");
    assert_eq!(canon("rightHindLeg", false), "right_hind_leg");
    let o = LoadOpts::parse(br#"{"map":{"Arm_R":"right_arm"},"space":"vanilla"}"#).unwrap();
    let j = r#"{"animations":{"a":{"bones":{"Arm_R":{"position":[0,4,0]}}}}}"#;
    let c = parse(j.as_bytes(), &o).unwrap();
    assert_eq!(c[0].bone("right_arm").unwrap().pos.as_ref().unwrap().sample(0.0), [0.0, 4.0, 0.0], "정품 부호 그대로");
    assert!(LoadOpts::parse(b"").unwrap() == LoadOpts::default());
    assert!(LoadOpts::parse(b"{nope").is_err());
}

#[test]
fn 틀린_파일은_거부() {
    assert!(parse(b"[]", &LoadOpts::default()).is_err());
    assert!(parse(b"{\"animations\":{\"a\":{\"bones\":{\"left_arm\":{\"bend\":{\"0\":170}}}}}}", &LoadOpts::default()).is_err(), "150° 넘는 굽힘");
    let big = vec![b' '; MAX_FILE + 1];
    assert!(parse(&big, &LoadOpts::default()).is_err());
}

#[test]
fn 가림과_반전_이름() {
    let m = parse_mask("rightArm, left_arm:0.5, *:0").unwrap();
    assert_eq!(mask_weight(&m, "right_arm"), 1.0);
    assert_eq!(mask_weight(&m, "left_arm"), 0.5);
    assert_eq!(mask_weight(&m, "head"), 0.0);
    assert_eq!(mask_weight(&[], "head"), 1.0);
    assert!(parse_mask("a:x").is_err());
    assert_eq!(mirror_name("right_arm").as_deref(), Some("left_arm"));
    assert_eq!(mirror_name("left_front_leg").as_deref(), Some("right_front_leg"));
    assert_eq!(mirror_name("wing_left").as_deref(), Some("wing_right"));
    assert_eq!(mirror_name("head"), None);
}

#[test]
fn 패킷_왕복() {
    let p = Msg::Play(PlayMsg { eid: 77, slot: 3, prio: -2, flags: flag::MIRROR | flag::FIRST_PERSON, fade_in: 0.1, fade_out: 0.25, speed: 1.5, weight: 0.75, time: 1.25, owner: "limbus".into(), clip: "limbus:animation.slash".into(), mask: vec![("right_arm".into(), 1.0), ("*".into(), 0.0)] });
    let b = p.encode();
    assert_eq!(b[0], 1);
    assert_eq!(&b[1..5], &77i32.to_be_bytes());
    assert_eq!(Msg::decode(&b), Some(p));
    let s = Msg::Stop { eid: -1, owner: "m".into(), slot: 0xFF, fade: 0.2 };
    assert_eq!(Msg::decode(&s.encode()), Some(s));
    assert!(Msg::decode(&[9]).is_none());
    let mut bad = Msg::Stop { eid: 1, owner: "m".into(), slot: 0, fade: 0.0 }.encode();
    bad.push(0);
    assert!(Msg::decode(&bad).is_none(), "남는 바이트");
}

#[test]
fn 묶음_항목_읽기() {
    let mut b = 2u32.to_le_bytes().to_vec();
    for (n, d) in [("a.animation.json", &b"{}"[..]), ("x.png", &b"PNG"[..])] {
        b.push(n.len() as u8);
        b.extend(n.as_bytes());
        b.extend((d.len() as u32).to_le_bytes());
        b.extend(d);
    }
    let e = bundle_entries(&b);
    assert_eq!(e.len(), 2);
    assert_eq!(e[0].0, "a.animation.json");
    assert!(is_clip_file(&e[0].0) && !is_clip_file(&e[1].0));
    assert_eq!(split_name("lim:animation.x", "me"), ("lim", "animation.x"));
    assert_eq!(split_name("animation.x", "me"), ("me", "animation.x"));
}

/// ---- 서버 틀기 E2E (isrv 서버 구조체 + WAT 모드 + 시험 연결): 패킷 도착·시각·늦게 본 사람·사건 알림·멈춤 ----
#[cfg(feature = "mods")]
mod srv_e2e {
    use super::super::{srv, Msg, CH_ANIM};
    use super::BED;
    use crate::server::{test_server, Server};
    use crate::v5::testkit::{wat, T};

    fn bundle(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = (files.len() as u32).to_le_bytes().to_vec();
        for (n, d) in files {
            b.push(n.len() as u8);
            b.extend(n.as_bytes());
            b.extend((d.len() as u32).to_le_bytes());
            b.extend(*d);
        }
        b
    }

    fn esc(b: &[u8]) -> String {
        b.iter().map(|x| format!("\\{x:02x}")).collect()
    }

    fn anim_mod() -> Vec<u8> {
        let res = esc(&bundle(&[("t.animation.json", BED.as_bytes())]));
        let imports = r#"(import "mc_srv_anim" "play" (func $play (param i32 i32 i32 i32 i32 i32 f32 f32 f32 f32 f32) (result f32)))
  (import "mc_srv_event" "get" (func $get (param i32 i32) (result i32)))"#;
        let body = format!(
            r#"(data (i32.const 2048) "animation.t.swing")
  (data (i32.const 2100) "animation.t.loop")
  (global $done (mut i32) (i32.const 0))
  (func (export "mc_server_event") (param $k i32) (param $ph i32) (result i32)
    (if (i32.eq (local.get $k) (i32.const 26)) (then
      (drop (call $get (i32.const 8192) (i32.const 1024)))
      (drop (call $play (i32.const 901) (i32.const 2100) (i32.const 16) (i32.const 5) (i32.const 0) (i32.const 0) (f32.const 0) (f32.const 0) (f32.const 1) (f32.const 1) (f32.const 0)))))
    (i32.const 0))
  (@custom "mc189-res" "{res}")"#
        );
        let tick = r#"(if (i32.eqz (global.get $done)) (then
      (if (f32.ge (call $play (i32.const 901) (i32.const 2048) (i32.const 17) (i32.const 0) (i32.const 3) (i32.const 2) (f32.const 0.1) (f32.const 0.2) (f32.const 1) (f32.const 1) (f32.const 0)) (f32.const 0))
        (then (global.set $done (i32.const 1))))))"#;
        let t = T { id: "anim", imports, body: &body, server_tick: Some(tick), ..Default::default() };
        wat::parse_str(wat(&t)).unwrap()
    }

    fn with_mod() -> (Server, std::path::PathBuf) {
        with_mod_in("e2e")
    }

    /// 시험마다 다른 폴더 (같은 프로세스에서 시험이 나란히 돌면 서로의 모드 폴더를 지운다)
    fn with_mod_in(tag: &str) -> (Server, std::path::PathBuf) {
        srv::reset();
        let mut s = test_server("animlib", 2);
        let base = crate::scratch().join(format!("animlib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("mods")).unwrap();
        std::fs::write(base.join("mods/anim.wasm"), anim_mod()).unwrap();
        let v = crate::v5::srv::open(Some(&base.join("mods")), &base.join("w"), &mut s.level.data, &crate::v5::testkit::roomy_props()).expect("v5 열기");
        s.v5 = Some(v);
        (s, base)
    }

    fn add_player(s: &mut Server, eid: i32) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
        let (conn, rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.y = 4.0;
        p.v5.st = crate::v5::srv::St::Ready;
        s.players.push(p);
        (s.players.len() - 1, rx)
    }

    fn step(s: &mut Server, n: u32) {
        for _ in 0..n {
            s.tick += 1;
            crate::v5::srv::tick(s);
            crate::mob::tick(s);
        }
    }

    fn msgs(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<Msg> {
        let ch = CH_ANIM.as_bytes();
        rx.try_iter()
            .filter_map(|m| match m {
                crate::conn::Msg::Packet(b) => Some(b),
                _ => None,
            })
            .filter_map(|b| {
                // 0x3F 머리 · 채널 이름(varint 길이 + 글) · 본문
                let at = b.windows(ch.len()).position(|w| w == ch)?;
                Msg::decode(&b[at + ch.len()..])
            })
            .collect()
    }

    #[test]
    fn 서버가_튼_클립은_보는_사람에게_가고_늦게_본_사람은_진행_위치부터() {
        let (mut s, base) = with_mod();
        let (a, rx_a) = add_player(&mut s, 901);
        let (_b, rx_b) = add_player(&mut s, 902);
        step(&mut s, 1);
        let got = msgs(&rx_a);
        let Some(Msg::Play(p)) = got.first() else { panic!("A 가 재생 패킷을 못 받음: {got:?}") };
        assert_eq!((p.eid, p.slot, p.prio, p.flags, p.owner.as_str(), p.clip.as_str()), (901, 0, 3, 2, "anim", "anim:animation.t.swing"));
        assert!(p.time.abs() < 1e-6 && (p.fade_in - 0.1).abs() < 1e-6);
        assert!(msgs(&rx_b).is_empty(), "B 는 아직 A 를 안 본다");
        // 0.25 초 사건 "hit" → 모드에 ANIM_EVENT → 모드가 칸 5 에 반복 클립을 튼다
        step(&mut s, 6);
        let ls = srv::layers_for_test();
        assert!(ls.iter().any(|l| l.0 == 901 && l.2 == 5), "사건 알림으로 튼 칸 5: {ls:?}");
        // B 가 A 를 보기 시작 → 다음 틱에 지금 시각부터
        s.players[a].trk.watchers.insert(902);
        step(&mut s, 1);
        let got = msgs(&rx_b);
        let p0 = got.iter().find_map(|m| match m {
            Msg::Play(p) if p.slot == 0 => Some(p.clone()),
            _ => None,
        });
        let p0 = p0.expect("B 가 칸 0 을 받음");
        assert!((p0.time - 0.4).abs() < 0.03, "진행 중 위치 {} (8 틱 = 0.4 초)", p0.time);
        assert!(got.iter().any(|m| matches!(m, Msg::Play(p) if p.slot == 5)), "칸 5 도");
        let _ = msgs(&rx_a);
        // 멈춤 → 받은 둘 다에게
        assert_eq!(srv::stop(&mut s, "anim", 901, 0xFF, 0.2), 2);
        assert!(msgs(&rx_a).iter().any(|m| matches!(m, Msg::Stop { slot: 0xFF, .. })));
        assert!(msgs(&rx_b).iter().any(|m| matches!(m, Msg::Stop { slot: 0xFF, .. })));
        step(&mut s, 5);
        assert!(srv::layers_for_test().is_empty(), "페이드 끝나면 지움");
        // 없는 엔티티에는 -1
        assert_eq!(srv::length(&s, "anim:animation.t.swing"), 1.0);
        let m = super::super::PlayMsg { eid: 12345, slot: 0, prio: 0, flags: 0, fade_in: 0.0, fade_out: 0.0, speed: 1.0, weight: 1.0, time: 0.0, owner: String::new(), clip: "anim:x".into(), mask: vec![] };
        assert_eq!(srv::play(&mut s, "anim", m), -1.0);
        drop(s);
        let _ = std::fs::remove_dir_all(base);
    }

    /// 늦게 **접속한** 사람: A 접속 → A 에게 클립 재생 → B 가 도중에 접속(정품 트래커 `ptrack::add` 로 A 를 보게 됨,
    /// 수동 watchers 넣기 아님) → v5 확인 전에는 안 보냄 → Ready 가 된 틱에 서버의 지금 재생 시각부터 받는다.
    #[test]
    fn 늦게_접속한_사람은_재생_중인_클립을_같은_시각부터() {
        let (mut s, base) = with_mod_in("late-join");
        let (a, rx_a) = add_player(&mut s, 901);
        s.players[a].sent.insert((0, 0));
        crate::ptrack::add(&mut s, a);
        step(&mut s, 1);
        let got = msgs(&rx_a);
        assert!(matches!(got.first(), Some(Msg::Play(p)) if p.slot == 0 && p.time.abs() < 1e-6), "A 는 0 초부터: {got:?}");
        step(&mut s, 5);
        // B 접속 — 청크 (0,0) 을 받았고 트래커에 들어간다. v5 확인은 아직
        let (b, rx_b) = add_player(&mut s, 902);
        s.players[b].v5.st = crate::v5::srv::St::Waiting;
        s.players[b].sent.insert((0, 0));
        crate::ptrack::add(&mut s, b);
        assert!(s.players[a].trk.watchers.contains(&902), "정품 트래커로 B 가 A 를 본다");
        step(&mut s, 2);
        assert!(msgs(&rx_b).is_empty(), "v5 확인 전(월식 클라인지 모름)에는 안 보낸다");
        s.players[b].v5.st = crate::v5::srv::St::Ready;
        step(&mut s, 1);
        let now0 = srv::time("anim", 901, 0);
        let now5 = srv::time("anim", 901, 5);
        let got = msgs(&rx_b);
        let p0 = got.iter().find_map(|m| match m {
            Msg::Play(p) if p.slot == 0 => Some(p.clone()),
            _ => None,
        });
        let p0 = p0.unwrap_or_else(|| panic!("B 가 칸 0 을 못 받음: {got:?}"));
        // 9 틱 = 0.45 초. 서버가 지금 가진 시각과 같아야 한다 (A 가 보는 자리와 같은 시각)
        assert!((p0.time - now0).abs() < 1e-5 && (p0.time - 0.45).abs() < 0.03, "B 시각 {} · 서버 {}", p0.time, now0);
        assert_eq!(p0.flags & super::super::flag::RESTART, 0, "처음부터 다시가 아님");
        assert_eq!((p0.eid, p0.prio, p0.clip.as_str()), (901, 3, "anim:animation.t.swing"));
        let p5 = got.iter().find_map(|m| match m {
            Msg::Play(p) if p.slot == 5 => Some(p.clone()),
            _ => None,
        });
        let p5 = p5.expect("사건으로 튼 칸 5 도");
        assert!((p5.time - now5).abs() < 1e-5 && p5.time > 0.0, "칸 5 시각 {} · 서버 {}", p5.time, now5);
        // 한 번만 보낸다 (다음 틱에 또 보내지 않음)
        step(&mut s, 1);
        assert!(msgs(&rx_b).iter().all(|m| !matches!(m, Msg::Play(_))), "이미 보낸 사람에게 다시 안 보냄");
        drop(s);
        let _ = std::fs::remove_dir_all(base);
    }

    /// 몹: 서버가 몹에 튼 반복 클립 → 나중에 접속한 B 가 몹 트래커(mob::track)로 그 몹을 보게 되면 진행 중 시각부터.
    /// 그리고 B 가 멀리 갔다(추적 밖, S13) 돌아오면 그때 시각으로 다시 받는다 (흐름 시험 L 과 같은 경우).
    #[test]
    fn 늦게_접속한_사람과_다시_보게_된_사람은_몹_클립을_진행_중_시각부터() {
        let (mut s, base) = with_mod_in("late-mob");
        let (a, rx_a) = add_player(&mut s, 901);
        for x in -1..=1 {
            for z in -1..=1 {
                s.players[a].sent.insert((x, z));
            }
        }
        let mob = crate::mob::summon(&mut s, crate::mob::Kind::Pig, 8.5, 4.0, 8.5);
        let m = super::super::PlayMsg { eid: mob, slot: 1, prio: 0, flags: 0, fade_in: 0.0, fade_out: 0.0, speed: 1.0, weight: 1.0, time: 0.0, owner: "anim".into(), clip: "anim:animation.t.loop".into(), mask: vec![] };
        step(&mut s, 1);
        assert!(srv::play(&mut s, "anim", m) >= 0.0, "몹에 틀기");
        step(&mut s, 1);
        assert!(msgs(&rx_a).iter().any(|m| matches!(m, Msg::Play(p) if p.eid == mob)), "A 는 몹 클립을 받음");
        step(&mut s, 10);
        let (b, rx_b) = add_player(&mut s, 902);
        for x in -1..=1 {
            for z in -1..=1 {
                s.players[b].sent.insert((x, z));
            }
        }
        step(&mut s, 1);
        let now = srv::time("anim", mob, 1);
        let got = msgs(&rx_b);
        let p = got.iter().find_map(|m| match m {
            Msg::Play(p) if p.eid == mob => Some(p.clone()),
            _ => None,
        });
        let p = p.unwrap_or_else(|| panic!("B 가 몹 클립을 못 받음: {got:?}"));
        assert!((p.time - now).abs() < 1e-5 && p.time > 0.4, "B 시각 {} · 서버 {}", p.time, now);
        // 멀리 갔다가(추적 밖) 돌아오기
        s.players[b].x = 400.0;
        s.players[b].z = 400.0;
        step(&mut s, 3);
        let _ = msgs(&rx_b);
        s.players[b].x = 0.5;
        s.players[b].z = 0.5;
        step(&mut s, 1);
        let now2 = srv::time("anim", mob, 1);
        let got = msgs(&rx_b);
        let p2 = got.iter().find_map(|m| match m {
            Msg::Play(p) if p.eid == mob => Some(p.clone()),
            _ => None,
        });
        let p2 = p2.unwrap_or_else(|| panic!("돌아온 B 가 몹 클립을 다시 못 받음: {got:?}"));
        assert!((p2.time - now2).abs() < 1e-5 && p2.time > p.time, "다시 받은 시각 {} · 서버 {} · 처음 {}", p2.time, now2, p.time);
        drop(s);
        let _ = std::fs::remove_dir_all(base);
    }
}
