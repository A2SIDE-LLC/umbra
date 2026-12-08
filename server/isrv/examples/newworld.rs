//! 러스트 서버로 새 세계를 만들고(스폰 찾기 + 정품 순서 625 청크) 저장 후 끈다 — 정품 대조용 (tools/worldgen/compare.py --ours).
//! 사용: newworld <폴더> <seed> [default|largeBiomes|amplified|flat] [structures 0/1]
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let seed: i64 = a[2].parse().unwrap();
    let kind = a.get(3).cloned().unwrap_or_else(|| "default".into());
    let structures = a.get(4).is_some_and(|s| s == "1" || s == "true");
    let _ = std::fs::remove_dir_all(&dir);
    let mut o = mc189_isrv::Options::new(&dir);
    o.create = Some(mc189_isrv::NewWorld { name: "cmp".into(), seed, game_mode: 1, hardcore: false, cheats: true, generator: kind, generator_options: String::new(), map_features: structures, difficulty: 0 });
    let t0 = Instant::now();
    let h = mc189_isrv::start(o).unwrap();
    let started = t0.elapsed();
    h.stop();
    eprintln!("[newworld] 시작(포트 열림)까지 {:.2} s, 저장·종료까지 {:.2} s", started.as_secs_f64(), t0.elapsed().as_secs_f64());
}
