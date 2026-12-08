//! 바이옴 표 (ady 와 하위 클래스). 높이(minHeight/maxHeight)·온도·표면 블록·장식 횟수.

use crate::blocks::*;
use std::sync::OnceLock;

pub const OCEAN: i32 = 0;
pub const PLAINS: i32 = 1;
pub const DESERT: i32 = 2;
pub const EXTREME_HILLS: i32 = 3;
pub const FOREST: i32 = 4;
pub const TAIGA: i32 = 5;
pub const SWAMPLAND: i32 = 6;
pub const RIVER: i32 = 7;
pub const HELL: i32 = 8;
pub const SKY: i32 = 9;
pub const FROZEN_OCEAN: i32 = 10;
pub const FROZEN_RIVER: i32 = 11;
pub const ICE_PLAINS: i32 = 12;
pub const ICE_MOUNTAINS: i32 = 13;
pub const MUSHROOM_ISLAND: i32 = 14;
pub const MUSHROOM_ISLAND_SHORE: i32 = 15;
pub const BEACH: i32 = 16;
pub const DESERT_HILLS: i32 = 17;
pub const FOREST_HILLS: i32 = 18;
pub const TAIGA_HILLS: i32 = 19;
pub const EXTREME_HILLS_EDGE: i32 = 20;
pub const JUNGLE: i32 = 21;
pub const JUNGLE_HILLS: i32 = 22;
pub const JUNGLE_EDGE: i32 = 23;
pub const DEEP_OCEAN: i32 = 24;
pub const STONE_BEACH: i32 = 25;
pub const COLD_BEACH: i32 = 26;
pub const BIRCH_FOREST: i32 = 27;
pub const BIRCH_FOREST_HILLS: i32 = 28;
pub const ROOFED_FOREST: i32 = 29;
pub const COLD_TAIGA: i32 = 30;
pub const COLD_TAIGA_HILLS: i32 = 31;
pub const MEGA_TAIGA: i32 = 32;
pub const MEGA_TAIGA_HILLS: i32 = 33;
pub const EXTREME_HILLS_PLUS: i32 = 34;
pub const SAVANNA: i32 = 35;
pub const SAVANNA_PLATEAU: i32 = 36;
pub const MESA: i32 = 37;
pub const MESA_PLATEAU_F: i32 = 38;
pub const MESA_PLATEAU: i32 = 39;

/// getBiomeClass() — isEqualTo 비교용 (변이 바이옴은 원래 클래스)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Ocean,
    Plains,
    Desert,
    Hills,
    Forest,
    Taiga,
    Swamp,
    River,
    Hell,
    End,
    Snow,
    Mushroom,
    Beach,
    Jungle,
    StoneBeach,
    Savanna,
    Mesa,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TempCat {
    Ocean,
    Cold,
    Medium,
    Warm,
}

/// 장식 행동 갈래
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain,
    Ocean,
    Plains { sunflower: bool },
    Desert,
    Hills { variant: u8 }, // 0 보통, 1 언덕+/가장자리, 2 변이(M)
    Forest { ty: u8 },     // 0 보통 1 꽃 2 자작 3 어두운
    Taiga { ty: u8 },      // 0 보통 1 거대 2 거대 가문비
    Swamp,
    River,
    Snow { spikes: bool },
    Mushroom,
    Beach,
    Jungle { edge: bool },
    StoneBeach,
    Savanna { mutated: bool },
    Mesa { bryce: bool, forest: bool },
    Hell,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Deco {
    pub waterlily: i32,
    pub trees: i32,
    pub flowers: i32,
    pub grass: i32,
    pub deadbush: i32,
    pub mushrooms: i32,
    pub reeds: i32,
    pub cactus: i32,
    pub gravel: i32,
    pub sand: i32,
    pub clay: i32,
    pub big_mushrooms: i32,
    pub liquids: bool,
}

impl Default for Deco {
    fn default() -> Self {
        Deco { waterlily: 0, trees: 0, flowers: 2, grass: 1, deadbush: 0, mushrooms: 0, reeds: 0, cactus: 0, gravel: 1, sand: 3, clay: 1, big_mushrooms: 0, liquids: true }
    }
}

#[derive(Clone, Debug)]
pub struct Biome {
    pub id: i32,
    pub name: &'static str,
    pub class: Class,
    pub kind: Kind,
    pub min_h: f32,
    pub max_h: f32,
    pub temp: f32,
    pub rain: f32,
    pub top: u16,
    pub filler: u16,
    pub snowy: bool,
    pub rain_enabled: bool,
    pub deco: Deco,
    /// aem 변이 바이옴이면 원 바이옴 id (장식기·나무 고르기를 원본에 맡김)
    pub base: Option<i32>,
    /// 원 바이옴의 a(Random) 을 쓰는 aem 인지 + 장식 방식
    pub aem: AemMode,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AemMode {
    /// 변이 아님
    No,
    /// aem 기본: 원본 장식기(as)를 이 바이옴으로 돌림
    BaseDecorator,
    /// aeg 익명 변이(어두운 숲 M): 원 바이옴 decorate 그대로
    BaseDecorate,
    /// aeg 익명 변이(자작 M): 나무 = nextBoolean ? 큰 자작 : 자작
    BirchM,
}

impl Biome {
    pub fn is_equal_to(&self, o: &Biome) -> bool {
        self.id == o.id || self.class == o.class
    }
    pub fn temp_category(&self) -> TempCat {
        let src = match (self.aem, self.base) {
            (AemMode::No, _) | (_, None) => self,
            (_, Some(b)) => get(b).unwrap(),
        };
        if src.class == Class::Ocean {
            return TempCat::Ocean;
        }
        if (src.temp as f64) < 0.2 {
            TempCat::Cold
        } else if (src.temp as f64) < 1.0 {
            TempCat::Medium
        } else {
            TempCat::Warm
        }
    }
    /// getFloatTemperature(pos)
    pub fn float_temp(&self, x: i32, y: i32, z: i32) -> f32 {
        if y > 64 {
            let n = (temp_noise().value(x as f64 * 1.0 / 8.0, z as f64 * 1.0 / 8.0) * 4.0) as f32;
            self.temp - (n + y as f32 - 64.0) * 0.05 / 30.0
        } else {
            self.temp
        }
    }
}

fn temp_noise() -> &'static crate::noise::PerlinOctaves {
    static N: OnceLock<crate::noise::PerlinOctaves> = OnceLock::new();
    N.get_or_init(|| crate::noise::PerlinOctaves::new(&mut crate::rand::JavaRandom::new(1234), 1))
}
/// GRASS_COLOR_NOISE (ard(Random(2345),1)) — 늪·평원·꽃숲에서 씀
pub fn grass_noise() -> &'static crate::noise::PerlinOctaves {
    static N: OnceLock<crate::noise::PerlinOctaves> = OnceLock::new();
    N.get_or_init(|| crate::noise::PerlinOctaves::new(&mut crate::rand::JavaRandom::new(2345), 1))
}

const H_DEFAULT: (f32, f32) = (0.1, 0.2);
const H_SHALLOW_WATERS: (f32, f32) = (-0.5, 0.0);
const H_OCEANS: (f32, f32) = (-1.0, 0.1);
const H_DEEP_OCEANS: (f32, f32) = (-1.8, 0.1);
const H_LOW_PLAINS: (f32, f32) = (0.125, 0.05);
const H_MID_PLAINS: (f32, f32) = (0.2, 0.2);
const H_LOW_HILLS: (f32, f32) = (0.45, 0.3);
const H_HIGH_PLATEAUS: (f32, f32) = (1.5, 0.025);
const H_MID_HILLS: (f32, f32) = (1.0, 0.5);
const H_SHORES: (f32, f32) = (0.0, 0.025);
const H_ROCKY_WATERS: (f32, f32) = (0.1, 0.8);
const H_LOW_ISLANDS: (f32, f32) = (0.2, 0.3);
const H_PARTIALLY_SUBMERGED: (f32, f32) = (-0.2, 0.1);

fn mk(id: i32, name: &'static str, class: Class, kind: Kind) -> Biome {
    let mut b = Biome {
        id,
        name,
        class,
        kind,
        min_h: H_DEFAULT.0,
        max_h: H_DEFAULT.1,
        temp: 0.5,
        rain: 0.5,
        top: st(GRASS, 0),
        filler: st(DIRT, 0),
        snowy: false,
        rain_enabled: true,
        deco: Deco::default(),
        base: None,
        aem: AemMode::No,
    };
    // 하위 클래스 생성자
    match kind {
        Kind::Plains { .. } => {
            b.temp = 0.8;
            b.rain = 0.4;
            (b.min_h, b.max_h) = H_LOW_PLAINS;
            b.deco.trees = -999;
            b.deco.flowers = 4;
            b.deco.grass = 10;
        }
        Kind::Desert => {
            b.top = st(SAND, 0);
            b.filler = st(SAND, 0);
            b.deco.trees = -999;
            b.deco.deadbush = 2;
            b.deco.reeds = 50;
            b.deco.cactus = 10;
        }
        Kind::Hills { variant } => {
            if variant == 1 {
                b.deco.trees = 3;
            }
        }
        Kind::Forest { ty } => {
            b.deco.trees = 10;
            b.deco.grass = 2;
            if ty == 1 {
                b.deco.trees = 6;
                b.deco.flowers = 100;
                b.deco.grass = 1;
            }
            b.temp = 0.7;
            b.rain = 0.8;
            if ty == 2 {
                b.temp = 0.6;
                b.rain = 0.6;
            }
            if ty == 3 {
                b.deco.trees = -999;
            }
        }
        Kind::Taiga { ty } => {
            b.deco.trees = 10;
            if ty != 1 && ty != 2 {
                b.deco.grass = 1;
                b.deco.mushrooms = 1;
            } else {
                b.deco.grass = 7;
                b.deco.deadbush = 1;
                b.deco.mushrooms = 3;
            }
        }
        Kind::Swamp => {
            let d = &mut b.deco;
            d.trees = 2;
            d.flowers = 1;
            d.deadbush = 1;
            d.mushrooms = 8;
            d.reeds = 10;
            d.clay = 1;
            d.waterlily = 4;
            d.sand = 0;
            d.gravel = 0;
            d.grass = 5;
        }
        Kind::Snow { spikes } => {
            if spikes {
                b.top = st(SNOW, 0);
            }
        }
        Kind::Mushroom => {
            b.deco.trees = -100;
            b.deco.flowers = -100;
            b.deco.grass = -100;
            b.deco.mushrooms = 1;
            b.deco.big_mushrooms = 1;
            b.top = st(MYCELIUM, 0);
        }
        Kind::Beach => {
            b.top = st(SAND, 0);
            b.filler = st(SAND, 0);
            b.deco.trees = -999;
            b.deco.deadbush = 0;
            b.deco.reeds = 0;
            b.deco.cactus = 0;
        }
        Kind::StoneBeach => {
            b.top = st(STONE, 0);
            b.filler = st(STONE, 0);
            b.deco.trees = -999;
            b.deco.deadbush = 0;
            b.deco.reeds = 0;
            b.deco.cactus = 0;
        }
        Kind::Jungle { edge } => {
            b.deco.trees = if edge { 2 } else { 50 };
            b.deco.grass = 25;
            b.deco.flowers = 4;
        }
        Kind::Savanna { mutated } => {
            if mutated {
                b.deco.trees = 2;
                b.deco.flowers = 2;
                b.deco.grass = 5;
            } else {
                b.deco.trees = 1;
                b.deco.flowers = 4;
                b.deco.grass = 20;
            }
        }
        Kind::Mesa { forest, .. } => {
            b.rain_enabled = false;
            b.temp = 2.0;
            b.rain = 0.0;
            b.top = st(SAND, 1);
            b.filler = st(STAINED_HARDENED_CLAY, 0);
            b.deco.trees = -999;
            b.deco.deadbush = 20;
            b.deco.reeds = 3;
            b.deco.cactus = 5;
            b.deco.flowers = 0;
            if forest {
                b.deco.trees = 5;
            }
        }
        _ => {}
    }
    b
}

fn h(mut b: Biome, hh: (f32, f32)) -> Biome {
    b.min_h = hh.0;
    b.max_h = hh.1;
    b
}
fn t(mut b: Biome, temp: f32, rain: f32) -> Biome {
    b.temp = temp;
    b.rain = rain;
    b
}
fn snowy(mut b: Biome) -> Biome {
    b.snowy = true;
    b
}
fn norain(mut b: Biome) -> Biome {
    b.rain_enabled = false;
    b
}

/// aem 기본 변이: 높이 +0.1/+0.2, 나머지는 원본 복사
fn aem(base: &Biome, id: i32, name: &'static str, mode: AemMode) -> Biome {
    let mut b = base.clone();
    b.id = id;
    b.name = name;
    b.min_h = base.min_h + 0.1;
    b.max_h = base.max_h + 0.2;
    b.base = Some(base.id);
    b.aem = mode;
    b.deco = Deco::default();
    b
}

fn table() -> &'static Vec<Option<Biome>> {
    static T: OnceLock<Vec<Option<Biome>>> = OnceLock::new();
    T.get_or_init(build_table)
}

fn build_table() -> Vec<Option<Biome>> {
    use Class as C;
    use Kind as K;
    let mut v: Vec<Option<Biome>> = vec![None; 256];
    let mut put = |b: Biome| {
        let i = b.id as usize;
        v[i] = Some(b);
    };
    put(h(mk(0, "Ocean", C::Ocean, K::Ocean), H_OCEANS));
    put(mk(1, "Plains", C::Plains, K::Plains { sunflower: false }));
    put(h(t(norain(mk(2, "Desert", C::Desert, K::Desert)), 2.0, 0.0), H_LOW_PLAINS));
    put(t(h(mk(3, "Extreme Hills", C::Hills, K::Hills { variant: 0 }), H_MID_HILLS), 0.2, 0.3));
    put(mk(4, "Forest", C::Forest, K::Forest { ty: 0 }));
    put(h(t(mk(5, "Taiga", C::Taiga, K::Taiga { ty: 0 }), 0.25, 0.8), H_MID_PLAINS));
    put(t(h(mk(6, "Swampland", C::Swamp, K::Swamp), H_PARTIALLY_SUBMERGED), 0.8, 0.9));
    put(h(mk(7, "River", C::River, K::River), H_SHALLOW_WATERS));
    put(t(norain(mk(8, "Hell", C::Hell, K::Hell)), 2.0, 0.0));
    put(norain(mk(9, "The End", C::End, K::End)));
    put(t(h(snowy(mk(10, "FrozenOcean", C::Ocean, K::Ocean)), H_OCEANS), 0.0, 0.5));
    put(t(h(snowy(mk(11, "FrozenRiver", C::River, K::River)), H_SHALLOW_WATERS), 0.0, 0.5));
    put(h(t(snowy(mk(12, "Ice Plains", C::Snow, K::Snow { spikes: false })), 0.0, 0.5), H_LOW_PLAINS));
    put(t(h(snowy(mk(13, "Ice Mountains", C::Snow, K::Snow { spikes: false })), H_LOW_HILLS), 0.0, 0.5));
    put(h(t(mk(14, "MushroomIsland", C::Mushroom, K::Mushroom), 0.9, 1.0), H_LOW_ISLANDS));
    put(h(t(mk(15, "MushroomIslandShore", C::Mushroom, K::Mushroom), 0.9, 1.0), H_SHORES));
    put(h(t(mk(16, "Beach", C::Beach, K::Beach), 0.8, 0.4), H_SHORES));
    put(h(t(norain(mk(17, "DesertHills", C::Desert, K::Desert)), 2.0, 0.0), H_LOW_HILLS));
    put(h(mk(18, "ForestHills", C::Forest, K::Forest { ty: 0 }), H_LOW_HILLS));
    put(h(t(mk(19, "TaigaHills", C::Taiga, K::Taiga { ty: 0 }), 0.25, 0.8), H_LOW_HILLS));
    put(t(h(mk(20, "Extreme Hills Edge", C::Hills, K::Hills { variant: 1 }), (H_MID_HILLS.0 * 0.8, H_MID_HILLS.1 * 0.6)), 0.2, 0.3));
    put(t(mk(21, "Jungle", C::Jungle, K::Jungle { edge: false }), 0.95, 0.9));
    put(h(t(mk(22, "JungleHills", C::Jungle, K::Jungle { edge: false }), 0.95, 0.9), H_LOW_HILLS));
    put(t(mk(23, "JungleEdge", C::Jungle, K::Jungle { edge: true }), 0.95, 0.8));
    put(h(mk(24, "Deep Ocean", C::Ocean, K::Ocean), H_DEEP_OCEANS));
    put(h(t(mk(25, "Stone Beach", C::StoneBeach, K::StoneBeach), 0.2, 0.3), H_ROCKY_WATERS));
    put(snowy(h(t(mk(26, "Cold Beach", C::Beach, K::Beach), 0.05, 0.3), H_SHORES)));
    put(mk(27, "Birch Forest", C::Forest, K::Forest { ty: 2 }));
    put(h(mk(28, "Birch Forest Hills", C::Forest, K::Forest { ty: 2 }), H_LOW_HILLS));
    put(mk(29, "Roofed Forest", C::Forest, K::Forest { ty: 3 }));
    put(h(t(snowy(mk(30, "Cold Taiga", C::Taiga, K::Taiga { ty: 0 })), -0.5, 0.4), H_MID_PLAINS));
    put(h(t(snowy(mk(31, "Cold Taiga Hills", C::Taiga, K::Taiga { ty: 0 })), -0.5, 0.4), H_LOW_HILLS));
    put(h(t(mk(32, "Mega Taiga", C::Taiga, K::Taiga { ty: 1 }), 0.3, 0.8), H_MID_PLAINS));
    put(h(t(mk(33, "Mega Taiga Hills", C::Taiga, K::Taiga { ty: 1 }), 0.3, 0.8), H_LOW_HILLS));
    put(t(h(mk(34, "Extreme Hills+", C::Hills, K::Hills { variant: 1 }), H_MID_HILLS), 0.2, 0.3));
    put(h(norain(t(mk(35, "Savanna", C::Savanna, K::Savanna { mutated: false }), 1.2, 0.0)), H_LOW_PLAINS));
    put(h(norain(t(mk(36, "Savanna Plateau", C::Savanna, K::Savanna { mutated: false }), 1.0, 0.0)), H_HIGH_PLATEAUS));
    put(mk(37, "Mesa", C::Mesa, K::Mesa { bryce: false, forest: false }));
    put(h(mk(38, "Mesa Plateau F", C::Mesa, K::Mesa { bryce: false, forest: true }), H_HIGH_PLATEAUS));
    put(h(mk(39, "Mesa Plateau", C::Mesa, K::Mesa { bryce: false, forest: false }), H_HIGH_PLATEAUS));

    // 변이 (k() 순서: plains desert forest taiga swamp iceplains jungle jungleEdge coldTaiga savanna savannaPlateau mesa mesaF mesaP birch birchHills roofed megaTaiga extremeHills extremeHills+ , 그리고 megaTaiga.d(W+128))
    let g = |i: i32| v[i as usize].clone().unwrap();
    let mut m: Vec<Biome> = Vec::new();
    // 129 Sunflower Plains: 새 aeo
    {
        let mut b = mk(129, "Sunflower Plains", C::Plains, K::Plains { sunflower: true });
        b.base = None;
        m.push(b);
    }
    m.push(aem(&g(2), 130, "Desert M", AemMode::BaseDecorator));
    {
        // 132 Flower Forest: 새 aeg(type1), 높이 (an, ao+0.2)
        let f = g(4);
        let mut b = mk(132, "Flower Forest", C::Forest, K::Forest { ty: 1 });
        b.min_h = f.min_h;
        b.max_h = f.max_h + 0.2;
        m.push(b);
    }
    m.push(aem(&g(5), 133, "Taiga M", AemMode::BaseDecorator));
    m.push(aem(&g(6), 134, "Swampland M", AemMode::BaseDecorator));
    {
        let base = g(12);
        let mut b = snowy(mk(140, "Ice Plains Spikes", C::Snow, K::Snow { spikes: true }));
        b.temp = 0.0;
        b.rain = 0.5;
        b.min_h = base.min_h + 0.3;
        b.max_h = base.max_h + 0.4;
        m.push(b);
    }
    m.push(aem(&g(21), 149, "Jungle M", AemMode::BaseDecorator));
    m.push(aem(&g(23), 151, "JungleEdge M", AemMode::BaseDecorator));
    m.push(aem(&g(30), 158, "Cold Taiga M", AemMode::BaseDecorator));
    for (bid, nid, name) in [(35, 163, "Savanna M"), (36, 164, "Savanna Plateau M")] {
        let base = g(bid);
        let mut b = mk(nid, name, C::Savanna, K::Savanna { mutated: true });
        b.temp = (base.temp + 1.0) * 0.5;
        b.rain = base.rain;
        b.rain_enabled = base.rain_enabled;
        b.min_h = base.min_h * 0.5 + 0.3;
        b.max_h = base.max_h * 0.5 + 1.2;
        b.base = Some(bid);
        b.aem = AemMode::BaseDecorator; // a(Random) 는 원본, 장식은 자기 장식기(this.as) — decorate 에서 처리
        m.push(b);
    }
    for (bid, nid, name) in [(37, 165, "Mesa (Bryce)"), (38, 166, "Mesa Plateau F M"), (39, 167, "Mesa Plateau M")] {
        let base = g(bid);
        let forest = matches!(base.kind, K::Mesa { forest: true, .. });
        let bryce = bid == MESA;
        let mut b = mk(nid, name, C::Mesa, K::Mesa { bryce, forest });
        if !bryce {
            (b.min_h, b.max_h) = H_LOW_HILLS;
        }
        m.push(b);
    }
    m.push(aem(&g(27), 155, "Birch Forest M", AemMode::BirchM));
    m.push(aem(&g(28), 156, "Birch Forest Hills M", AemMode::BirchM));
    m.push(aem(&g(29), 157, "Roofed Forest M", AemMode::BaseDecorate));
    for (bid, nid, name) in [(32, 160, "Mega Spruce Taiga"), (33, 161, "Redwood Taiga Hills M")] {
        let base = g(bid);
        let _ = base;
        // 둘 다 megaTaiga(V).d(...) — V 의 높이(0.2,0.2) 그대로, 온도 0.25/0.8
        let mut b = mk(nid, name, C::Taiga, K::Taiga { ty: 2 });
        b.temp = 0.25;
        b.rain = 0.8;
        (b.min_h, b.max_h) = H_MID_PLAINS;
        m.push(b);
    }
    for (bid, nid, name) in [(3, 131, "Extreme Hills M"), (34, 162, "Extreme Hills+ M")] {
        let base = g(bid);
        let mut b = mk(nid, name, C::Hills, K::Hills { variant: 2 });
        b.min_h = base.min_h;
        b.max_h = base.max_h;
        b.temp = base.temp;
        b.rain = base.rain;
        m.push(b);
    }
    for b in m {
        let i = b.id as usize;
        v[i] = Some(b);
    }
    v
}

#[inline]
pub fn get(id: i32) -> Option<&'static Biome> {
    if (0..256).contains(&id) { table()[id as usize].as_ref() } else { None }
}

/// getBiomeFromBiomeList(id, ocean)
#[inline]
pub fn get_or_ocean(id: i32) -> &'static Biome {
    get(id).unwrap_or_else(|| get(OCEAN).unwrap())
}
