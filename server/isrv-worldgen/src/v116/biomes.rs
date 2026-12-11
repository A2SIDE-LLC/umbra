//! 1.16.5 바이옴 표 (data/wg1165.json — 정품 reports + 코덱 덤프) · 정품 bsv Biome 의 생성기 쪽 값 (온도·잡음).

use super::json::{self, J};
use super::noise::{PerlinSimplex, WRand};
use super::states::{self, S};
use std::sync::OnceLock;

pub struct Biome {
    pub id: i32,
    pub name: String,
    pub depth: f32,
    pub scale: f32,
    pub temperature: f32,
    pub frozen: bool,
    pub downfall: f32,
    pub precipitation: String,
    pub category: String,
    pub surface_type: String,
    pub top: S,
    pub under: S,
    pub underwater: S,
    /// (종류, 확률 float)
    pub carvers_air: Vec<(String, f32)>,
    pub carvers_liquid: Vec<(String, f32)>,
    /// 단계(0..9)마다 Data::features 색인
    pub features: Vec<Vec<usize>>,
    pub starts: Vec<String>,
}

pub struct Data {
    pub biomes: Vec<Biome>,
    /// 번호 → biomes 색인
    pub by_id: Vec<Option<usize>>,
    pub features: Vec<J>,
    pub root: J,
    /// bsv.h TEMPERATURE_NOISE · i FROZEN_TEMPERATURE_NOISE · f BIOME_INFO_NOISE
    pub temp_noise: PerlinSimplex,
    pub frozen_noise: PerlinSimplex,
    pub info_noise: PerlinSimplex,
}

static SRC: &str = include_str!("../../../../data/wg1165.json");

pub fn data() -> &'static Data {
    static D: OnceLock<Data> = OnceLock::new();
    D.get_or_init(|| {
        let root = json::parse(SRC);
        let mut biomes = Vec::new();
        for b in root.get("biomes").arr() {
            let sb = b.get("surface");
            let cf = sb.get("config");
            let carv = |k: &str| b.get("carvers").get(k).arr().iter().map(|c| (c.get("type").id().to_string(), c.get("config").get("probability").f() as f32)).collect();
            biomes.push(Biome {
                id: b.get("id").i(),
                name: b.get("name").id().to_string(),
                depth: b.get("depth").f() as f32,
                scale: b.get("scale").f() as f32,
                temperature: b.get("temperature").f() as f32,
                frozen: b.get("temperature_modifier").s() == "frozen",
                downfall: b.get("downfall").f() as f32,
                precipitation: b.get("precipitation").s().to_string(),
                category: b.get("category").s().to_string(),
                surface_type: sb.get("type").id().to_string(),
                top: states::from_json(cf.get("top_material")),
                under: states::from_json(cf.get("under_material")),
                underwater: states::from_json(cf.get("underwater_material")),
                carvers_air: carv("air"),
                carvers_liquid: carv("liquid"),
                features: b.get("features").arr().iter().map(|s| s.arr().iter().map(|i| i.i() as usize).collect()).collect(),
                starts: b.get("starts").arr().iter().map(|s| s.id().to_string()).collect(),
            });
        }
        let mut by_id = vec![None; 256];
        for (i, b) in biomes.iter().enumerate() {
            by_id[b.id as usize] = Some(i);
        }
        let features = root.get("features").arr().to_vec();
        Data {
            biomes,
            by_id,
            features,
            temp_noise: PerlinSimplex::new(&mut WRand::new(1234), &[0]),
            frozen_noise: PerlinSimplex::new(&mut WRand::new(3456), &[-2, -1, 0]),
            info_noise: PerlinSimplex::new(&mut WRand::new(2345), &[0]),
            root,
        }
    })
}

pub fn get(id: i32) -> &'static Biome {
    let d = data();
    let i = d.by_id.get(id as usize).copied().flatten().unwrap_or_else(|| d.by_id[1].unwrap());
    &d.biomes[i]
}

impl Biome {
    /// bsv.b(fx) getHeightAdjustedTemperature (정품은 위치별 캐시 — 결과 같음)
    pub fn temperature_at(&self, x: i32, y: i32, z: i32) -> f32 {
        let d = data();
        let mut t = self.temperature;
        if self.frozen {
            // bsv.f.b FROZEN.modifyTemperature
            let a = d.frozen_noise.value(x as f64 * 0.05, z as f64 * 0.05, false) * 7.0;
            let b = d.info_noise.value(x as f64 * 0.2, z as f64 * 0.2, false);
            if a + b < 0.3 {
                let c = d.info_noise.value(x as f64 * 0.09, z as f64 * 0.09, false);
                if c < 0.8 {
                    t = 0.2;
                }
            }
        }
        if y > 64 {
            let n = (d.temp_noise.value((x as f32 / 8.0) as f64, (z as f32 / 8.0) as f64, false) * 4.0) as f32;
            t - (n + y as f32 - 64.0) * 0.05 / 30.0
        } else {
            t
        }
    }
}
