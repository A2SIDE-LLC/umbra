//! 레인 wg1165 — 1.16.5 생성기(v116) 시험. 정품 대조 값은 docs/lanes/wg1165.md (빌드 서버 정품 서버 region 대조).
use isrv_worldgen::v116::{self, structure, template, Dim};

const OW: Dim = Dim::Overworld { large: false, amplified: false };

#[test]
fn states_count_matches_table() {
    // 마지막 상태가 COUNT-1 이고 그 이름을 낼 수 있어야 한다
    let last = (v116::states::COUNT - 1) as u16;
    assert!(!v116::states::describe(last).is_empty());
    assert_eq!(v116::states::describe(0), "minecraft:air");
    assert_eq!(v116::states::describe(v116::states::st("grass_block")), "minecraft:grass_block[snowy=false]");
}

#[test]
fn same_seed_same_chunk() {
    let mut a = v116::Gen::new(12345, OW, true);
    let mut b = v116::Gen::new(12345, OW, true);
    let x = a.chunk(3, -2);
    let y = b.chunk(3, -2);
    assert_eq!(x.blocks, y.blocks);
    assert_eq!(x.biomes, y.biomes);
}

#[test]
fn worker_threads_share_store() {
    // 두 작업 생성기가 이웃 청크를 나눠 만들어도 한 생성기로 만든 것과 같아야 한다
    let mut one = v116::Gen::new(777, OW, true);
    let solo: Vec<_> = [(0, 0), (1, 0), (0, 1)].iter().map(|&(x, z)| one.chunk(x, z).blocks).collect();
    let main = v116::Gen::new(777, OW, true);
    let mut w1 = main.worker();
    let mut w2 = main.worker();
    let a = w1.chunk(0, 0).blocks;
    let b = w2.chunk(1, 0).blocks;
    let c = w1.chunk(0, 1).blocks;
    assert_eq!(solo, vec![a, b, c]);
}

#[test]
fn nether_has_bedrock_roof_and_floor() {
    let mut g = v116::Gen::new(1, Dim::Nether, true);
    let o = g.chunk(0, 0);
    let bedrock = v116::states::st("bedrock");
    assert_eq!(o.blocks[0], bedrock);
    assert!(o.blocks.iter().filter(|&&s| s == bedrock).count() > 256);
    // 네더 바이옴 다섯 중 하나
    assert!(o.biomes.iter().all(|b| [8u8, 170, 171, 172, 173].contains(b)));
}

#[test]
fn placement_grid_inside_cell() {
    // cla.a(cmy,…): 격자칸 (spacing) 안, separation 만큼 끝을 비운다
    for kind in ["minecraft:village", "minecraft:shipwreck", "minecraft:monument", "minecraft:bastion_remnant"] {
        let sp = structure::spacing(kind).unwrap();
        let mut r = v116::noise::WRand::new(0);
        for gx in -3..3 {
            for gz in -3..3 {
                let (x, z) = structure::potential(kind, sp, 42, &mut r, gx * sp.spacing, gz * sp.spacing);
                assert!(x >= gx * sp.spacing && x < gx * sp.spacing + sp.spacing - sp.separation);
                assert!(z >= gz * sp.spacing && z < gz * sp.spacing + sp.spacing - sp.separation);
            }
        }
    }
}

#[test]
fn locate_is_deterministic_and_off_without_features() {
    let mut g = v116::Gen::new(12345, OW, true);
    let a = g.locate("village", 0, 0);
    assert!(a.is_some());
    assert_eq!(a, v116::Gen::new(12345, OW, true).locate("village", 0, 0));
    assert_eq!(v116::Gen::new(12345, OW, false).locate("village", 0, 0), None);
    // 오버월드에 없는 구조물
    assert_eq!(g.locate("fortress", 0, 0), None);
    assert_eq!(v116::Gen::new(12345, Dim::Nether, true).locate("village", 0, 0), None);
}

#[test]
fn template_transform_matches_bbox() {
    // 회전한 모든 칸이 상자 안에 들어가야 한다 (ctb.a(fx,bzm,fx,byg) ↔ ctb.a(fx,byg,bzm,fx))
    use template::{Mirror, Rot};
    let t = template::Template { size: (5, 3, 9), palettes: vec![], entities: vec![] };
    for r in [Rot::None, Rot::Cw90, Rot::Cw180, Rot::Ccw90] {
        for m in [Mirror::None, Mirror::LeftRight, Mirror::FrontBack] {
            let pivot = (4, 0, 15);
            let bb = template::bbox(&t, (100, 90, -40), r, pivot, m);
            for x in 0..5 {
                for z in 0..9 {
                    let q = template::transform((x, 1, z), m, r, pivot);
                    let w = (q.0 + 100, q.1 + 90, q.2 - 40);
                    assert!(template::inside(&bb, w), "{r:?} {m:?} {w:?} {bb:?}");
                }
            }
        }
    }
}

#[test]
fn nbt_parse_small() {
    // {"": {size: [1,2,3] (int list)}}
    let mut b = vec![10u8, 0, 0];
    b.extend_from_slice(&[9, 0, 4]);
    b.extend_from_slice(b"size");
    b.push(3);
    b.extend_from_slice(&3i32.to_be_bytes());
    for v in [1i32, 2, 3] {
        b.extend_from_slice(&v.to_be_bytes());
    }
    b.push(0);
    let n = template::parse_nbt(&b).unwrap();
    let l = n.get("size").unwrap().list();
    assert_eq!(l.iter().map(|x| x.int()).collect::<Vec<_>>(), vec![1, 2, 3]);
}
