//! 비교 시드 고르기용: 시드마다 스폰과 스폰 첫 적재 둘레(±12+8 청크)의 구조물 시작점(마을·사원·폐광·요새·해저 신전)을 찍는다.
//! 사용: structs <시작 시드> <개수>
use isrv_worldgen::overworld::Biomes;
use isrv_worldgen::structure::{temple, Structures};
use isrv_worldgen::{layer, vanilla::VanillaWorld, Generator, Settings, WorldType};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s0: i64 = a[1].parse().unwrap();
    let n: i64 = a[2].parse().unwrap();
    for seed in s0..s0 + n {
        let (mut sx, _, mut sz) = VanillaWorld::new(Generator::new(seed, WorldType::Default)).find_spawn();
        // CENTER=x,z: 스폰 대신 그 블록 둘레
        if let Ok(c) = std::env::var("CENTER") {
            let p: Vec<i32> = c.split(',').map(|x| x.parse().unwrap()).collect();
            (sx, sz) = (p[0], p[1]);
        }
        let (g, i) = layer::build(seed, &WorldType::Default, 4, 4, -1);
        let mut s = Structures::new(seed, &Settings::default(), Some(Biomes { gen_layer: g, index: i }));
        // 정품 첫 적재 ±12 청크 → 그 둘레 ±8 까지 시작점이 등록된다
        for dx in (-12..=12).step_by(4) {
            for dz in (-12..=12).step_by(4) {
                s.provide((sx >> 4) + dx, (sz >> 4) + dz);
            }
        }
        let mut out = Vec::new();
        for k in 0..s.temples.starts.len() {
            let st = s.temples.starts.get_at(k);
            for p in &st.pieces {
                let name = match p.k {
                    temple::Kind::Desert { .. } => "사막사원",
                    temple::Kind::Jungle { .. } => "정글사원",
                    temple::Kind::Hut { .. } => "마녀오두막",
                    temple::Kind::Igloo => "이글루",
                };
                out.push(format!("{name}[{},{}]", st.cx, st.cz));
            }
        }
        for k in 0..s.villages.starts.len() {
            let st = s.villages.starts.get_at(k);
            out.push(format!("마을[{},{}]{}{}{}조각", st.cx, st.cz, if st.valid { "" } else { "(무효)" }, if st.pieces[0].b.desert { "사막" } else { "" }, st.pieces.len()));
        }
        let mut ms: Vec<String> = (0..s.mineshafts.starts.len()).map(|k| { let st = s.mineshafts.starts.get_at(k); format!("[{},{}]{}조각{:?}", st.cx, st.cz, st.pieces.len(), (st.bb.x0, st.bb.y0, st.bb.z0, st.bb.x1, st.bb.y1, st.bb.z1)) }).collect();
        ms.sort();
        out.push(format!("폐광{}{}", s.mineshafts.starts.len(), ms.join("")));
        for k in 0..s.strongholds.starts.len() {
            let st = s.strongholds.starts.get_at(k);
            out.push(format!("요새시작[{},{}]{}조각{:?}", st.cx, st.cz, st.pieces.len(), st.bb));
            if std::env::var("PIECES").is_ok() {
                for p in &st.pieces {
                    let b = p.b.bb;
                    eprintln!("{:?} ({},{},{},{},{},{}) {:?}", p.k, b.x0, b.y0, b.z0, b.x1, b.y1, b.z1, p.b.facing);
                }
            }
        }
        for k in 0..s.monuments.starts.len() {
            let st = s.monuments.starts.get_at(k);
            // 스폰 청크에서 상자 가장 가까운 청크까지 (첫 적재 장식은 ±11 안)
            let (scx, scz) = (sx >> 4, sz >> 4);
            let d = ((st.bb.x0 >> 4) - scx).max(scx - (st.bb.x1 >> 4)).max(0).max(((st.bb.z0 >> 4) - scz).max(scz - (st.bb.z1 >> 4)).max(0));
            out.push(format!("해저신전[{},{}]{}조각 거리{}", st.cx, st.cz, st.pieces[0].piece_count(), d));
        }
        if let Some(c) = &s.strongholds.coords {
            out.push(format!("요새{:?}", c));
        }
        println!("{seed} 스폰 ({sx},{sz}) 청크 [{},{}] {}", sx >> 4, sz >> 4, out.join(" "));
    }
}
