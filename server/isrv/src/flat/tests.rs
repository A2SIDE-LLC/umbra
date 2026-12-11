use super::*;
use crate::ver::{set_current, SrvVer};

fn v16<T>(f: impl FnOnce() -> T) -> T {
    set_current(SrvVer::V1_16_5);
    let r = f();
    set_current(SrvVer::V1_8_9);
    r
}

#[test]
fn 표_번호_왕복() {
    let t = table();
    assert_eq!(t.blocks.len(), 232);
    assert_eq!(t.blocks.iter().map(|b| b.st.len()).sum::<usize>(), 8422);
    assert!(t.last_id < 4096 && t.last_id < ITEM_FIRST, "확장 블록 id 가 아이템 번호와 안 겹침");
    for b in &t.blocks {
        for i in 0..b.st.len() {
            let raw = b.raw(i);
            assert_eq!(down(raw), Some(b.s0 + i as u32), "{}", b.name);
            assert_eq!(up(b.s0 + i as u32), raw, "{}", b.name);
        }
    }
    // 1.16 전역 상태 17112 개 모두 Palette 이름·속성 ↔ 번호 왕복
    let n = t.all.last().map(|b| b.1 + b.2.iter().map(|p| p.1.len() as u32).product::<u32>()).unwrap();
    assert_eq!(n, 17112);
    for s in 0..n {
        let (name, props) = props_of(s).unwrap();
        let p: Vec<(String, String)> = props.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        assert_eq!(state_of(name, &p), Some(s), "{name}");
    }
    // 기본 상태: 빠진 속성은 기본값 (계단 기본 = north·bottom·straight·waterlogged=false)
    let s = state_of("minecraft:blackstone_stairs", &[]).unwrap();
    let (_, p) = props_of(s).unwrap();
    assert!(p.contains(&("waterlogged", "false")) && p.contains(&("half", "bottom")), "{p:?}");
    assert_eq!(state_of("minecraft:stone", &[]), Some(1));
}

#[test]
fn 블록_줄과_이름은_1165_에서만() {
    let b = block("blackstone").unwrap();
    assert_eq!(crate::block::row(b.id).name, "unknown", "1.8.9 서버에서는 확장 번호가 없다(v5 자리)");
    v16(|| {
        let r = crate::block::row(b.id);
        assert_eq!((r.name, r.hardness, r.opacity, r.opaque_cube), ("blackstone", 1.5, 15, true));
        assert_eq!(crate::block::block_by_name("minecraft:blackstone"), Some(b.id));
        assert_eq!(crate::block::sanitize(b.id << 4), b.id << 4);
        let it = crate::block::item_by_name("netherite_ingot").unwrap();
        assert!(it.id >= ITEM_FIRST && it.block < 0);
        assert_eq!(crate::block::item(it.id as i32).unwrap().name, "netherite_ingot");
        let bs = crate::block::item_by_name("blackstone").unwrap();
        assert_eq!(bs.block, b.id as i32, "블록 아이템 → 확장 블록");
        // 1.16 아이템 번호 왕복 (와이어)
        let n16 = crate::v1165::tables::item16(it.id as i16, 0).unwrap();
        assert_eq!(crate::v1165::tables::item_name16(n16), Some("netherite_ingot"));
        assert_eq!(crate::v1165::tables::item12(n16), Some((it.id as i16, 0)));
        // 도구: 블랙스톤은 곡괭이 필요 (requiresCorrectToolForDrops), 돌 곡괭이 힘 4
        let pick = crate::proto::Item::new(274, 1, 0);
        assert_eq!(crate::dig::tool(Some(&pick), b.id), (4.0, true));
        assert!(!crate::dig::can_harvest(None, b.id));
        // 해초는 바꿀 수 있는 칸
        assert!(crate::block::replaceable(block("seagrass").unwrap().id));
        assert!(!crate::block::replaceable(b.id));
    });
    assert!(crate::block::item_by_name("netherite_ingot").is_none(), "1.8.9 서버엔 없는 아이템");
    assert_eq!(crate::v1165::tables::item12(crate::v1165::tables::item16(1, 0).unwrap()), Some((1, 0)));
}

#[test]
fn 청크_1165_왕복_보존칸() {
    v16(|| {
        let bs = block("blackstone_stairs").unwrap();
        let mut c = crate::chunk::Chunk::empty(2, -3, true);
        c.flat = true;
        c.set(1, 64, 1, 1 << 4); // 돌 (1.8 번호)
        let k = bs.with(bs.def, "facing", "east");
        c.set(2, 64, 1, bs.raw(k)); // 새 블록
        // 물 잠긴 참나무 계단 (1.8 번호 53 + 보존 칸)
        let oak = state_of("minecraft:oak_stairs", &[("waterlogged".into(), "true".into()), ("facing".into(), "west".into())]).unwrap();
        let raw = up(oak);
        assert_eq!(raw >> 4, 53);
        c.set(3, 64, 1, raw);
        c.set_keep(3, 64, 1, oak);
        c.biomes = [4; 256];
        c.recalc_height();
        c.light_populated = true;
        let n = c.to_nbt(77);
        assert_eq!(n.int("DataVersion"), 2586);
        let lv = n.compound("Level").unwrap();
        assert_eq!(lv.ints("Biomes").map(|b| b.len()), Some(1024));
        let sec = lv.list("Sections")[0].compound().unwrap();
        assert!(sec.longs("BlockStates").is_some() && !sec.list("Palette").is_empty());
        // nbt 바이트로 한 번 더 (long 배열 직렬화)
        let bytes = crate::nbt::write(&n);
        let back = crate::nbt::read(&bytes).unwrap();
        let d = crate::chunk::Chunk::from_nbt(&back, true).unwrap();
        assert!(d.flat);
        assert_eq!((d.x, d.z), (2, -3));
        assert_eq!(d.get(1, 64, 1), 1 << 4);
        assert_eq!(d.get(2, 64, 1), bs.raw(k));
        assert_eq!(d.get(3, 64, 1), raw);
        assert_eq!(d.keep_at(3, 64, 1), Some(oak), "물 잠김 보존");
        assert_eq!(d.biome(5, 5), 4);
        // 칸을 바꾸면 보존 칸이 사라진다
        let mut d = d;
        d.set(3, 64, 1, 0);
        assert_eq!(d.keep_at(3, 64, 1), None);
    });
}

#[test]
fn 놓기_규칙() {
    v16(|| {
        let bs = block("blackstone_stairs").unwrap();
        let c = place::Ctx { face: 1, cursor: (0.5, 1.0, 0.5), yaw: 0.0, pitch: 0.0, replaced: 0x90 };
        let s = super::place::tests_rules(bs.s0 + bs.def as u32, &c);
        let (_, p) = props_of(s).unwrap();
        // yaw 0 = 남쪽을 봄 → 계단 facing south, 윗면 → bottom, 물 원천 → waterlogged
        assert!(p.contains(&("facing", "south")) && p.contains(&("half", "bottom")) && p.contains(&("waterlogged", "true")), "{p:?}");
        let log = block("crimson_stem").unwrap();
        let c = place::Ctx { face: 4, cursor: (0.0, 0.5, 0.5), yaw: 0.0, pitch: 0.0, replaced: 0 };
        let s = super::place::tests_rules(log.s0 + log.def as u32, &c);
        assert_eq!(props_of(s).unwrap().1, vec![("axis", "x")]);
        // 용광로: 바라보는 방향 반대 (yaw 90 = 서쪽을 봄 → east)
        let bf = block("blast_furnace").unwrap();
        let c = place::Ctx { face: 1, cursor: (0.5, 1.0, 0.5), yaw: 90.0, pitch: 0.0, replaced: 0 };
        let s = super::place::tests_rules(bf.s0 + bf.def as u32, &c);
        assert!(props_of(s).unwrap().1.contains(&("facing", "east")));
        // 반 블록 아래쪽 윗면을 누르면 겹
        let sl = block("blackstone_slab").unwrap();
        let bottom = sl.with(sl.def, "type", "bottom");
        let it = item_named("blackstone_slab").unwrap();
        let p = place::placement(it.id as i16, sl.raw(bottom), 1, (0.5, 1.0, 0.5)).unwrap();
        assert!(p.at_clicked);
        assert_eq!(ext(p.state).map(|(b, i)| b.get(i, "type")), Some(Some("double")));
    });
}

#[test]
fn 팩_파일() {
    let l = pack_list("loot_tables/blocks");
    assert!(l.contains(&"loot_tables/blocks/blackstone.json".to_string()));
    let v: serde_json::Value = serde_json::from_slice(&pack_file("loot_tables/blocks/blackstone.json").unwrap()).unwrap();
    assert_eq!(v["type"], "minecraft:block");
    let r = pack_list("recipes");
    assert!(r.iter().any(|p| p == "recipes/blackstone_stairs_from_blackstone_stonecutting.json"), "석재 절단기 조합법");
}

#[test]
fn 블록엔티티_1165_왕복() {
    use crate::nbt::{Compound, Tag};
    v16(|| {
        let mut c = crate::chunk::Chunk::empty(0, 0, true);
        c.flat = true;
        let bf = block("blast_furnace").unwrap();
        c.set(1, 4, 1, bf.raw(bf.def));
        c.set(2, 4, 1, 54 << 4 | 2);
        let item = |id: Tag, dmg: i16, slot: i8| {
            let mut i = Compound::new();
            i.set("Slot", Tag::Byte(slot));
            i.set("id", id);
            i.set("Count", Tag::Byte(1));
            i.set("Damage", Tag::Short(dmg));
            Tag::Compound(i)
        };
        let te = |id: &str, x: i32, items: Vec<Tag>| {
            let mut t = Compound::new();
            t.set("id", Tag::Str(id.into()));
            t.set("x", Tag::Int(x));
            t.set("y", Tag::Int(4));
            t.set("z", Tag::Int(1));
            t.set("Items", Tag::List(10, items));
            Tag::Compound(t)
        };
        let ingot = item_named("netherite_ingot").unwrap().id as i16;
        c.extra.set(
            "TileEntities",
            Tag::List(10, vec![te("Furnace", 1, vec![]), te("Chest", 2, vec![item(Tag::Str("minecraft:planks".into()), 2, 0), item(Tag::Short(276), 5, 1), item(Tag::Short(ingot), 0, 2)])]),
        );
        crate::ver::set_current(SrvVer::V1_8_9); // 작업 스레드처럼
        let n = c.to_nbt(0);
        crate::ver::set_current(SrvVer::V1_16_5);
        let tes = n.compound("Level").unwrap().list("TileEntities");
        let f = tes[0].compound().unwrap();
        assert_eq!(f.str("id"), "minecraft:blast_furnace");
        let ch = tes[1].compound().unwrap();
        assert_eq!(ch.str("id"), "minecraft:chest");
        let it = ch.list("Items");
        let names: Vec<&str> = it.iter().map(|t| t.compound().unwrap().str("id")).collect();
        assert_eq!(names, ["minecraft:birch_planks", "minecraft:diamond_sword", "minecraft:netherite_ingot"]);
        assert_eq!(it[1].compound().unwrap().compound("tag").map(|t| t.int("Damage")), Some(5));
        assert!(it[0].compound().unwrap().get("Damage").is_none());
        // 되읽기 → 1.8 꼴
        let d = crate::chunk::Chunk::from_nbt(&n, true).unwrap();
        let tes = d.extra.list("TileEntities");
        assert_eq!(tes[0].compound().unwrap().str("id"), "Furnace");
        let it = tes[1].compound().unwrap().list("Items");
        let p = crate::proto::Item::from_nbt(it[0].compound().unwrap()).unwrap();
        assert_eq!((p.id, p.damage), (5, 2));
        let p = crate::proto::Item::from_nbt(it[1].compound().unwrap()).unwrap();
        assert_eq!((p.id, p.damage), (276, 5));
        let p = crate::proto::Item::from_nbt(it[2].compound().unwrap()).unwrap();
        assert_eq!(p.id, ingot);
    });
}

// ---- fin1165 ---- shino 제보 105 (자석석 → 해골 머리, 라임 침대 → 빨간 침대): 1.16 블록 아이템 전부
// ① 와이어 왕복 (1.16 번호 → 서버 아이템 → 1.16 번호) ② 윗면에 놓은 블록 이름 = 정품 BlockItem 의 블록 (이름이 같은 것)
#[test]
fn 블록_아이템_전부_왕복과_놓기() {
    v16(|| {
        let mut bad = vec![];
        for i in 0..976 {
            let Some(n) = crate::v1165::tables::item_name16(i) else { continue };
            let full = format!("minecraft:{n}");
            let Some(s0) = state_of(&full, &[]) else { continue }; // 블록 아이템만 (이름 = 블록)
            // 윗면 놓기로 못 보는 것: 벽에만 붙는 것(사다리·철사 덫 갈고리) · 깃발(아이템 쪽 놓기 길) · 밀(블록 아이템 아님 — 씨앗이 놓음)
            // ---- gui1165 ---- 셜커 상자: 보라 = 229, 무색 = 확장 아이템 — 둘 다 왕복·놓기를 본다
            if matches!(n, "air" | "ladder" | "tripwire_hook" | "wheat") || n.ends_with("_banner") {
                continue;
            }
            let _ = s0;
            let Some((id, m)) = crate::v1165::tables::item12(i) else {
                bad.push(format!("{n}: item12 없음"));
                continue;
            };
            let back = crate::v1165::tables::item16(id, m);
            if back != Some(i) {
                bad.push(format!("{n}: 왕복 ({id},{m}) → {:?}", back.and_then(crate::v1165::tables::item_name16)));
            }
            // 돌(1:0) 윗면, 커서 가운데, 남쪽 바라봄
            let Some(p) = crate::place::placement(id, m, 1 << 4, 1, (0.5, 1.0, 0.5), 0.0) else {
                bad.push(format!("{n}: 놓기 없음 ({id},{m})"));
                continue;
            };
            let mut s16 = state16(p.state);
            // 놓은 뒤 고침 (use_block → flat::place::after_old 와 같은 셈)
            match super::place::item_block_name_pub(id) {
                // 확장 아이템: 놓은 뒤 flat::place::after 가 그 이름의 상태로 (set16)
                Some(nm) => s16 = super::place::default_state(nm).unwrap_or(s16),
                None => {
                    if let Some(r) = super::place::renamed(s16, n) {
                        s16 = r;
                    }
                }
            }
            let got = props_of(s16).map(|x| x.0).unwrap_or("?");
            let got = got.trim_start_matches("minecraft:");
            if got != n {
                bad.push(format!("{n}: 놓임 {got} (raw {}:{}) extra={:?}", p.state >> 4, p.state & 15, p.extra));
            }
        }
        eprintln!("[fin1165] 블록 아이템 어긋남 {}개\n{}", bad.len(), bad.join("\n"));
        assert!(bad.is_empty(), "{}개", bad.len());
    });
}

/// ---- fin1165 ---- 전수 대조: /give minecraft:pumpkin·stone_stairs 가 1.8 이름표의 조각한 호박(86)·조약돌 계단(67)이 되던 것.
/// 확장 아이템은 옛 명령에 번호로 넘기고, 옛 getItemByText 는 정품 1.8 Item.getByNameOrId 처럼 숫자도 받는다
#[test]
fn give_이름_겹침은_번호로() {
    v16(|| {
        for n in ["pumpkin", "stone_stairs"] {
            let i = crate::v1165::tables::items_named16(n).expect(n);
            let (id, _) = crate::v1165::tables::item12(i).expect(n);
            assert!(id >= 3800, "{n}: 확장 아이템이어야 ({id})");
            assert_eq!(crate::cmd13::cmds::iname(id as i32), id.to_string(), "{n}");
        }
        assert_eq!(crate::cmd13::cmds::iname(86), "minecraft:pumpkin", "조각한 호박(1.8 이름) 은 이름 그대로");
    });
}

