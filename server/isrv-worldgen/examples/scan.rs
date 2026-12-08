//! 비교 시드 고르기용: 시드마다 원점 ±R 블록의 바이옴 종류를 센다.
//! 사용: scan <시작 시드> <개수> [R=320]
use isrv_worldgen::{Generator, WorldType};
use std::collections::BTreeMap;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s0: i64 = a[1].parse().unwrap();
    let n: i64 = a[2].parse().unwrap();
    let r: i32 = a.get(3).map(|v| v.parse().unwrap()).unwrap_or(320);
    for seed in s0..s0 + n {
        let mut g = Generator::new(seed, WorldType::Default);
        let mut m: BTreeMap<u8, u32> = BTreeMap::new();
        let step = 8;
        let w = 2 * r / step;
        for i in 0..w {
            for j in 0..w {
                let b = g.biomes_at(-r + i * step, -r + j * step, 1, 1)[0];
                *m.entry(b).or_default() += 1;
            }
        }
        let s: Vec<String> = m.iter().map(|(b, c)| format!("{b}:{c}")).collect();
        println!("{seed} {}", s.join(" "));
    }
}
