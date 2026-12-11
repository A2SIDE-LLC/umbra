//! 레인 wg1165 비교 도구: 1.16.5 생성기(v116) 결과를 날 바이트로 쓴다 (tools/wg1165/cmp.py 가 정품 region 과 대조).
//! 사용:
//!   wg116dump states                                  → 줄마다 "번호 이름[속성=값,…]" (속성 이름 차례)
//!   wg116dump <seed> <default|large|amplified|nether> <list.txt> <out.bin> [nofeatures]
//!     list.txt: 줄마다 "cx cz m" (m=c carvers 까지 · m=f 장식까지)
//!     출력: 목록 차례로 청크마다 u16LE*65536 (y<<8|z<<4|x) + u8*256 바이옴(z*16+x)
//!   wg116dump <seed> <dim> locate <이름> <x> <z>       → "x z" 또는 "none"
//!   wg116dump <seed> <dim> find <종류> <cx0> <cz0> <cx1> <cz1> → 줄마다 "cx cz 설정이름 블록x 블록z" (구조물 시작 청크)
use isrv_worldgen::v116::{self, Dim};
use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "states" {
        let mut o = std::io::BufWriter::new(std::io::stdout());
        for s in 0..v116::states::COUNT as u16 {
            writeln!(o, "{} {}", s, v116::states::describe(s)).unwrap();
        }
        return;
    }
    let seed: i64 = a[1].parse().unwrap();
    let dim = match a[2].as_str() {
        "default" => Dim::Overworld { large: false, amplified: false },
        "large" => Dim::Overworld { large: true, amplified: false },
        "amplified" => Dim::Overworld { large: false, amplified: true },
        "nether" => Dim::Nether,
        d => panic!("모르는 차원 {d}"),
    };
    let mf = a.get(5).map(|s| s != "nofeatures").unwrap_or(true);
    if a[3] == "find" {
        let mut g = v116::Gen::new(seed, dim, true);
        let kind = format!("minecraft:{}", a[4]);
        let n: Vec<i32> = a[5..9].iter().map(|x| x.parse().unwrap()).collect();
        for cx in n[0]..=n[2] {
            for cz in n[1]..=n[3] {
                if let Some(s) = g.start_info(&kind, cx, cz) {
                    println!("{cx} {cz} {s} {} {}", cx * 16, cz * 16);
                }
            }
        }
        return;
    }
    if a[3] == "locate" {
        mc189_isrv::jar1165::install();
        let mut g = v116::Gen::new(seed, dim, true);
        let (x, z) = (a[5].parse().unwrap(), a[6].parse().unwrap());
        match g.locate(&a[4], x, z) {
            Some((x, z)) => println!("{x} {z}"),
            None => println!("none"),
        }
        return;
    }
    if mf {
        mc189_isrv::jar1165::install();
    }
    let list = std::fs::read_to_string(&a[3]).unwrap();
    let mut full = v116::Gen::new(seed, dim, mf);
    let mut carved = v116::Gen::new(seed, dim, mf);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[4]).unwrap());
    for l in list.lines() {
        let v: Vec<&str> = l.split_whitespace().collect();
        if v.len() < 3 {
            continue;
        }
        let (cx, cz): (i32, i32) = (v[0].parse().unwrap(), v[1].parse().unwrap());
        let o = if v[2] == "f" { full.chunk(cx, cz) } else { carved.carved_out(cx, cz) };
        let mut b = Vec::with_capacity(65536 * 2 + 256);
        for s in &o.blocks {
            b.extend_from_slice(&s.to_le_bytes());
        }
        b.extend_from_slice(&o.biomes);
        out.write_all(&b).unwrap();
    }
}
