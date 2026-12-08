//! 네더 요새 시작 청크 찾기: fortress <seed> [반경 청크]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: i64 = a[1].parse().unwrap();
    let r: i32 = a.get(2).map(|s| s.parse().unwrap()).unwrap_or(48);
    let mut mg = isrv_worldgen::structure::fortress::MapGen::default();
    let mut rr = isrv_worldgen::rand::JavaRandom::new(0);
    for x in -r..=r {
        for z in -r..=r {
            mg.recursive(&mut rr, seed, x, z);
        }
    }
    for i in 0..mg.starts.len() {
        let s = mg.starts.get_at(i);
        println!("요새 청크 ({}, {}) 블록 {:?} 조각 {}", s.cx, s.cz, (s.bb.x0, s.bb.y0, s.bb.z0, s.bb.x1, s.bb.y1, s.bb.z1), s.pieces.len());
    }
}
