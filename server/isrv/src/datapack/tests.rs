//! ---- isdpack ---- 데이터팩 단위 시험 (팩은 시험이 직접 만든 작은 것)
use super::*;
use crate::proto::Item;

fn srv16(tag: &str) -> Server {
    crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
    let mut s = crate::randtick::tests::overworld(tag);
    s.props.ver = crate::ver::SrvVer::V1_16_5;
    s
}

fn put(s: &Server, pack: &str, rel: &str, text: &str) {
    let p = s.level.dir.join("datapacks").join(pack).join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn meta(s: &Server, pack: &str) {
    put(s, pack, "pack.mcmeta", r##"{"pack":{"pack_format":6,"description":"isdpack 시험"}}"##);
}

fn run(s: &mut Server, l: &str) -> Vec<String> {
    crate::cmd::run_at_perm(s, None, None, l, (0.0, 4.0, 0.0))
}

fn score(s: &Server, who: &str, obj: &str) -> Option<i32> {
    s.scoreboard.score(who, obj).map(|x| x.value)
}

fn done() {
    ACTIVE.with(|a| *a.borrow_mut() = None);
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn scan_configure_and_level_dat() {
    let mut s = srv16("dp-scan");
    meta(&s, "b");
    meta(&s, "a");
    // pack.mcmeta 없는 폴더·description 없는 팩은 없는 것
    put(&s, "nometa", "data/x/functions/f.mcfunction", "say x");
    put(&s, "nodesc", "pack.mcmeta", r##"{"pack":{"pack_format":6}}"##);
    // zip 팩
    let z = zip::write_stored(&[("pack.mcmeta", br##"{"pack":{"pack_format":5,"description":"zip"}}"##), ("data/z/functions/hi.mcfunction", b"say hi\n")]);
    std::fs::write(s.level.dir.join("datapacks/z.zip"), z).unwrap();
    boot(&mut s);
    let ids: Vec<&String> = s.dpack.available.keys().collect();
    assert_eq!(ids, ["file/a", "file/b", "file/z.zip", "vanilla"]);
    // 기본 Enabled [vanilla] + 새 팩 이름순 자동
    assert_eq!(s.dpack.selected, ["vanilla", "file/a", "file/b", "file/z.zip"]);
    assert!(s.func12.map.contains_key("z:hi"), "zip 안 함수");
    let (en, dis) = read_config(&s.level.data);
    assert_eq!(en, s.dpack.selected);
    assert!(dis.is_empty());
    // 끄기 → Disabled 에 남고 다시 읽기(/reload)해도 안 켜짐
    let o = run(&mut s, "datapack disable \"file/a\"");
    assert!(o[0].contains("commands.datapack.modify.disable"), "{o:?}");
    assert_eq!(read_config(&s.level.data).1, ["file/a"]);
    run(&mut s, "reload");
    assert!(!s.dpack.selected.contains(&"file/a".to_string()));
    // 켜기 first / before
    let o = run(&mut s, "datapack enable \"file/a\" first");
    assert!(o[0].contains("commands.datapack.modify.enable"), "{o:?}");
    assert_eq!(s.dpack.selected[0], "file/a");
    assert!(run(&mut s, "datapack enable \"file/a\"")[0].contains("commands.datapack.enable.failed"));
    assert!(run(&mut s, "datapack disable \"file/nope\"")[0].contains("commands.datapack.unknown"));
    run(&mut s, "datapack disable \"file/b\"");
    run(&mut s, "datapack enable \"file/b\" before vanilla");
    assert_eq!(s.dpack.selected, ["file/a", "file/b", "vanilla", "file/z.zip"]);
    let o = run(&mut s, "datapack list");
    assert!(o[0].contains("commands.datapack.list.enabled.success") && o[0].contains("\"4\"") && o[0].contains("pack.source.world"), "{o:?}");
    assert!(o[1].contains("commands.datapack.list.available.none"), "{o:?}");
    // level.dat 다시 읽어 같은 순서 (configure 는 Enabled 차례를 지킨다)
    let (en, dis) = read_config(&s.level.data);
    assert_eq!(configure(&s.dpack.available, &en, &dis), s.dpack.selected);
    done();
}

#[test]
fn functions_load_tick_tags_and_chain() {
    let mut s = srv16("dp-fn");
    meta(&s, "t");
    run(&mut s, "scoreboard objectives add n dummy");
    put(&s, "t", "data/t/functions/load.mcfunction", "# 처음\nscoreboard players add load n 1\n");
    put(&s, "t", "data/t/functions/tick.mcfunction", "scoreboard players add tick n 1\n");
    put(&s, "t", "data/t/functions/two.mcfunction", "function t:one\nfunction t:one\nscoreboard players add two n 1\n");
    put(&s, "t", "data/t/functions/one.mcfunction", "scoreboard players add one n 1\n");
    put(&s, "t", "data/t/functions/bad.mcfunction", "say ok\n/say slash\n");
    put(&s, "t", "data/t/functions/op.mcfunction", "op someone\n");
    put(&s, "t", "data/minecraft/tags/functions/load.json", r##"{"values":["t:load"]}"##);
    put(&s, "t", "data/minecraft/tags/functions/tick.json", r##"{"values":["t:tick"]}"##);
    put(&s, "t", "data/t/tags/functions/both.json", r##"{"values":["t:one","#minecraft:load",{"id":"t:missing","required":false}]}"##);
    put(&s, "t", "data/t/tags/functions/broken.json", r##"{"values":["t:missing"]}"##);
    boot(&mut s);
    assert!(!s.func12.map.contains_key("t:bad"), "/ 로 시작하는 줄 → 함수 통째로 버림");
    assert!(!s.func12.map.contains_key("t:op"), "권한 3 명령은 함수 권한 2 로 못 읽음");
    assert_eq!(s.func12.tags.get("t:both").unwrap(), &["t:one", "t:load"]);
    assert!(!s.func12.tags.contains_key("t:broken"));
    // 첫 틱: tick 먼저, 그다음 load 한 번
    tick(&mut s);
    tick(&mut s);
    assert_eq!((score(&s, "tick", "n"), score(&s, "load", "n")), (Some(2), Some(1)));
    // 안에서 부른 함수: 1(function) + 1(펼침) + 1 … = 2 + 2×2 + 1 = 7
    let o = run(&mut s, "function t:two");
    assert!(o[0].contains("commands.function.success.single") && o[0].contains("\"7\""), "{o:?}");
    assert_eq!((score(&s, "one", "n"), score(&s, "two", "n")), (Some(2), Some(1)));
    let o = run(&mut s, "function #t:both");
    assert!(o[0].contains("commands.function.success.multiple") && o[0].contains("\"2\""), "{o:?}");
    assert!(run(&mut s, "function t:nope")[0].contains("arguments.function.unknown"));
    assert!(run(&mut s, "function #t:nope")[0].contains("arguments.function.tag.unknown"));
    // maxCommandChainLength
    run(&mut s, "gamerule maxCommandChainLength 3");
    assert!(run(&mut s, "function t:two")[0].contains("\"3\""));
    run(&mut s, "gamerule maxCommandChainLength 65536");
    // /reload: load 다시
    assert!(run(&mut s, "reload")[0].contains("commands.reload.success"));
    tick(&mut s);
    // (#t:both 가 t:load 를 한 번 더 불렀으므로 1+1+reload 1 = 3)
    assert_eq!(score(&s, "load", "n"), Some(3));
    assert_eq!(run_function(&mut s, "#minecraft:load"), Ok(1));
    done();
}

#[test]
fn tags_replace_merge_and_vanilla() {
    let mut s = srv16("dp-tags");
    meta(&s, "a");
    meta(&s, "b");
    put(&s, "a", "data/t/tags/blocks/x.json", r##"{"values":["minecraft:stone","#minecraft:logs"]}"##);
    put(&s, "b", "data/t/tags/blocks/x.json", r##"{"replace":true,"values":["minecraft:dirt"]}"##);
    put(&s, "a", "data/t/tags/items/y.json", r##"{"values":["minecraft:diamond","minecraft:nope"]}"##);
    put(&s, "a", "data/minecraft/tags/blocks/logs.json", r##"{"values":["minecraft:glass"]}"##);
    put(&s, "a", "data/t/tags/entity_types/z.json", r##"{"values":["#minecraft:skeletons","minecraft:zombie"]}"##);
    boot(&mut s);
    let a = active().unwrap();
    assert_eq!(a.tags.get("blocks", "t:x").unwrap(), &["minecraft:dirt"], "뒤 팩 replace");
    assert!(a.tags.get("items", "t:y").is_none(), "없는 아이템(필수) → 태그 못 읽음");
    let logs = a.tags.get("blocks", "minecraft:logs").unwrap();
    assert!(logs.contains(&"minecraft:oak_log".to_string()) && logs.last().unwrap() == "minecraft:glass", "vanilla + 팩 더하기 {logs:?}");
    // 1.8 본문 블록으로 묻기: 참나무(17:0)·유리(20)
    assert!(a.tags.block_has("minecraft:logs", 17 << 4) && a.tags.block_has("minecraft:logs", 20 << 4) && !a.tags.block_has("minecraft:logs", 1 << 4));
    assert!(a.tags.item_has("minecraft:planks", 5, 2), "자작나무 판자");
    assert!(a.tags.entity_has("t:z", "minecraft:wither_skeleton") && a.tags.entity_has("t:z", "minecraft:zombie"));
    // 태그 패킷: 정품 순서(blocks·items·fluids·entity_types) 로 다시 읽어 새 태그가 들어 있나
    let pk = a.tags.packet();
    let mut b = crate::proto::Buf::new(&pk);
    let mut names = vec![];
    for _ in 0..4 {
        let n = b.varint().unwrap();
        for _ in 0..n {
            names.push(b.string(256).unwrap());
            let c = b.varint().unwrap();
            for _ in 0..c {
                b.varint().unwrap();
            }
        }
    }
    assert_eq!(b.left(), 0);
    assert!(names.contains(&"t:x".to_string()) && names.contains(&"t:z".to_string()) && names.contains(&"minecraft:logs".to_string()));
    done();
}

fn craft(slots: &[Option<Item>], n: usize) -> Option<(Item, usize)> {
    crate::craft::find(&crate::craft::Grid { slots, w: n, h: n }, &|_| None)
}

#[test]
fn recipes_crafting_smelting_and_skip() {
    let mut s = srv16("dp-recipe");
    meta(&s, "r");
    // 흙 두 개 세로 → 다이아 3 (모양 깎기: 앞 빈 칸)
    put(&s, "r", "data/r/recipes/dirt_diamond.json", r##"{"type":"minecraft:crafting_shaped","pattern":[" D"," D"],"key":{"D":{"item":"minecraft:dirt"}},"result":{"item":"minecraft:diamond","count":3}}"##);
    put(&s, "r", "data/r/recipes/planks.json", r##"{"type":"crafting_shapeless","ingredients":[{"tag":"minecraft:planks"},{"item":"minecraft:cobblestone"}],"result":{"item":"minecraft:emerald"}}"##);
    put(&s, "r", "data/r/recipes/cook.json", r##"{"type":"minecraft:smelting","ingredient":{"item":"minecraft:dirt"},"result":"minecraft:gold_ingot","experience":0.5}"##);
    put(&s, "r", "data/r/recipes/new.json", r##"{"type":"minecraft:crafting_shapeless","ingredients":[{"item":"minecraft:netherite_scrap"}],"result":{"item":"minecraft:dirt"}}"##);
    put(&s, "r", "data/r/recipes/cut.json", r##"{"type":"minecraft:stonecutting","ingredient":{"item":"minecraft:stone"},"result":"minecraft:stone_slab","count":2}"##);
    put(&s, "r", "data/r/recipes/broken.json", r##"{"type":"minecraft:crafting_shaped","pattern":["X"],"key":{},"result":{"item":"minecraft:dirt"}}"##);
    boot(&mut s);
    let a = active().unwrap();
    // ---- isflat ---- 1.16.5 모드는 내장 vanilla 팩에 새 아이템 조합법이 있고, 네더라이트 조각·석재 절단도 읽는다
    assert_eq!(a.recipes.crafting.iter().filter(|r| r.0.starts_with("r:")).count(), 3);
    assert!(!a.recipes.skipped.iter().any(|x| x.0 == "r:new" || x.0 == "r:cut"), "{:?}", a.recipes.skipped);
    assert!(a.recipes.stonecutting.iter().any(|r| r.0 == "r:cut" && r.2.count == 2));
    let mut g = vec![None; 9];
    g[0] = Some(Item::new(3, 1, 0));
    g[3] = Some(Item::new(3, 1, 0));
    let (o, k) = craft(&g, 3).expect("흙 세로");
    assert_eq!((o.id, o.count, k >= recipe::PACK_BASE), (264, 3, true));
    let g = vec![Some(Item::new(5, 1, 3)), Some(Item::new(4, 1, 0)), None, None];
    assert_eq!(craft(&g, 2).unwrap().0.id, 388, "판자 태그 + 조약돌");
    assert_eq!(crate::craft::smelt(&Item::new(3, 1, 0)).unwrap().out.id, 266);
    // 내장 조합법도 그대로 (막대기)
    let g = vec![Some(Item::new(5, 1, 0)), None, Some(Item::new(5, 1, 0)), None];
    assert_eq!(craft(&g, 2).unwrap().0.id, 280);
    // vanilla 끄면 내장 조합법·화로 없음
    run(&mut s, "datapack disable vanilla");
    assert!(craft(&g, 2).is_none());
    assert!(crate::craft::smelt(&Item::new(4, 1, 0)).is_none());
    done();
}

#[test]
fn loot_block_entity_chest() {
    let mut s = srv16("dp-loot");
    meta(&s, "l");
    put(&s, "l", "data/minecraft/loot_tables/blocks/dirt.json", r##"{"type":"block","pools":[{"rolls":1,"entries":[{"type":"item","name":"minecraft:diamond","functions":[{"function":"set_count","count":{"min":2,"max":2}}]}]}]}"##);
    put(&s, "l", "data/minecraft/loot_tables/blocks/stone.json", r##"{"pools":[{"rolls":1,"entries":[{"type":"alternatives","children":[{"type":"item","name":"minecraft:emerald","conditions":[{"condition":"match_tool","predicate":{"item":"minecraft:diamond_pickaxe"}}]},{"type":"item","name":"minecraft:coal"}]}]}]}"##);
    put(&s, "l", "data/minecraft/loot_tables/entities/zombie.json", r##"{"pools":[{"rolls":1,"entries":[{"type":"item","name":"minecraft:apple","conditions":[{"condition":"killed_by_player"}]}]}]}"##);
    put(&s, "l", "data/l/loot_tables/chest.json", r##"{"pools":[{"rolls":3,"entries":[{"type":"item","name":"minecraft:gold_ingot","functions":[{"function":"set_count","count":5}]}]}]}"##);
    put(&s, "l", "data/l/predicates/always.json", r##"{"condition":"random_chance","chance":1.0}"##);
    put(&s, "l", "data/minecraft/loot_tables/blocks/sand.json", r##"{"pools":[{"rolls":1,"conditions":[{"condition":"reference","name":"l:always"}],"entries":[{"type":"item","name":"minecraft:glass"}]}]}"##);
    boot(&mut s);
    let d = crate::drops::drops(3 << 4, None, 7);
    assert_eq!(d.iter().map(|i| (i.id, i.count)).collect::<Vec<_>>(), [(264, 2)]);
    assert_eq!(crate::drops::drops(1 << 4, Some(&Item::new(278, 1, 0)), 1)[0].id, 388);
    assert_eq!(crate::drops::drops(1 << 4, None, 1)[0].id, 263);
    assert_eq!(crate::drops::drops(12 << 4, None, 1)[0].id, 20, "술어 reference");
    // 팩에 없는 블록은 내장 그대로 (자갈 → 자갈/부싯돌)
    assert!(!crate::drops::drops(2 << 4, None, 1).is_empty());
    assert_eq!(loot::entity_override("minecraft:zombie", true, Some("minecraft:player"), 0, false, 1).unwrap()[0].id, 260);
    assert!(loot::entity_override("minecraft:zombie", false, None, 0, false, 1).unwrap().is_empty());
    assert!(loot::entity_override("minecraft:pig", true, None, 0, false, 1).is_none(), "팩에 없으면 내장");
    // 상자 채우기: 금 5 × 3 → 27 칸 중 3 칸 이상 (나누기)
    let slots = vec![None; 27];
    let f = loot::fill("l:chest", &slots, 42, &pred::Ctx::default());
    assert_eq!(f.iter().map(|x| x.1.count as i32).sum::<i32>(), 15);
    assert!(f.len() >= 3);
    done();
}

/// ---- s1165b ---- 정품 jar 가 있을 때만 (ISRV_VANILLA_JAR): 기본 발전 과제 읽기·자리(ak TreeNodePosition)·0x57 꼴.
/// ISRV_ADV_POS=파일 이면 `id x y` 를 써서 정품 서버 덤프(tools/s1165b/advpos.sh)와 대조한다
#[test]
fn s1165b_vanilla_advancements() {
    if std::env::var_os("ISRV_VANILLA_JAR").is_none() {
        eprintln!("ISRV_VANILLA_JAR 없음 — 건너뜀");
        return;
    }
    let f = super::res::Files::Builtin;
    let mgr = super::res::Manager { packs: vec![("vanilla", &f)] };
    let b = super::advance::load(&mgr);
    assert_eq!(b.list.len(), super::res::vanilla_adv_total(), "jar 의 발전 과제 전부 (1.16.5 = 927: 기본 80 + recipes/ 847)");
    let root = b.list.iter().position(|a| a.id == "minecraft:story/root").unwrap();
    assert_eq!(b.pos[root].0, 0.0);
    let ms = b.list.iter().position(|a| a.id == "minecraft:story/mine_stone").unwrap();
    assert_eq!(b.pos[ms].0, 1.0, "깊이 1");
    if let Some(out) = std::env::var_os("ISRV_ADV_POS") {
        let mut t = String::new();
        for (i, a) in b.list.iter().enumerate() {
            if a.display.is_some() {
                t.push_str(&format!("{} {} {}\n", a.id, b.pos[i].0, b.pos[i].1));
            }
        }
        std::fs::write(out, t).unwrap();
    }
}

/// ---- isdpack2 ---- cmd13 디스패처: 함수 줄 미리 읽기 · 함수 안 execute/function · 블록·아이템·엔티티 태그 인수 · /clear
#[test]
fn cmd13_functions_and_tag_arguments() {
    let mut s = srv16("dp-c13");
    meta(&s, "t");
    run(&mut s, "scoreboard objectives add n dummy");
    put(&s, "t", "data/t/functions/ok.mcfunction", "execute as @a run scoreboard players add @s n 1\nfunction t:inner\nexecute if block 2 10 2 #minecraft:logs run function t:inner\n");
    put(&s, "t", "data/t/functions/inner.mcfunction", "scoreboard players add inner n 1\n");
    put(&s, "t", "data/t/functions/badarg.mcfunction", "say fine\nkill @q\n");
    put(&s, "t", "data/t/functions/trailing.mcfunction", "time set day extra\n");
    put(&s, "t", "data/t/functions/legacy.mcfunction", "tellraw @a {\"text\":\"x\"}\n");
    put(&s, "t", "data/t/functions/self.mcfunction", "tag @s add ran\n");
    boot(&mut s);
    assert!(s.func12.map.contains_key("t:ok") && s.func12.map.contains_key("t:legacy"));
    assert!(!s.func12.map.contains_key("t:badarg"), "인수가 틀린 줄 → 함수 통째로 버림 (cy.a)");
    assert!(!s.func12.map.contains_key("t:trailing"), "남은 글자 → 버림");
    tick(&mut s);
    assert!(run(&mut s, "setblock 2 10 2 minecraft:oak_log")[0].contains("commands.setblock.success"));
    // 줄 3 + 부른 함수 펼침 2 + 그 안 줄 2 = 7
    let o = run(&mut s, "function t:ok");
    assert!(o[0].contains("commands.function.success.single") && o[0].contains("\"7\""), "{o:?}");
    assert_eq!(score(&s, "inner", "n"), Some(2));
    // 블록 태그: setblock 은 거절(문맥 없음), execute if block 은 됨, 없는 태그는 실행 때 오류
    let o = run(&mut s, "setblock 3 10 3 #minecraft:logs");
    assert!(o[0].contains("argument.block.tag.disallowed") && o.len() == 1, "{o:?}");
    assert!(run(&mut s, "execute if block 2 10 2 #minecraft:logs")[0].contains("commands.execute.conditional.pass"));
    assert!(run(&mut s, "execute if block 2 10 2 #minecraft:logs[axis=y]")[0].contains("commands.execute.conditional.pass"));
    assert!(run(&mut s, "execute if block 2 10 2 #minecraft:logs[axis=x]")[0].contains("commands.execute.conditional.fail"));
    assert!(run(&mut s, "execute if block 2 10 2 #minecraft:nope")[0].contains("arguments.block.tag.unknown"));
    let o = run(&mut s, "fill 0 9 0 4 11 4 minecraft:stone replace #minecraft:logs");
    assert!(o[0].contains("commands.fill.success") && o[0].contains("\"1\""), "{o:?}");
    assert_eq!(s.world.get(2, 10, 2) >> 4, 1);
    // 엔티티 태그
    run(&mut s, "summon minecraft:skeleton 3 10 3");
    run(&mut s, "summon minecraft:zombie 3 10 4");
    let o = run(&mut s, "execute if entity @e[type=#minecraft:skeletons]");
    assert!(o[0].contains("pass_count") && o[0].contains("\"1\""), "{o:?}");
    let o = run(&mut s, "execute if entity @e[type=!#minecraft:skeletons,type=!minecraft:player]");
    assert!(o[0].contains("pass_count") && o[0].contains("\"1\""), "{o:?}");
    // clear + 아이템 태그
    let _rx = crate::randtick::tests::add_player(&mut s, 1.0, 10.0, 1.0);
    let name = s.players[0].name.clone();
    s.players[0].inv.main[0] = Some(Item::new(17, 5, 0));
    s.players[0].inv.main[1] = Some(Item::new(264, 3, 0));
    let o = run(&mut s, &format!("clear {name} minecraft:diamond 0"));
    assert!(o[0].contains("commands.clear.test.single") && o[0].contains("\"3\""), "{o:?}");
    let o = run(&mut s, &format!("clear {name} #minecraft:logs"));
    assert!(o[0].contains("commands.clear.success.single") && o[0].contains("\"5\""), "{o:?}");
    assert!(s.players[0].inv.main[0].is_none() && s.players[0].inv.main[1].is_some());
    assert!(run(&mut s, &format!("clear {name} #minecraft:logs"))[0].contains("clear.failed.single"));
    assert!(run(&mut s, &format!("clear {name} #isd:nope"))[0].contains("arguments.item.tag.unknown"));
    // 함수 안 @s = 부른 플레이어 (execute as … run function)
    run(&mut s, &format!("execute as {name} run function t:self"));
    assert!(crate::tags::get(&s, crate::cmd_sel::Target::Player(0)).contains(&"ran".to_string()));
    // 탭 완성 (ask_server): 함수·태그 이름, 팩 이름
    run(&mut s, &format!("op {name}"));
    let c = crate::cmd::complete(&s, 0, "/function t:in");
    assert_eq!(c, ["t:inner"]);
    let c = crate::cmd::complete(&s, 0, "/datapack disable ");
    assert!(c.contains(&"\"file/t\"".to_string()) && c.contains(&"vanilla".to_string()), "{c:?}");
    done();
}

/// ---- fin1165 ---- 전수 대조 d: 진홍·뒤틀린 문(확장 블록)·색 침대·표지판 나무 종류가 /setblock destroy 에서 정품처럼 떨어지나
#[test]
fn 떨굼_확장_문_침대_표지판() {
    let mut srv = srv16("dp-drop16");
    boot(&mut srv);
    {
        let st = |n: &str, p: &[(&str, &str)]| {
            let ps: Vec<(String, String)> = p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            crate::flat::state_of(n, &ps).expect(n)
        };
        let name = |v: &[crate::proto::Item]| v.iter().map(|i| format!("{}x{}", crate::v1165::tables::item16(i.id, i.damage).and_then(crate::v1165::tables::item_name16).unwrap_or("?"), i.count)).collect::<Vec<_>>().join(" ");
        let lower = st("minecraft:crimson_door", &[("half", "lower")]);
        let raw = crate::flat::up(lower);
        let d = crate::drops::drops_at(raw, Some(lower), None, 1, false);
        eprintln!("[fin1165] crimson_door lower raw={}:{} → {}", raw >> 4, raw & 15, name(&d));
        assert_eq!(name(&d), "crimson_doorx1");
        let upper = st("minecraft:crimson_door", &[("half", "upper")]);
        let d = crate::drops::drops_at(crate::flat::up(upper), Some(upper), None, 1, false);
        assert_eq!(name(&d), "", "위칸은 없음 (half=lower)");
        let wall = st("minecraft:spruce_wall_sign", &[]);
        let mut d = crate::drops::drops_at(crate::flat::up(wall), Some(wall), None, 1, false);
        crate::drops::fix16(crate::flat::up(wall) >> 4, "spruce_wall_sign", &mut d);
        assert_eq!(name(&d), "spruce_signx1");
        let anvil = (145 << 4) | 8;
        assert_eq!(name(&crate::drops::drops_any(anvil, 1)), "damaged_anvilx1");
        assert_eq!(name(&crate::drops::drops_any(30 << 4, 1)), "stringx1");
        // 정품 1.16 서버 전수 대조 pu4: 바다 랜턴 = 프리즈마린 수정 2~3, 눈 블록 = 눈덩이 4 (도구 조건 없음)
        let sl = st("minecraft:sea_lantern", &[]);
        let d = crate::drops::drops_at(crate::flat::up(sl), Some(sl), None, 1, true);
        assert!(name(&d).starts_with("prismarine_crystalsx"), "{}", name(&d));
        let sb = st("minecraft:snow_block", &[]);
        assert_eq!(name(&crate::drops::drops_any(crate::flat::up(sb), 1)), "snowballx4", "플레이어 없이 부숨");
        assert_eq!(name(&crate::drops::drops_at(crate::flat::up(sb), Some(sb), None, 1, true)), "", "손으로 캐면 없음 (requiresCorrectToolForDrops)");
    }
    done();
}
