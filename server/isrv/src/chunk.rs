//! 청크 한 칸 (정품 amy Chunk + amz ExtendedBlockStorage) 과 Anvil NBT 읽기/쓰기 (aqn AnvilChunkLoader),
//! 1.8 S21/S26 전송 형식 (gx.a(Chunk, boolean, int)).

use crate::block;
use crate::nbt::{Compound, Tag};
use std::sync::Arc;

/// 단면의 큰 배열은 `Arc` 로 공유한다. 저장 스냅샷(작업 스레드로 넘길 때)이 청크를 통째로
/// 복사하지 않고 참조만 늘리기 위해서다 — 값을 바꿀 때만 `Arc::make_mut` 이 그 배열 하나를 복사한다
/// (정품은 서버 스레드가 NBT 로 직렬화해 넘기지만, isrv 는 직렬화도 워커가 하므로 내용이 그대로인
/// 사본이 필요하다). 값·바이트는 예전과 같다.
#[derive(Clone)]
pub struct Section {
    /// y<<8 | z<<4 | x 순서, 값 = id<<4 | meta
    pub blocks: Arc<[u16; 4096]>,
    pub block_light: Arc<[u8; 2048]>,
    pub sky_light: Arc<[u8; 2048]>,
    /// amz.b blockRefCount (공기 아닌 칸 수)
    pub count: u32,
    /// amz.c tickRefCount (무작위 틱 블록 수 — randtick.rs)
    pub ticks: u32,
    /// ---- isflat ---- 1.16.5 모드: 1.8 번호로 담으면 속성을 잃는 칸의 정확한 1.16 상태 (색인 순 (칸, 상태)). 그 칸을 바꾸면 지운다.
    /// 다른 버전에서는 늘 None (docs/lanes/isflat.md §1)
    pub keep: Option<Arc<Vec<(u16, u16)>>>,
}

impl Section {
    pub fn new(sky: bool) -> Section {
        Section { blocks: Arc::new([0; 4096]), block_light: Arc::new([0; 2048]), sky_light: Arc::new([if sky { 0xFF } else { 0 }; 2048]), count: 0, ticks: 0, keep: None }
    }
    pub fn recount(&mut self) {
        self.count = self.blocks.iter().filter(|&&b| b >> 4 != 0).count() as u32;
        self.ticks = self.blocks.iter().filter(|&&b| crate::randtick::ticks_randomly(b >> 4)).count() as u32;
    }
}

#[inline]
pub fn nib_get(a: &[u8; 2048], i: usize) -> u8 {
    (a[i >> 1] >> ((i & 1) * 4)) & 15
}
#[inline]
pub fn nib_set(a: &mut [u8; 2048], i: usize, v: u8) {
    let s = (i & 1) * 4;
    a[i >> 1] = (a[i >> 1] & !(15 << s)) | ((v & 15) << s);
}

#[derive(Clone)]
pub struct Chunk {
    pub x: i32,
    pub z: i32,
    pub sections: [Option<Section>; 16],
    pub biomes: [u8; 256],
    /// amy.j heightMap: 위에서 처음 빛을 막는 블록 바로 위 y
    pub height: [i32; 256],
    /// ---- isflat ---- 1.16 Anvil 형식(섹션 팔레트)으로 저장할 청크 (1.16.5 모드에서 읽거나 만든 것)
    pub flat: bool,
    /// ---- isflat ---- 1.16 바이옴 1024 (읽은 그대로 — 저장 때 되씀. 없으면 2D 바이옴에서 만든다)
    pub biomes16: Option<Arc<Vec<i32>>>,
    /// 다시 쓸 때 그대로 넘길 나머지 Level 태그 (Entities, TileEntities, TileTicks, InhabitedTime …)
    pub extra: Compound,
    pub populated: bool,
    pub light_populated: bool,
    pub dirty: bool,
    pub sky: bool,
    /// 청크 내용 판 (블록·빛이 바뀔 때마다 +1). S21/S26 본문 캐시가 이 값으로 무효를 판단한다
    /// (정품에는 없다 — 우리 캐시용. docs/lanes/rs-perf2.md)
    pub rev: u64,
}

impl Chunk {
    pub fn empty(x: i32, z: i32, sky: bool) -> Chunk {
        Chunk { x, z, sections: Default::default(), biomes: [0xFF; 256], height: [0; 256], extra: Compound::new(), flat: false, biomes16: None, populated: false, light_populated: false, dirty: true, sky, rev: 1 }
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        match &self.sections[(y >> 4) as usize] {
            Some(s) => s.blocks[((y as usize & 15) << 8) | ((z as usize & 15) << 4) | (x as usize & 15)],
            None => 0,
        }
    }

    /// 칸을 바꾸고 이전 값을 돌려준다 (빛·높이 갱신은 World 가 한다)
    pub fn set(&mut self, x: i32, y: i32, z: i32, state: u16) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        if self.sections[(y >> 4) as usize].is_none() {
            if state >> 4 == 0 {
                return 0;
            }
            self.sections[(y >> 4) as usize] = Some(self.make_section(y >> 4));
        }
        let s = self.sections[(y >> 4) as usize].as_mut().unwrap();
        let i = ((y as usize & 15) << 8) | ((z as usize & 15) << 4) | (x as usize & 15);
        let blocks = Arc::make_mut(&mut s.blocks);
        let old = blocks[i];
        if old >> 4 == 0 && state >> 4 != 0 {
            s.count += 1;
        } else if old >> 4 != 0 && state >> 4 == 0 {
            s.count -= 1;
        }
        blocks[i] = state;
        // ---- isflat ---- 보존 칸: 게임이 그 칸을 바꾸면 1.8 번호가 다시 주인 (1.16.5 모드에만 있음)
        if let Some(k) = s.keep.as_mut() {
            if let Ok(j) = k.binary_search_by_key(&(i as u16), |e| e.0) {
                Arc::make_mut(k).remove(j);
            }
        }
        let (ot, nt) = (crate::randtick::ticks_randomly(old >> 4), crate::randtick::ticks_randomly(state >> 4));
        if ot && !nt {
            s.ticks -= 1;
        } else if !ot && nt {
            s.ticks += 1;
        }
        if old != state {
            self.dirty = true;
            self.rev += 1;
        }
        old
    }

    /// ---- isflat ---- 보존 칸 읽기 (1.16 상태, 없으면 None)
    pub fn keep_at(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        if !(0..256).contains(&y) {
            return None;
        }
        let k = self.sections[(y >> 4) as usize].as_ref()?.keep.as_ref()?;
        let i = (((y as usize & 15) << 8) | ((z as usize & 15) << 4) | (x as usize & 15)) as u16;
        k.binary_search_by_key(&i, |e| e.0).ok().map(|j| k[j].1 as u32)
    }

    /// ---- isflat ---- 보존 칸 쓰기 (칸 값은 그대로 — 부르는 쪽이 먼저 `set` 으로 서버 번호를 넣는다)
    pub fn set_keep(&mut self, x: i32, y: i32, z: i32, s16: u32) {
        if !(0..256).contains(&y) {
            return;
        }
        let Some(s) = self.sections[(y >> 4) as usize].as_mut() else { return };
        let i = (((y as usize & 15) << 8) | ((z as usize & 15) << 4) | (x as usize & 15)) as u16;
        let k = Arc::make_mut(s.keep.get_or_insert_with(Default::default));
        match k.binary_search_by_key(&i, |e| e.0) {
            Ok(j) => k[j].1 = s16 as u16,
            Err(j) => k.insert(j, (i, s16 as u16)),
        }
        self.dirty = true;
        self.rev += 1;
    }

    /// ---- isflat ---- 이 청크의 보존 칸 전부 (월드 좌표, 1.16 상태) — 1.16 클라에 청크 뒤 따로 보낸다
    pub fn keeps(&self) -> Vec<(i32, i32, i32, u32)> {
        let mut out = Vec::new();
        for (sy, s) in self.sections.iter().enumerate() {
            let Some(k) = s.as_ref().and_then(|s| s.keep.as_ref()) else { continue };
            for &(i, st) in k.iter() {
                let i = i as i32;
                out.push((self.x * 16 + (i & 15), sy as i32 * 16 + (i >> 8), self.z * 16 + ((i >> 4) & 15), st as u32));
            }
        }
        out
    }

    /// 새 단면: 하늘빛은 지금 보이는 대로 (높이 위면 15) — 빈 단면이 보여 주던 값과 같게
    fn make_section(&self, sy: i32) -> Section {
        let mut s = Section::new(self.sky);
        if self.sky {
            let sl = Arc::make_mut(&mut s.sky_light);
            for yy in 0..16 {
                for zz in 0..16 {
                    for xx in 0..16 {
                        let lit = if sy * 16 + yy >= self.height[(zz << 4 | xx) as usize] { 15 } else { 0 };
                        nib_set(sl, ((yy as usize) << 8) | ((zz as usize) << 4) | xx as usize, lit);
                    }
                }
            }
        }
        s
    }

    pub fn light(&self, sky: bool, x: i32, y: i32, z: i32) -> u8 {
        if y >= 256 {
            return if sky && self.sky { 15 } else { 0 };
        }
        if y < 0 {
            return 0;
        }
        match &self.sections[(y >> 4) as usize] {
            Some(s) => {
                let i = ((y as usize & 15) << 8) | ((z as usize & 15) << 4) | (x as usize & 15);
                nib_get(if sky { &s.sky_light } else { &s.block_light }, i)
            }
            // 빈 단면: 하늘이 보이면 15 (정품 amy.a(ads, cj) 가 canSeeSky 면 하늘빛 그대로)
            None => {
                if sky && self.sky && y >= self.height[((z & 15) << 4 | (x & 15)) as usize] {
                    15
                } else {
                    0
                }
            }
        }
    }

    pub fn set_light(&mut self, sky: bool, x: i32, y: i32, z: i32, v: u8) {
        if !(0..256).contains(&y) {
            return;
        }
        if self.sections[(y >> 4) as usize].is_none() {
            let full = if sky { v == 15 } else { v == 0 };
            if full {
                return;
            }
            self.sections[(y >> 4) as usize] = Some(self.make_section(y >> 4));
        }
        let s = self.sections[(y >> 4) as usize].as_mut().unwrap();
        let i = ((y as usize & 15) << 8) | ((z as usize & 15) << 4) | (x as usize & 15);
        let a = if sky { Arc::make_mut(&mut s.sky_light) } else { Arc::make_mut(&mut s.block_light) };
        nib_set(a, i, v);
        self.dirty = true;
        self.rev += 1;
    }

    /// amy.b() generateHeightMap 의 높이 부분: 위에서부터 빛을 막는(불투명도>0) 첫 블록의 y+1
    pub fn recalc_height(&mut self) {
        for z in 0..16 {
            for x in 0..16 {
                self.recalc_height_at(x, z);
            }
        }
    }

    pub fn recalc_height_at(&mut self, x: i32, z: i32) {
        let top = self.sections.iter().rposition(|s| s.as_ref().is_some_and(|s| s.count > 0)).map(|i| i as i32 * 16 + 16).unwrap_or(0);
        let mut h = 0;
        for y in (0..top).rev() {
            if block::row(self.get(x, y, z) >> 4).opacity > 0 {
                h = y + 1;
                break;
            }
        }
        self.height[((z & 15) << 4 | (x & 15)) as usize] = h;
    }

    pub fn biome(&self, x: i32, z: i32) -> u8 {
        self.biomes[((z & 15) << 4 | (x & 15)) as usize]
    }

    /// 새 청크의 빛 씨앗 — `World::init_light` 의 청크 안쪽 부분(정품 amy.b() generateSkylightMap +
    /// 블록빛 원천). 이웃 청크가 필요 없어 생성 스레드에서 해도 된다. 돌려주는 것은 블록빛 원천의
    /// 월드 좌표 (설치 뒤 `World::finish_light` 가 이웃으로 퍼뜨린다).
    pub fn seed_light(&mut self) -> Vec<(i32, i32, i32)> {
        let sky = self.sky;
        let mut seeds = Vec::new();
        for s in self.sections.iter_mut().flatten() {
            Arc::make_mut(&mut s.block_light).fill(0);
            if sky {
                Arc::make_mut(&mut s.sky_light).fill(0);
            }
        }
        for z in 0..16 {
            for x in 0..16 {
                let h = self.height[(z << 4 | x) as usize];
                if sky {
                    for y in h..256 {
                        if self.sections[(y >> 4) as usize].is_some() {
                            self.set_light(true, x, y, z, 15);
                        }
                    }
                }
                for y in 0..256 {
                    let l = block::row(self.get(x, y, z) >> 4).light;
                    if l > 0 {
                        self.set_light(false, x, y, z, l);
                        seeds.push((self.x * 16 + x, y, self.z * 16 + z));
                    }
                }
            }
        }
        self.light_populated = true;
        self.dirty = true;
        self.rev += 1;
        seeds
    }

    // ───────── Anvil NBT (aqn.a(adm, dn) / aqn.a(amy, adm, dn)) ─────────

    pub fn from_nbt(root: &Compound, sky: bool) -> Option<Chunk> {
        Self::from_nbt_keep(root, sky, false)
    }

    /// `keep_v5` 이면 256..4095 번 블록(v5 모드 블록·「없는 블록」 자리표시)을 그대로 둔다 (mods-v5.md §2)
    pub fn from_nbt_keep(root: &Compound, sky: bool, keep_v5: bool) -> Option<Chunk> {
        Self::from_nbt_v5(root, sky, keep_v5, None)
    }

    /// [`from_nbt_keep`] + 옛 v5 블록 번호 옮기기 (`moved` = level.dat Gesshoku.Moved, v5/table.rs — 1.12 정품 아이템 번호에 붙었던 모드 블록)
    pub fn from_nbt_v5(root: &Compound, sky: bool, keep_v5: bool, moved: Option<&std::collections::BTreeMap<u16, u16>>) -> Option<Chunk> {
        let level = root.compound("Level")?;
        // ---- isflat ---- 1.13+ 형식(섹션 Palette·BlockStates) 이면 1.16 읽기 (1.16.5 모드 세계)
        if root.int("DataVersion") >= 1451 || level.list("Sections").iter().any(|t| t.compound().is_some_and(|c| c.has("Palette"))) {
            return crate::flat::anvil::read(root, sky);
        }
        let x = level.opt_int("xPos")? as i32;
        let z = level.opt_int("zPos")? as i32;
        let mut c = Chunk::empty(x, z, sky);
        // 옛 v5 블록 번호를 바꾼 청크는 다시 저장되게 (dirty)
        let mut remapped = false;
        for t in level.list("Sections") {
            let Some(s) = t.compound() else { continue };
            let y = s.int("Y") as i32;
            if !(0..16).contains(&y) {
                continue;
            }
            let (Some(blocks), Some(data)) = (s.bytes("Blocks"), s.bytes("Data")) else { continue };
            if blocks.len() != 4096 || data.len() != 2048 {
                continue;
            }
            let add = s.bytes("Add").filter(|a| a.len() == 2048);
            let mut sec = Section::new(sky);
            let mut sec_blocks = [0u16; 4096];
            for i in 0..4096 {
                let hi = add.map(|a| (a[i >> 1] >> ((i & 1) * 4)) & 15).unwrap_or(0) as u16;
                let mut id = (hi << 8) | blocks[i] as u16;
                if keep_v5 && id >= crate::v5::BLOCK_MIN {
                    if let Some(&n) = moved.and_then(|m| m.get(&id)) {
                        id = n;
                        remapped = true;
                    }
                }
                let meta = ((data[i >> 1] >> ((i & 1) * 4)) & 15) as u16;
                sec_blocks[i] = if keep_v5 && id >= crate::v5::BLOCK_MIN { (id << 4) | meta } else { block::sanitize((id << 4) | meta) };
            }
            sec.blocks = Arc::new(sec_blocks);
            if let Some(bl) = s.bytes("BlockLight").filter(|a| a.len() == 2048) {
                Arc::make_mut(&mut sec.block_light).copy_from_slice(bl);
            }
            if sky {
                if let Some(sl) = s.bytes("SkyLight").filter(|a| a.len() == 2048) {
                    Arc::make_mut(&mut sec.sky_light).copy_from_slice(sl);
                }
            }
            sec.recount();
            c.sections[y as usize] = Some(sec);
        }
        if let Some(b) = level.bytes("Biomes").filter(|b| b.len() == 256) {
            c.biomes.copy_from_slice(b);
        }
        match level.ints("HeightMap").filter(|h| h.len() == 256) {
            Some(h) => c.height.copy_from_slice(h),
            None => c.recalc_height(),
        }
        c.populated = level.boolean("TerrainPopulated");
        c.light_populated = level.boolean("LightPopulated");
        let managed = ["xPos", "zPos", "Sections", "Biomes", "HeightMap", "TerrainPopulated", "LightPopulated", "LastUpdate", "V"];
        for (k, v) in &level.0 {
            if !managed.contains(&k.as_str()) {
                c.extra.0.push((k.clone(), v.clone()));
            }
        }
        // ---- isrv12 ---- 1.12 세계를 다른 버전 서버로 열면 셜커 상자는 상자로 낮춰지므로(v1122::blocks::down) 타일도 상자로 (내용물 보존)
        if !crate::v1122::item::on() {
            if let Some(crate::nbt::Tag::List(_, v)) = c.extra.get_mut("TileEntities") {
                for t in v.iter_mut() {
                    if let crate::nbt::Tag::Compound(tc) = t {
                        if tc.str("id") == crate::v1122::blocks::SHULKER_TE {
                            tc.set("id", Tag::Str("Chest".into()));
                        }
                    }
                }
            }
        }
        // ---- itemalias ---- 타일 엔티티는 열 때까지 NBT 그대로 들고 있으므로(container/tiles.rs 가 늦게 해석) 읽는 이 자리에서
        // 아이템 칸의 옛 이름을 바꾼다. 바꾼 게 있으면 다음 저장에 새 이름으로 남게 dirty
        let aliased = match c.extra.get_mut("TileEntities") {
            Some(crate::nbt::Tag::List(_, v)) => v.iter_mut().filter_map(|t| if let Tag::Compound(tc) = t { Some(crate::v5::item::alias_nbt(tc)) } else { None }).sum::<u32>(),
            _ => 0,
        };
        c.dirty = remapped || aliased > 0;
        // ---- isflat ---- 1.16.5 모드면 다음 저장부터 1.16 형식 (옛 세계를 그 모드로 열면 옮겨 담음)
        c.flat = crate::flat::on();
        Some(c)
    }

    pub fn to_nbt(&self, world_time: i64) -> Compound {
        // ---- isflat ---- 1.16.5 모드 청크는 1.16 Anvil 형식으로
        if self.flat {
            return crate::flat::anvil::write(self, world_time);
        }
        let mut level = Compound::new();
        level.set("V", Tag::Byte(1));
        level.set("xPos", Tag::Int(self.x));
        level.set("zPos", Tag::Int(self.z));
        level.set("LastUpdate", Tag::Long(world_time));
        level.set("HeightMap", Tag::Ints(self.height.to_vec()));
        level.set("TerrainPopulated", Tag::Byte(self.populated as i8));
        level.set("LightPopulated", Tag::Byte(self.light_populated as i8));
        let mut secs = Vec::new();
        for (y, s) in self.sections.iter().enumerate() {
            let Some(s) = s else { continue };
            if s.count == 0 {
                continue;
            }
            let mut blocks = vec![0u8; 4096];
            let mut data = vec![0u8; 2048];
            let mut add = vec![0u8; 2048];
            let mut has_add = false;
            for i in 0..4096 {
                let st = s.blocks[i];
                let id = st >> 4;
                blocks[i] = (id & 0xFF) as u8;
                if id > 255 {
                    has_add = true;
                    add[i >> 1] |= (((id >> 8) & 15) as u8) << ((i & 1) * 4);
                }
                data[i >> 1] |= ((st & 15) as u8) << ((i & 1) * 4);
            }
            let mut c = Compound::new();
            c.set("Y", Tag::Byte(y as i8));
            c.set("Blocks", Tag::Bytes(blocks));
            if has_add {
                c.set("Add", Tag::Bytes(add));
            }
            c.set("Data", Tag::Bytes(data));
            c.set("BlockLight", Tag::Bytes(s.block_light.to_vec()));
            // 정품: 하늘 없는 차원도 SkyLight 를 0 배열로 쓴다
            c.set("SkyLight", Tag::Bytes(if self.sky { s.sky_light.to_vec() } else { vec![0; 2048] }));
            secs.push(Tag::Compound(c));
        }
        level.set("Sections", Tag::List(10, secs));
        level.set("Biomes", Tag::Bytes(self.biomes.to_vec()));
        for (k, v) in &self.extra.0 {
            level.set(k, v.clone());
        }
        for (k, def) in [("Entities", 10u8), ("TileEntities", 10)] {
            if !level.has(k) {
                level.set(k, Tag::List(def, vec![]));
            }
        }
        if !level.has("InhabitedTime") {
            level.set("InhabitedTime", Tag::Long(0));
        }
        let mut root = Compound::new();
        root.set("Level", Tag::Compound(level));
        root
    }

    // ───────── 전송 (gx.a(amy, boolean full, int mask)) ─────────

    /// 단면 블록 4096개를 전송 바이트열로. 리틀엔디언이면 u16 배열을 그대로 바이트로 본다
    /// (`to_le_bytes` 4096번보다 훨씬 빠르다 — 청크 하나에 단면이 16개까지 붙는다).
    #[cfg(target_endian = "little")]
    fn block_bytes(s: &Section) -> &[u8] {
        // SAFETY: u16 배열(초기화됨)을 u8 로 읽는 것. 정렬은 u8 이 1이라 항상 맞고,
        // 리틀엔디언에서 u16 의 메모리 바이트열은 to_le_bytes 와 같다. 읽기 전용.
        unsafe { std::slice::from_raw_parts(s.blocks.as_ptr() as *const u8, 4096 * 2) }
    }

    #[cfg(not(target_endian = "little"))]
    fn block_bytes(s: &Section) -> Vec<u8> {
        let mut v = Vec::with_capacity(4096 * 2);
        for &b in s.blocks.iter() {
            v.extend_from_slice(&b.to_le_bytes());
        }
        v
    }

    /// (보낼 단면 표, 데이터). 정품: 빈(blockRefCount 0) 단면은 빼고, full 이면 바이옴 256 바이트를 붙인다
    pub fn encode(&self, full: bool, want: u16) -> (u16, Vec<u8>) {
        let mut mask = 0u16;
        for (y, s) in self.sections.iter().enumerate() {
            if let Some(s) = s {
                if (!full || s.count > 0) && want & (1 << y) != 0 {
                    mask |= 1 << y;
                }
            }
        }
        let n = mask.count_ones() as usize;
        let mut d = Vec::with_capacity(n * (8192 + 2048 + if self.sky { 2048 } else { 0 }) + 256);
        let secs = || (0..16).filter(move |y| mask & (1 << y) != 0).map(|y| self.sections[y].as_ref().unwrap());
        for s in secs() {
            d.extend_from_slice(Self::block_bytes(s));
        }
        for s in secs() {
            d.extend_from_slice(&s.block_light[..]);
        }
        if self.sky {
            for s in secs() {
                d.extend_from_slice(&s.sky_light[..]);
            }
        }
        if full {
            d.extend_from_slice(&self.biomes);
        }
        (mask, d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nbt_roundtrip_and_encode() {
        let mut c = Chunk::empty(3, -4, true);
        c.set(1, 70, 2, 1 << 4);
        c.set(15, 0, 15, (35 << 4) | 14);
        c.recalc_height();
        assert_eq!(c.height[(2 << 4) | 1], 71);
        c.extra.set("Entities", Tag::List(10, vec![]));
        c.extra.set("Custom", Tag::Int(9));
        let n = c.to_nbt(5);
        let d = Chunk::from_nbt(&n, true).unwrap();
        assert_eq!((d.x, d.z), (3, -4));
        assert_eq!(d.get(1, 70, 2), 1 << 4);
        assert_eq!(d.get(15, 0, 15), (35 << 4) | 14);
        assert_eq!(d.extra.int("Custom"), 9);
        let (mask, data) = d.encode(true, 0xFFFF);
        assert_eq!(mask, 0b10001);
        assert_eq!(data.len(), 2 * 12288 + 256);
    }

    /// 전송 블록 바이트가 `to_le_bytes` 와 같은가 (리틀엔디언에서 u16 배열을 그대로 보는 빠른 길)
    #[test]
    fn encode_blocks_match_to_le_bytes() {
        let mut c = Chunk::empty(0, 0, true);
        c.set(1, 70, 2, (35 << 4) | 14);
        c.set(15, 0, 15, 7 << 4);
        c.recalc_height();
        let (mask, d) = c.encode(true, 0xFFFF);
        assert!(mask & 1 != 0, "단면 0 이 있어야 한다");
        let s = c.sections[0].as_ref().unwrap();
        let expect: Vec<u8> = s.blocks.iter().flat_map(|b| b.to_le_bytes()).collect();
        assert_eq!(&d[..8192], &expect[..], "블록 바이트");
    }
}
