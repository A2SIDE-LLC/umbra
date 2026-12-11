//! 업적 (정품 mr AchievementList, mq Achievement, na StatList).
//! `/achievement give|take` 가 쓰는 표. 이름은 정품 StatBase 이름(`achievement.openInventory`) 그대로이고
//! 부모 사슬은 `mr` 의 생성자 인자(마지막 인자) 순서를 옮긴 것이다. 표시 이름은 en_US.lang 의
//! `achievement.<short>` 값.
//!
//! 미확인: 정품 StatList 에는 `stat.*` 통계도 많지만 여기엔 업적 34개만 있다. `/achievement` 에
//! 통계 이름(예: `stat.jump`)을 주면 정품은 받아들이고 우리는 "Unknown achievement or statistic" 이 된다.

/// (짧은 이름, 부모의 짧은 이름) — mr.e 에 추가된 순서
pub const ACHIEVEMENTS: &[(&str, Option<&str>)] = &[
    ("openInventory", None),
    ("mineWood", Some("openInventory")),
    ("buildWorkBench", Some("mineWood")),
    ("buildPickaxe", Some("buildWorkBench")),
    ("buildFurnace", Some("buildPickaxe")),
    ("acquireIron", Some("buildFurnace")),
    ("buildHoe", Some("buildWorkBench")),
    ("makeBread", Some("buildHoe")),
    ("bakeCake", Some("buildHoe")),
    ("buildBetterPickaxe", Some("buildPickaxe")),
    ("cookFish", Some("buildFurnace")),
    ("onARail", Some("acquireIron")),
    ("buildSword", Some("buildWorkBench")),
    ("killEnemy", Some("buildSword")),
    ("killCow", Some("buildSword")),
    ("flyPig", Some("killCow")),
    ("snipeSkeleton", Some("killEnemy")),
    ("diamonds", Some("acquireIron")),
    ("diamondsToYou", Some("diamonds")),
    ("portal", Some("diamonds")),
    ("ghast", Some("portal")),
    ("blazeRod", Some("portal")),
    ("potion", Some("blazeRod")),
    ("theEnd", Some("blazeRod")),
    ("theEnd2", Some("theEnd")),
    ("enchantments", Some("diamonds")),
    ("overkill", Some("enchantments")),
    ("bookcase", Some("enchantments")),
    ("breedCow", Some("killCow")),
    ("spawnWither", Some("theEnd2")),
    ("killWither", Some("spawnWither")),
    ("fullBeacon", Some("killWither")),
    ("exploreAllBiomes", Some("theEnd")),
    ("overpowered", Some("buildBetterPickaxe")),
];

/// 표시 이름 (en_US.lang `achievement.<short>`)
fn display(short: &str) -> &'static str {
    match short {
        "openInventory" => "Taking Inventory",
        "mineWood" => "Getting Wood",
        "buildWorkBench" => "Benchmarking",
        "buildPickaxe" => "Time to Mine!",
        "buildFurnace" => "Hot Topic",
        "acquireIron" => "Acquire Hardware",
        "buildHoe" => "Time to Farm!",
        "makeBread" => "Bake Bread",
        "bakeCake" => "The Lie",
        "buildBetterPickaxe" => "Getting an Upgrade",
        "cookFish" => "Delicious Fish",
        "onARail" => "On A Rail",
        "buildSword" => "Time to Strike!",
        "killEnemy" => "Monster Hunter",
        "killCow" => "Cow Tipper",
        "flyPig" => "When Pigs Fly",
        "snipeSkeleton" => "Sniper Duel",
        "diamonds" => "DIAMONDS!",
        "diamondsToYou" => "Diamonds to you!",
        "portal" => "We Need to Go Deeper",
        "ghast" => "Return to Sender",
        "blazeRod" => "Into Fire",
        "potion" => "Local Brewery",
        "theEnd" => "The End?",
        "theEnd2" => "The End.",
        "enchantments" => "Enchanter",
        "overkill" => "Overkill",
        "bookcase" => "Librarian",
        "breedCow" => "Repopulation",
        "spawnWither" => "The Beginning?",
        "killWither" => "The Beginning.",
        "fullBeacon" => "Beaconator",
        "exploreAllBiomes" => "Adventuring Time",
        "overpowered" => "Overpowered",
        _ => "???",
    }
}

/// 정품 StatBase 이름 (탭완성용)
pub fn names() -> Vec<String> {
    ACHIEVEMENTS.iter().map(|(s, _)| format!("achievement.{s}")).collect()
}

/// `achievement.x` → 표 (없으면 None)
pub fn lookup(full: &str) -> Option<usize> {
    let short = full.strip_prefix("achievement.")?;
    ACHIEVEMENTS.iter().position(|(s, _)| *s == short)
}

pub fn key(idx: usize) -> String {
    format!("achievement.{}", ACHIEVEMENTS[idx].0)
}

/// `mw.j()` = 표시 이름 (업적이 아니면 이름 그대로)
pub fn display_of(full: &str) -> String {
    match lookup(full) {
        Some(i) => display(ACHIEVEMENTS[i].0).to_string(),
        None => full.to_string(),
    }
}

pub fn parent(idx: usize) -> Option<usize> {
    ACHIEVEMENTS[idx].1.and_then(|p| ACHIEVEMENTS.iter().position(|(s, _)| *s == p))
}

/// `lf.A().a(mq)` — stats 파일에 그 업적이 1 이상
pub fn has(stats: &std::collections::BTreeMap<String, i32>, idx: usize) -> bool {
    stats.get(&key(idx)).copied().unwrap_or(0) > 0
}

/// wn.b(mw) triggerAchievement → lf.a(mw, 1) → mv.b: 업적은 부모를 가졌을 때만(mv.b(mq) canUnlockAchievement) +1.
/// 처음 0 → 1 일 때 알림·S37 은 Server::stat_changed 가 한다
pub fn trigger(srv: &mut crate::server::Server, i: usize, short: &str) {
    // ---- iscmd2 ---- audit712 #34: 1.12 부터 업적(1.8 mr AchievementList)이 없다 — 발전 과제로 바뀜 (정품 1.12.2 에 achievement.* 통계·알림 없음)
    if srv.props.ver >= crate::ver::SrvVer::V1_12_2 {
        return;
    }
    let Some(idx) = ACHIEVEMENTS.iter().position(|(s, _)| *s == short) else { return };
    if i >= srv.players.len() {
        return;
    }
    if let Some(p) = parent(idx) {
        if !has(&srv.players[i].stats, p) {
            return;
        }
    }
    srv.add_stat(i, &key(idx), 1);
}

/// adm.a(wn.class, aug): 상자에 닿는 플레이어 모두에게 (플레이어 상자 0.6 × 1.8)
pub fn trigger_in_box(srv: &mut crate::server::Server, bb: &crate::mob::phys::Aabb, short: &str) {
    let hit: Vec<usize> = (0..srv.players.len())
        .filter(|&i| {
            let p = &srv.players[i];
            p.joined && p.bb().intersects(bb)
        })
        .collect();
    for i in hit {
        trigger(srv, i, short);
    }
}

/// lf.i_() 20 틱마다 (exploreAllBiomes 를 아직 못 얻었으면): 발밑 생물군 이름을 nc 에 더하고,
/// 얻을 수 있는 때(부모 있음)이고 ady.n (번호 < 128, 지옥·끝·얼어붙은 바다 뺌) 이름을 다 모았으면 얻음
pub fn explore_tick(srv: &mut crate::server::Server, i: usize) {
    let idx = ACHIEVEMENTS.iter().position(|(s, _)| *s == "exploreAllBiomes").unwrap();
    if has(&srv.players[i].stats, idx) {
        return;
    }
    let (x, z) = (srv.players[i].x.floor() as i32, srv.players[i].z.floor() as i32);
    let name = crate::randtick::biome_at(srv, x, z).name.to_string();
    let p = &mut srv.players[i];
    if !p.explored.contains(&name) {
        p.explored.push(name);
    }
    let can = parent(idx).is_none_or(|q| has(&srv.players[i].stats, q));
    if !can {
        return;
    }
    let need: Vec<&str> = (0..128).filter(|id| !matches!(id, 8 | 9 | 10)).filter_map(|id| isrv_worldgen::biome::get(id).map(|b| b.name)).collect();
    if srv.players[i].explored.len() >= need.len() && need.iter().all(|n| srv.players[i].explored.iter().any(|e| e == n)) {
        trigger(srv, i, "exploreAllBiomes");
    }
}

/// uz.d 줍기: 통나무(17·162) mineWood · 가죽 killCow · 다이아몬드 diamonds · 블레이즈 막대 blazeRod
pub fn on_pickup(srv: &mut crate::server::Server, i: usize, id: i16) {
    match id {
        17 | 162 => trigger(srv, i, "mineWood"),
        334 => trigger(srv, i, "killCow"),
        264 => trigger(srv, i, "diamonds"),
        369 => trigger(srv, i, "blazeRod"),
        _ => {}
    }
}

/// yf.c(zx) 만들기 칸에서 꺼냄
pub fn on_craft(srv: &mut crate::server::Server, i: usize, id: i16, damage: i16) {
    // aag 곡괭이: 나무 270 · 돌 274 · 철 257 · 금 285 · 다이아 278 / zv 괭이 290..294 / aay 칼 268 272 267 283 276
    let pickaxe = matches!(id, 270 | 274 | 257 | 285 | 278);
    if id == 58 {
        trigger(srv, i, "buildWorkBench");
    }
    if pickaxe {
        trigger(srv, i, "buildPickaxe");
    }
    if id == 61 {
        trigger(srv, i, "buildFurnace");
    }
    if (290..=294).contains(&id) {
        trigger(srv, i, "buildHoe");
    }
    if id == 297 {
        trigger(srv, i, "makeBread");
    }
    if id == 354 {
        trigger(srv, i, "bakeCake");
    }
    // 재질이 나무(zw.a.a) 가 아닌 곡괭이
    if pickaxe && id != 270 {
        trigger(srv, i, "buildBetterPickaxe");
    }
    if matches!(id, 268 | 272 | 267 | 283 | 276) {
        trigger(srv, i, "buildSword");
    }
    if id == 116 {
        trigger(srv, i, "enchantments");
    }
    if id == 47 {
        trigger(srv, i, "bookcase");
    }
    if id == 322 && damage == 1 {
        trigger(srv, i, "overpowered");
    }
}

/// xv.c(zx) 화로 결과에서 꺼냄: 철 주괴 acquireIron · 익힌 생선 cookFish
pub fn on_smelt(srv: &mut crate::server::Server, i: usize, id: i16) {
    match id {
        265 => trigger(srv, i, "acquireIron"),
        350 => trigger(srv, i, "cookFish"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::{self, Extra, Fx, Kind, Mob};

    fn got(s: &crate::server::Server, short: &str) -> bool {
        crate::stats::get(&s.players[0].stats, &format!("achievement.{short}")) > 0
    }

    #[test]
    fn parent_chain_gates_pickup_and_craft() {
        let mut s = crate::randtick::tests::overworld("ach-chain");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        // 부모(openInventory) 없으면 통나무를 주워도 mineWood 안 됨 (mv.b canUnlockAchievement)
        on_pickup(&mut s, 0, 17);
        assert!(!got(&s, "mineWood"));
        trigger(&mut s, 0, "openInventory");
        on_pickup(&mut s, 0, 162);
        assert!(got(&s, "mineWood"));
        // 작업대 → 나무 곡괭이: buildPickaxe 만, buildBetterPickaxe 는 나무가 아니어야 + 부모 buildPickaxe
        on_craft(&mut s, 0, 58, 0);
        on_craft(&mut s, 0, 270, 0);
        assert!(got(&s, "buildWorkBench") && got(&s, "buildPickaxe"));
        assert!(!got(&s, "buildBetterPickaxe"));
        on_craft(&mut s, 0, 274, 0);
        assert!(got(&s, "buildBetterPickaxe"));
        // 황금사과 일반(322:0) 은 overpowered 아님
        on_craft(&mut s, 0, 322, 0);
        assert!(!got(&s, "overpowered"));
        on_craft(&mut s, 0, 322, 1);
        assert!(got(&s, "overpowered"));
        // 화로 없이 철 주괴는 안 됨 (부모 buildFurnace)
        on_smelt(&mut s, 0, 265);
        assert!(!got(&s, "acquireIron"));
        on_craft(&mut s, 0, 61, 0);
        on_smelt(&mut s, 0, 265);
        assert!(got(&s, "acquireIron"));
    }

    #[test]
    fn breeding_cows_gives_stat_and_breed_cow() {
        let mut s = crate::randtick::tests::overworld("ach-breed");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        let u = s.players[0].uuid;
        for short in ["openInventory", "mineWood", "buildWorkBench", "buildHoe"] {
            trigger(&mut s, 0, short);
        }
        let mut pig = Mob::new(Kind::Pig, 3.0, 4.0, 3.0, 1);
        if let Extra::Animal(a) = &mut pig.x {
            a.love_cause = Some(u);
        }
        let pig_eid = mob::add(&mut s, pig);
        // 돼지: 통계만
        mob::living::apply(&mut s, vec![Fx::Bred { mate: pig_eid, cause: None, cow: false }]);
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.animalsBred"), 1);
        // 소: 부모 killCow 없으면 업적 안 됨, 있으면 됨 — 원인은 짝(mate) 쪽에서 가져옴
        let cow = mob::add(&mut s, Mob::new(Kind::Cow, 5.0, 4.0, 5.0, 2));
        mob::living::apply(&mut s, vec![Fx::Bred { mate: cow, cause: None, cow: true }]);
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.animalsBred"), 1, "원인 없는 번식은 아무것도 없음");
        mob::living::apply(&mut s, vec![Fx::Bred { mate: cow, cause: Some(u), cow: true }]);
        assert!(!got(&s, "breedCow"));
        trigger(&mut s, 0, "buildSword");
        trigger(&mut s, 0, "killCow");
        mob::living::apply(&mut s, vec![Fx::Bred { mate: cow, cause: Some(u), cow: true }]);
        assert!(got(&s, "breedCow"));
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.animalsBred"), 3);
    }

    fn give(s: &mut crate::server::Server, k: usize, short: &str) {
        s.players[k].stats.insert(format!("achievement.{short}"), 1);
    }

    #[test]
    fn snipe_box_awards_and_explore_progress() {
        let mut s = crate::randtick::tests::overworld("ach-more");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        let peid = s.players[0].eid;
        give(&mut s, 0, "killEnemy");
        // 49.9 칸이면 안 되고 50 칸이면 됨 (dx² + dz² ≥ 2500)
        mob::living::apply(&mut s, vec![Fx::Snipe { shooter: peid, x: 0.5 + 49.9, z: 0.5 }]);
        assert!(!got(&s, "snipeSkeleton"));
        mob::living::apply(&mut s, vec![Fx::Snipe { shooter: peid, x: 0.5 + 30.0, z: 0.5 + 40.0 }]);
        assert!(got(&s, "snipeSkeleton"));
        // 상자 업적: 부모(spawnWither) 가 있어야, 상자에 닿아야
        give(&mut s, 0, "spawnWither");
        let far = crate::mob::phys::Aabb::new(10.0, 0.0, 10.0, 20.0, 10.0, 20.0);
        trigger_in_box(&mut s, &far, "killWither");
        assert!(!got(&s, "killWither"));
        let near = crate::mob::phys::Aabb::new(0.0, 0.0, 0.0, 1.0, 5.0, 1.0);
        mob::living::apply(&mut s, vec![Fx::AchieveBox { min: (near.min.x, near.min.y, near.min.z), max: (near.max.x, near.max.y, near.max.z), name: "killWither" }]);
        assert!(got(&s, "killWither"));
        // 생물군: ady.n 은 37 개 (번호 0..39 에서 지옥·끝·얼어붙은 바다 뺌). 평원 하나만 빠진 상태에서 평지(평원) 위에 20 틱
        let need: Vec<String> = (0..128).filter(|id| !matches!(id, 8 | 9 | 10)).filter_map(|id| isrv_worldgen::biome::get(id).map(|b| b.name.to_string())).collect();
        assert_eq!(need.len(), 37);
        s.players[0].explored = need.iter().filter(|n| *n != "Plains").cloned().collect();
        explore_tick(&mut s, 0);
        assert!(!got(&s, "exploreAllBiomes"), "부모 theEnd 없음 — 이름만 더함");
        assert!(s.players[0].explored.iter().any(|n| n == "Plains"));
        give(&mut s, 0, "theEnd");
        explore_tick(&mut s, 0);
        assert!(got(&s, "exploreAllBiomes"));
        // 저장: {"value", "progress"} 로 쓰고 다시 읽음
        let dir = crate::scratch().join(format!("ach-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let u = s.players[0].uuid;
        crate::stats::save(&dir, u, &s.players[0].stats, &s.players[0].explored);
        let back = crate::stats::load(&dir, u);
        assert_eq!(crate::stats::get(&back, "achievement.exploreAllBiomes"), 1);
        assert_eq!(crate::stats::load_progress(&dir, u, crate::stats::EXPLORE).len(), 37);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn thrown_diamond_picked_by_other_gives_thrower_diamonds_to_you() {
        let mut s = crate::randtick::tests::overworld("ach-dia");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 30.5, 4.0, 30.5));
        give(&mut s, 0, "diamonds");
        crate::entity::drop_thrown(&mut s, 0, crate::proto::Item::new(264, 1, 0));
        // 던진 사람은 줍기 지연(40) 이 지나기 전에 멀리, 다른 사람이 아이템 자리로
        s.players[0].x = 60.5;
        for _ in 0..60 {
            let (x, y, z) = s.entities.iter().find(|e| matches!(e.kind, crate::entity::Kind::Item { .. })).map(|e| (e.x, e.y, e.z)).unwrap_or((0.0, 0.0, 0.0));
            s.players[1].x = x;
            s.players[1].y = y;
            s.players[1].z = z;
            crate::entity::tick_entities(&mut s);
            s.tick += 1;
        }
        assert!(s.players[1].inv.main.iter().any(|i| i.as_ref().is_some_and(|i| i.id == 264)), "다른 사람이 주움");
        assert!(got(&s, "diamondsToYou"));
    }
}
