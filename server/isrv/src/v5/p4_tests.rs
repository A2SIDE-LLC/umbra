use super::{block, logic, srv, testkit::example_wasm};
#[test]
fn generator_and_battery_move_energy_in_same_tick() {
    let mut s = crate::server::test_server("p4-energy", 2);
    let base = crate::scratch().join(format!("p4-energy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("mods")).unwrap();
    for n in ["p4_generator", "p4_battery"] {
        std::fs::write(base.join("mods").join(format!("{n}.wasm")), example_wasm(n)).unwrap();
    }
    // 서버 simulate는 실제 배터리 제공자를 거쳐도 D/K를 바꾸지 않는다.
    let probe = super::testkit::T {
        id: "p4_probe",
        imports: r#"(import "mc_p4" "p4_call" (func $p(param i32 i32 i32 i32 i32)(result i32)))"#,
        server_tick: Some(
            r#"
        (i32.store(i32.const 0)(i32.const 1))(i32.store(i32.const 4)(i32.const 4))
        (i32.store8(i32.const 12)(i32.const 4))(i64.store(i32.const 13)(i64.const 999))(i32.store8(i32.const 21)(i32.const 1))
        (if(i32.ne(call $p(i32.const 1)(i32.const 0)(i32.const 22)(i32.const 16384)(i32.const 16384))(i32.const 8))(then unreachable))
        (if(i64.ne(i64.load(i32.const 16384))(i64.const 800))(then unreachable))
    "#,
        ),
        ..Default::default()
    };
    std::fs::write(
        base.join("mods/probe.wasm"),
        wat::parse_str(super::testkit::wat(&probe)).unwrap(),
    )
    .unwrap();
    let v = srv::open(
        Some(&base.join("mods")),
        &base.join("world"),
        &mut s.level.data,
        &crate::props::Props::default(),
    )
    .unwrap();
    assert!(v.runner.as_ref().unwrap().failed.is_empty());
    // 세 모드(발전기·배터리·프로브)가 모두 실제로 올라와야 한다 — 빠지면 아래 단언이 헛통과가 된다
    let ids: Vec<_> = v.runner.as_ref().unwrap().mods.iter().map(|m| m.manifest.id.clone()).collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert!(ids.iter().any(|i| i == "p4_probe"), "{ids:?}");
    let generator = v.blocks.num("p4_generator:generator").unwrap();
    let battery = v.blocks.num("p4_battery:battery").unwrap();
    block::install(Some(v.blocks.clone()));
    s.v5 = Some(v);
    s.world.v5_keep = true;
    crate::tick::set_block(&mut s, 1, 4, 0, battery << 4);
    crate::tick::set_block(&mut s, 0, 4, 0, generator << 4);
    // 이웃 없는 발전기는 생산분을 그대로 보존한다 (offer accepted = 0).
    crate::tick::set_block(&mut s, 4, 4, 0, generator << 4);
    for _ in 0..20 {
        s.tick += 1;
        s.world.time += 1;
        crate::tick::world_tick(&mut s);
    }
    let read = |s: &crate::server::Server, x| {
        u64::from_le_bytes(logic::te_data(s, x, 4, 0).unwrap().try_into().unwrap())
    };
    assert_eq!(read(&s, 1), 200);
    assert_eq!(read(&s, 0), 0);
    assert_eq!(read(&s, 4), 200);
    let before = logic::te(&s, 1, 4, 0).unwrap().clone();
    logic::server_tick(&mut s);
    assert_eq!(logic::te(&s, 1, 4, 0), Some(&before));
    for _ in 0..100 {
        s.tick += 1;
        s.world.time += 1;
        crate::tick::world_tick(&mut s);
    }
    assert_eq!(read(&s, 1), 1000);
    assert_eq!(read(&s, 0), 200);
    assert_eq!(read(&s, 4), 1200);
    assert!(s
        .v5
        .as_ref()
        .unwrap()
        .runner
        .as_ref()
        .unwrap()
        .mods
        .iter()
        .all(|m| m.alive()));
    drop(s);
    block::install(None);
    let _ = std::fs::remove_dir_all(base);
}
