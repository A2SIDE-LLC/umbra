//! ChunkProviderSettings (ant) — 기본값과 「customized」 JSON 읽기.

#[derive(Clone, Debug)]
pub struct Ore {
    pub size: i32,
    pub count: i32,
    pub min: i32,
    pub max: i32,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub coordinate_scale: f32,
    pub height_scale: f32,
    pub lower_limit_scale: f32,
    pub upper_limit_scale: f32,
    pub depth_noise_scale_x: f32,
    pub depth_noise_scale_z: f32,
    pub depth_noise_scale_exponent: f32,
    pub main_noise_scale_x: f32,
    pub main_noise_scale_y: f32,
    pub main_noise_scale_z: f32,
    pub base_size: f32,
    pub stretch_y: f32,
    pub biome_depth_weight: f32,
    pub biome_depth_offset: f32,
    pub biome_scale_weight: f32,
    pub biome_scale_offset: f32,
    pub sea_level: i32,
    pub use_caves: bool,
    pub use_dungeons: bool,
    pub dungeon_chance: i32,
    pub use_strongholds: bool,
    pub use_villages: bool,
    pub use_mineshafts: bool,
    pub use_temples: bool,
    pub use_monuments: bool,
    /// ---- fix12s-struct ---- 1.11+ useMansions (삼림 대저택)
    pub use_mansions: bool,
    /// isrv 버전 사슬: 1.7.10 세계 (설정 JSON 에는 없음 — `Generator::new_ver` 가 켠다). 1.7 aia 장식기와 순서가 다른 곳을 가른다.
    pub legacy17: bool,
    /// ---- fix12s-struct ---- 1.12.2 세계 (이글루·화석·삼림 대저택)
    pub v112: bool,
    /// ---- fix12s-struct ---- 세계 시드 (장식 때만 채움 — 화석 Chunk.getRandomWithSeed)
    pub seed: i64,
    pub use_ravines: bool,
    pub use_water_lakes: bool,
    pub water_lake_chance: i32,
    pub use_lava_lakes: bool,
    pub lava_lake_chance: i32,
    pub use_lava_oceans: bool,
    pub fixed_biome: i32,
    pub biome_size: i32,
    pub river_size: i32,
    pub dirt: Ore,
    pub gravel: Ore,
    pub granite: Ore,
    pub diorite: Ore,
    pub andesite: Ore,
    pub coal: Ore,
    pub iron: Ore,
    pub gold: Ore,
    pub redstone: Ore,
    pub diamond: Ore,
    /// 청금석: min=중심 높이, max=퍼짐
    pub lapis: Ore,
}

impl Default for Settings {
    fn default() -> Self {
        let o = |size, count, min, max| Ore { size, count, min, max };
        Settings {
            coordinate_scale: 684.412,
            height_scale: 684.412,
            lower_limit_scale: 512.0,
            upper_limit_scale: 512.0,
            depth_noise_scale_x: 200.0,
            depth_noise_scale_z: 200.0,
            depth_noise_scale_exponent: 0.5,
            main_noise_scale_x: 80.0,
            main_noise_scale_y: 160.0,
            main_noise_scale_z: 80.0,
            base_size: 8.5,
            stretch_y: 12.0,
            biome_depth_weight: 1.0,
            biome_depth_offset: 0.0,
            biome_scale_weight: 1.0,
            biome_scale_offset: 0.0,
            sea_level: 63,
            use_caves: true,
            use_dungeons: true,
            dungeon_chance: 8,
            use_strongholds: true,
            use_villages: true,
            use_mineshafts: true,
            use_temples: true,
            use_monuments: true,
            use_mansions: true,
            legacy17: false,
            v112: false,
            seed: 0,
            use_ravines: true,
            use_water_lakes: true,
            water_lake_chance: 4,
            use_lava_lakes: true,
            lava_lake_chance: 80,
            use_lava_oceans: false,
            fixed_biome: -1,
            biome_size: 4,
            river_size: 4,
            dirt: o(33, 10, 0, 256),
            gravel: o(33, 8, 0, 256),
            granite: o(33, 10, 0, 80),
            diorite: o(33, 10, 0, 80),
            andesite: o(33, 10, 0, 80),
            coal: o(17, 20, 0, 128),
            iron: o(9, 20, 0, 64),
            gold: o(9, 2, 0, 32),
            redstone: o(8, 8, 0, 16),
            diamond: o(8, 1, 0, 16),
            lapis: o(7, 1, 16, 16),
        }
    }
}

/// 아주 작은 JSON 객체 읽기 — {"키": 숫자|true|false, ...} 만.
fn parse_flat_json(s: &str) -> Option<Vec<(String, String)>> {
    let s = s.trim();
    let s = s.strip_prefix('{')?.strip_suffix('}')?;
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(c) if c.is_whitespace() || *c == ',') {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        if chars.next()? != '"' {
            return None;
        }
        let mut key = String::new();
        loop {
            let c = chars.next()?;
            if c == '"' {
                break;
            }
            key.push(c);
        }
        while matches!(chars.peek(), Some(c) if c.is_whitespace() || *c == ':') {
            chars.next();
        }
        let mut val = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            loop {
                let c = chars.next()?;
                if c == '"' {
                    break;
                }
                val.push(c);
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' || c.is_whitespace() {
                    break;
                }
                val.push(c);
                chars.next();
            }
        }
        out.push((key, val));
    }
    Some(out)
}

impl Settings {
    /// ant.a.a(String) — 빈 문자열/깨진 JSON 이면 기본값
    pub fn from_json(s: &str) -> Settings {
        let mut st = Settings::default();
        if s.is_empty() {
            return st;
        }
        let Some(kv) = parse_flat_json(s) else { return st };
        for (k, v) in kv {
            let f = |d: f32| v.parse::<f32>().unwrap_or(d);
            let i = |d: i32| v.parse::<f64>().map(|x| x as i32).unwrap_or(d);
            let b = |d: bool| match v.as_str() {
                "true" => true,
                "false" => false,
                _ => d,
            };
            match k.as_str() {
                "coordinateScale" => st.coordinate_scale = f(st.coordinate_scale),
                "heightScale" => st.height_scale = f(st.height_scale),
                "lowerLimitScale" => st.lower_limit_scale = f(st.lower_limit_scale),
                "upperLimitScale" => st.upper_limit_scale = f(st.upper_limit_scale),
                "depthNoiseScaleX" => st.depth_noise_scale_x = f(st.depth_noise_scale_x),
                "depthNoiseScaleZ" => st.depth_noise_scale_z = f(st.depth_noise_scale_z),
                "depthNoiseScaleExponent" => st.depth_noise_scale_exponent = f(st.depth_noise_scale_exponent),
                "mainNoiseScaleX" => st.main_noise_scale_x = f(st.main_noise_scale_x),
                "mainNoiseScaleY" => st.main_noise_scale_y = f(st.main_noise_scale_y),
                "mainNoiseScaleZ" => st.main_noise_scale_z = f(st.main_noise_scale_z),
                "baseSize" => st.base_size = f(st.base_size),
                "stretchY" => st.stretch_y = f(st.stretch_y),
                "biomeDepthWeight" => st.biome_depth_weight = f(st.biome_depth_weight),
                "biomeDepthOffset" => st.biome_depth_offset = f(st.biome_depth_offset),
                "biomeScaleWeight" => st.biome_scale_weight = f(st.biome_scale_weight),
                "biomeScaleOffset" => st.biome_scale_offset = f(st.biome_scale_offset),
                "seaLevel" => st.sea_level = i(st.sea_level),
                "useCaves" => st.use_caves = b(st.use_caves),
                "useDungeons" => st.use_dungeons = b(st.use_dungeons),
                "dungeonChance" => st.dungeon_chance = i(st.dungeon_chance),
                "useStrongholds" => st.use_strongholds = b(st.use_strongholds),
                "useVillages" => st.use_villages = b(st.use_villages),
                "useMineShafts" => st.use_mineshafts = b(st.use_mineshafts),
                "useTemples" => st.use_temples = b(st.use_temples),
                "useMonuments" => st.use_monuments = b(st.use_monuments),
                "useMansions" => st.use_mansions = b(st.use_mansions),
                "useRavines" => st.use_ravines = b(st.use_ravines),
                "useWaterLakes" => st.use_water_lakes = b(st.use_water_lakes),
                "waterLakeChance" => st.water_lake_chance = i(st.water_lake_chance),
                "useLavaLakes" => st.use_lava_lakes = b(st.use_lava_lakes),
                "lavaLakeChance" => st.lava_lake_chance = i(st.lava_lake_chance),
                "useLavaOceans" => st.use_lava_oceans = b(st.use_lava_oceans),
                "fixedBiome" => st.fixed_biome = i(st.fixed_biome),
                "biomeSize" => st.biome_size = i(st.biome_size),
                "riverSize" => st.river_size = i(st.river_size),
                _ => {
                    // 광석: <이름>Size/Count/MinHeight/MaxHeight (청금석: CenterHeight/Spread)
                    for (name, ore) in [
                        ("dirt", &mut st.dirt),
                        ("gravel", &mut st.gravel),
                        ("granite", &mut st.granite),
                        ("diorite", &mut st.diorite),
                        ("andesite", &mut st.andesite),
                        ("coal", &mut st.coal),
                        ("iron", &mut st.iron),
                        ("gold", &mut st.gold),
                        ("redstone", &mut st.redstone),
                        ("diamond", &mut st.diamond),
                        ("lapis", &mut st.lapis),
                    ] {
                        if let Some(rest) = k.strip_prefix(name) {
                            match rest {
                                "Size" => ore.size = i(ore.size),
                                "Count" => ore.count = i(ore.count),
                                "MinHeight" | "CenterHeight" => ore.min = i(ore.min),
                                "MaxHeight" | "Spread" => ore.max = i(ore.max),
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        st
    }
}
