//! 비교 도구용: 청크 목록을 받아 우리 생성 결과를 날 바이트로 쓴다.
//! 사용: dump <seed> <type> <list.txt> <out.bin>
//!   type: default | largeBiomes | amplified | default_1_1 | flat:<설정> | customized:<json>
//!   list.txt: 줄마다 "cx cz p" (p=1 이면 정품에서 장식된 청크 → 우리도 populate)
//! 출력: 목록 순서대로 청크마다 u16LE*65536 (y<<8|z<<4|x) + u8*256 바이옴.
//! 장식은 목록의 p=1 청크를 x,z 순으로 populate (목록 밖 청크는 미리 생성만).
//! 환경: VANILLA=1 정품 시작 순서, STRUCTURES=1 구조물 켬, SPAWN2=x,z 스폰을 옮겨 다시 켠 둘째 적재,
//!       LEGACY17=1 1.7.10 생성기(정품 1.7.10 세계 대조용).
use isrv_worldgen::{Generator, MemWorld, WorldAccess, WorldType};
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: i64 = a[1].parse().unwrap();
    if a[2] == "nether" || a[2] == "end" {
        return dim(&a, seed);
    }
    let kind = match a[2].as_str() {
        "default" => WorldType::Default,
        "largeBiomes" => WorldType::LargeBiomes,
        "amplified" => WorldType::Amplified,
        "default_1_1" => WorldType::Default11,
        s if s.starts_with("flat:") => WorldType::Flat(s[5..].to_string()),
        s if s.starts_with("customized:") => WorldType::Customized(s[11..].to_string()),
        s => panic!("모르는 종류 {s}"),
    };
    let list: Vec<(i32, i32, bool)> = std::fs::read_to_string(&a[3])
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: Vec<i32> = l.split_whitespace().map(|x| x.parse().unwrap()).collect();
            (v[0], v[1], v[2] != 0)
        })
        .collect();
    if std::env::var("VANILLA").is_ok() && std::env::var("NOPOP").is_err() {
        // 정품 서버 시작 순서 그대로: 스폰 찾기 → 스폰 둘레 25x25 적재 (장식은 populateChunk 규칙)
        let mut g0 = Generator::new_ver(seed, kind.clone(), legacy17());
        // STRUCTURES=1: generate-structures=true 대조 (기본 끔)
        g0.map_features = std::env::var("STRUCTURES").is_ok_and(|v| v == "1");
        let mut v = isrv_worldgen::vanilla::VanillaWorld::new(g0);
        let t0 = std::time::Instant::now();
        let sp = v.find_spawn();
        v.load_spawn_area(sp.0, sp.2);
        // SPAWN2=x,z: 정품 서버를 setworldspawn 으로 스폰을 옮겨 한 번 더 켠 것 (먼 구조물 대조용)
        if let Ok(s2) = std::env::var("SPAWN2") {
            let p: Vec<i32> = s2.split(',').map(|x| x.parse().unwrap()).collect();
            v.restart();
            v.load_spawn_area(p[0], p[1]);
        }
        let dt = t0.elapsed().as_secs_f64();
        let want: std::collections::HashSet<(i32, i32)> = list.iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect();
        let extra = v.populated.difference(&want).count();
        if std::env::var("SHOWPOP").is_ok() {
            eprintln!("우리만 장식: {:?}", v.populated.difference(&want).collect::<Vec<_>>());
        }
        let miss = want.difference(&v.populated).count();
        eprintln!(
            "정품 순서: 스폰 {:?}, 청크 {} (장식 {}), {:.2} s — 정품 장식 집합과 차이: 우리만 {} / 정품만 {}",
            sp, v.world.chunks.len(), v.populated.len(), dt, extra, miss
        );
        let mut tg = Generator::new_ver(seed, kind, legacy17());
        for &(x, z, _) in &list {
            if !v.world.chunks.contains_key(&(x, z)) {
                let c = tg.gen_chunk(x, z);
                v.world.insert(x, z, c);
            }
        }
        write_out(&a[4], &list, &mut v.world);
        return;
    }
    let mut g = Generator::new_ver(seed, kind, legacy17());
    g.map_features = std::env::var("STRUCTURES").is_ok_and(|v| v == "1");
    let mut w = MemWorld::new();
    let t0 = std::time::Instant::now();
    let (mut minx, mut maxx, mut minz, mut maxz) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for &(x, z, _) in &list {
        minx = minx.min(x);
        maxx = maxx.max(x);
        minz = minz.min(z);
        maxz = maxz.max(z);
    }
    let mut n = 0;
    for x in minx - 1..=maxx + 2 {
        for z in minz - 1..=maxz + 2 {
            let c = g.gen_chunk(x, z);
            w.insert(x, z, c);
            n += 1;
        }
    }
    let t1 = std::time::Instant::now();
    let mut pops: Vec<(i32, i32)> = list.iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect();
    pops.sort();
    if std::env::var("REVPOP").is_ok() { pops.sort_by_key(|p| (p.1, p.0)); }
    if std::env::var("NOPOP").is_err() {
        for &(x, z) in &pops {
            g.populate(x, z, &mut w);
        }
    }
    let t2 = std::time::Instant::now();
    eprintln!(
        "지형 {} 청크 {:.2} ms/청크, 장식 {} 청크 {:.2} ms/청크",
        n,
        (t1 - t0).as_secs_f64() * 1000.0 / n as f64,
        pops.len(),
        if pops.is_empty() { 0.0 } else { (t2 - t1).as_secs_f64() * 1000.0 / pops.len() as f64 }
    );
    write_out(&a[4], &list, &mut w);
}

fn write_out(path: &str, list: &[(i32, i32, bool)], w: &mut MemWorld) {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for &(x, z, _) in list {
        let mut buf = Vec::with_capacity(65536 * 2 + 256);
        for y in 0..256 {
            for zz in 0..16 {
                for xx in 0..16 {
                    buf.extend_from_slice(&w.get_block(x * 16 + xx, y, z * 16 + zz).to_le_bytes());
                }
            }
        }
        let c = &w.chunks[&(x, z)];
        buf.extend_from_slice(&c.biomes);
        out.write_all(&buf).unwrap();
    }
}

/// nether | end: 정품 서버에 플레이어 파일을 그 차원 (PLAYER=x,z 블록, 기본 0,0) 에 두고 접속한 순서
/// (spawnEntityInWorld 로 제 청크 → PlayerManager.addPlayer 의 x 바깥·z 안쪽 ±VIEW) 로 적재. NOPOP=1 이면 지형만.
fn dim(a: &[String], seed: i64) {
    let list: Vec<(i32, i32, bool)> = std::fs::read_to_string(&a[3])
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: Vec<i32> = l.split_whitespace().map(|x| x.parse().unwrap()).collect();
            (v[0], v[1], v[2] != 0)
        })
        .collect();
    let structures = std::env::var("STRUCTURES").is_ok_and(|v| v == "1");
    let mk = || if a[2] == "nether" { Generator::nether(seed, structures) } else { Generator::end(seed) };
    let mut w = MemWorld::new();
    if std::env::var("NOPOP").is_ok() {
        let mut g = mk();
        for &(x, z, _) in &list {
            let c = g.gen_chunk(x, z);
            w.insert(x, z, c);
        }
        write_out(&a[4], &list, &mut w);
        return;
    }
    let view: i32 = std::env::var("VIEW").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let (px, pz) = std::env::var("PLAYER").ok().map(|s| {
        let p: Vec<i32> = s.split(',').map(|x| x.parse().unwrap()).collect();
        (p[0], p[1])
    }).unwrap_or((0, 0));
    let mut v = if a[2] == "nether" { isrv_worldgen::vanilla::VanillaWorld::nether(seed, structures) } else { isrv_worldgen::vanilla::VanillaWorld::end(seed) };
    let (cx, cz) = (px >> 4, pz >> 4);
    v.load_chunk(cx, cz);
    for x in cx - view..=cx + view {
        for z in cz - view..=cz + view {
            v.load_chunk(x, z);
        }
    }
    let want: std::collections::HashSet<(i32, i32)> = list.iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect();
    if let Ok(f) = std::env::var("OURPOP") {
        let txt: String = v.populated.iter().map(|(x, z)| format!("{x} {z}\n")).collect();
        std::fs::write(f, txt).unwrap();
    }
    eprintln!("청크 {} (장식 {}) — 정품 장식 집합과 차이: 우리만 {} / 정품만 {}", v.world.chunks.len(), v.populated.len(), v.populated.difference(&want).count(), want.difference(&v.populated).count());
    let mut tg = mk();
    for &(x, z, _) in &list {
        if !v.world.chunks.contains_key(&(x, z)) {
            let c = tg.gen_chunk(x, z);
            v.world.insert(x, z, c);
        }
    }
    write_out(&a[4], &list, &mut v.world);
}

/// LEGACY17=1: 1.7.10 생성기(Generator::new_ver(.., true)) — 정품 1.7.10 세계 대조용
fn legacy17() -> bool { std::env::var("LEGACY17").is_ok_and(|v| v == "1") }
