//! 지도 (정품 `zh` ItemEmptyMap 395 · `aab` ItemMap 358 · `atg` MapData · `atf` MapDecoration · `gu` S34PacketMaps).
//!
//! - 빈 지도 우클릭 `zh.a`: 새 번호(idcounts.dat "map"), 크기 0, 플레이어 자리로 가운데 맞춤 `atg.a(x, z, scale)`, 차원,
//!   하나 줄이고 남으면 가방(안 들어가면 떨굼), stat.useItem
//! - 가방 틱 `wm.k` → `aab.a(zx, adm, pk, slot, 손에 듦)`: 자료가 없으면 크기 3 으로 새로 만들고 번호를 바꿈 `aab.a(zx, adm)`,
//!   표시 갱신 `atg.a(wn, zx)`, 손에 들었으면 땅 그리기 `aab.a(adm, pk, atg)` (차원이 같을 때)
//! - 보내기 `lf.l`: 가방 40 칸의 지도마다 `atg.a.a(zx)` — 처음은 바뀐 네모 전부, 그 뒤 바뀐 곳이 있으면 그 네모, 아니면 5 번에 한 번 표시만
//! - 액자 속 지도 `lh` (10 틱마다): 보는 사람마다 `atg.a(wn, zx)` + 보내기, 액자 표시 "frame-<eid>"
//! - 저장: data/map_<번호>.dat {data: dimension·xCenter·zCenter·scale·width·height·colors}, data/idcounts.dat {map}
//! - 색: 블록 상태별 arn.M 은 data/mapstate189.txt (tools/dump/MapStateDump.java 로 정품 jar 에서 뽑음)
//!
//! 다른 점(미확인): 같은 수의 색이 여럿이면 정품은 HashMultiset 순서(객체 해시)라 정해지지 않는다 — 여기선 먼저 나온 색.
//! 지도 늘리기(aab.d onCreated, map_is_scaling) 는 아직 없다.

use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const FILLED: i16 = 358;
pub const EMPTY: i16 = 395;

/// atf: 종류(0 플레이어 · 1 액자 · 6 지도 밖) · x · z · 방향 0..15
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deco {
    pub ty: u8,
    pub x: i8,
    pub z: i8,
    pub rot: i8,
}

/// atg.a MapInfo (플레이어마다)
#[derive(Clone, Debug)]
struct Tracker {
    eid: i32,
    /// d: 보낼 네모가 있음
    dirty: bool,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    /// i: 5 번에 한 번 표시
    ticks: i32,
    /// b: 그리기 단계 (열 & 15)
    pub step: i32,
}

impl Tracker {
    fn new(eid: i32) -> Tracker {
        Tracker { eid, dirty: true, x0: 0, z0: 0, x1: 127, z1: 127, ticks: 0, step: 0 }
    }
    /// atg.a.a(int, int)
    fn mark(&mut self, x: i32, z: i32) {
        if self.dirty {
            self.x0 = self.x0.min(x);
            self.z0 = self.z0.min(z);
            self.x1 = self.x1.max(x);
            self.z1 = self.z1.max(z);
        } else {
            self.dirty = true;
            self.x0 = x;
            self.z0 = z;
            self.x1 = x;
            self.z1 = z;
        }
    }
}

#[derive(Clone, Debug)]
pub struct MapData {
    pub x_center: i32,
    pub z_center: i32,
    pub dim: i8,
    pub scale: i8,
    pub colors: Vec<u8>,
    trackers: Vec<Tracker>,
    /// atg.h LinkedHashMap — 넣은 순서 (같은 이름은 자리 그대로 바꿈)
    pub decos: Vec<(String, Deco)>,
    dirty: bool,
}

impl MapData {
    fn new() -> MapData {
        MapData { x_center: 0, z_center: 0, dim: 0, scale: 0, colors: vec![0; 16384], trackers: Vec::new(), decos: Vec::new(), dirty: false }
    }

    /// atg.a(double, double, int): 지도 칸 격자에 맞춘 가운데
    pub fn center(&mut self, x: f64, z: f64, scale: i32) {
        let i = 128 * (1 << scale);
        let j = ((x + 64.0) / i as f64).floor() as i32;
        let k = ((z + 64.0) / i as f64).floor() as i32;
        self.x_center = j * i + i / 2 - 64;
        self.z_center = k * i + i / 2 - 64;
    }

    fn put_deco(&mut self, name: &str, d: Deco) {
        if let Some(e) = self.decos.iter_mut().find(|(n, _)| n == name) {
            e.1 = d;
        } else {
            self.decos.push((name.to_string(), d));
        }
    }

    fn remove_deco(&mut self, name: &str) {
        self.decos.retain(|(n, _)| n != name);
    }

    /// atg.a(int type, adm, String, double x, double z, double rot)
    fn add_deco(&mut self, mut ty: u8, world_time: i64, name: &str, x: f64, z: f64, mut rot: f64) {
        let s = 1 << self.scale;
        let fx = (x - self.x_center as f64) as f32 / s as f32;
        let fz = (z - self.z_center as f64) as f32 / s as f32;
        let mut bx = jbyte((fx * 2.0) as f64 + 0.5);
        let mut bz = jbyte((fz * 2.0) as f64 + 0.5);
        let lim = 63.0f32;
        let r;
        if fx >= -lim && fz >= -lim && fx <= lim && fz <= lim {
            rot += if rot < 0.0 { -8.0 } else { 8.0 };
            let mut rr = jbyte(rot * 16.0 / 360.0);
            if self.dim < 0 {
                let t = (world_time / 10) as i32;
                rr = (t.wrapping_mul(t).wrapping_mul(34187121).wrapping_add(t.wrapping_mul(121)) >> 15 & 15) as i8;
            }
            r = rr;
        } else {
            if !(fx.abs() < 320.0) || !(fz.abs() < 320.0) {
                self.remove_deco(name);
                return;
            }
            ty = 6;
            r = 0;
            if fx <= -lim {
                bx = jbyte(lim as f64 * 2.0 + 2.5);
            }
            if fz <= -lim {
                bz = jbyte(lim as f64 * 2.0 + 2.5);
            }
            if fx >= lim {
                bx = jbyte(lim as f64 * 2.0 + 1.0);
            }
            if fz >= lim {
                bz = jbyte(lim as f64 * 2.0 + 1.0);
            }
        }
        self.put_deco(name, Deco { ty, x: bx, z: bz, rot: r });
    }

    /// atg.a(int, int): 칸이 바뀜 → 저장 표시 + 모든 보는 사람 네모
    fn changed(&mut self, x: i32, z: i32) {
        self.dirty = true;
        for t in self.trackers.iter_mut() {
            t.mark(x, z);
        }
    }

    fn tracker(&mut self, eid: i32) -> &mut Tracker {
        if !self.trackers.iter().any(|t| t.eid == eid) {
            self.trackers.push(Tracker::new(eid));
        }
        self.trackers.iter_mut().find(|t| t.eid == eid).unwrap()
    }

    fn read(c: &Compound) -> MapData {
        let mut m = MapData::new();
        m.dim = c.int("dimension") as i8;
        m.x_center = c.int("xCenter") as i32;
        m.z_center = c.int("zCenter") as i32;
        m.scale = (c.int("scale") as i32).clamp(0, 4) as i8;
        let (w, h) = (c.int("width") as i32, c.int("height") as i32);
        let raw = c.bytes("colors").map(|b| b.to_vec()).unwrap_or_default();
        if w == 128 && h == 128 && raw.len() == 16384 {
            m.colors = raw;
        } else {
            // atg.a(dn): 가운데에 옮겨 담음
            let (ox, oz) = ((128 - w) / 2, (128 - h) / 2);
            for z in 0..h {
                for x in 0..w {
                    let (tx, tz) = (x + ox, z + oz);
                    if (0..128).contains(&tx) && (0..128).contains(&tz) {
                        if let Some(&v) = raw.get((x + z * w) as usize) {
                            m.colors[(tx + tz * 128) as usize] = v;
                        }
                    }
                }
            }
        }
        m
    }

    fn write(&self) -> Compound {
        let mut c = Compound::new();
        c.set("dimension", Tag::Byte(self.dim));
        c.set("xCenter", Tag::Int(self.x_center));
        c.set("zCenter", Tag::Int(self.z_center));
        c.set("scale", Tag::Byte(self.scale));
        c.set("width", Tag::Short(128));
        c.set("height", Tag::Short(128));
        c.set("colors", Tag::Bytes(self.colors.clone()));
        c
    }
}

/// 자바 (byte)(double): int 로 자른 뒤 아래 8 비트
fn jbyte(v: f64) -> i8 {
    (v as i32) as i8
}

#[derive(Default)]
struct Store {
    dir: Option<PathBuf>,
    maps: HashMap<i16, MapData>,
    /// idcounts.dat 의 "map" (None = 아직 안 읽음)
    count: Option<i32>,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

fn with<R>(dir: &Path, f: impl FnOnce(&mut Store) -> R) -> R {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        if s.dir.as_deref() != Some(dir) {
            *s = Store { dir: Some(dir.to_path_buf()), ..Default::default() };
        }
        f(&mut s)
    })
}

fn file(dir: &Path, id: i16) -> PathBuf {
    dir.join(format!("data/map_{id}.dat"))
}

/// adm.a(Class, "map_N") — 메모리에 없으면 파일에서
fn load(s: &mut Store, dir: &Path, id: i16) -> bool {
    if s.maps.contains_key(&id) {
        return true;
    }
    let Ok(b) = std::fs::read(file(dir, id)) else { return false };
    let Ok(c) = crate::nbt::read_gzip(&b) else { return false };
    let Some(d) = c.compound("data") else { return false };
    s.maps.insert(id, MapData::read(d));
    true
}

/// adm.b("map") getUniqueDataId: idcounts.dat 를 읽어 +1, 바로 저장
fn new_id(s: &mut Store, dir: &Path) -> i16 {
    let cur = match s.count {
        Some(c) => Some(c),
        None => std::fs::read(dir.join("data/idcounts.dat")).ok().and_then(|b| crate::nbt::read(&b).ok().or_else(|| crate::nbt::read_gzip(&b).ok())).and_then(|c| c.opt_int("map")).map(|v| v as i32),
    };
    let next = cur.map(|c| c + 1).unwrap_or(0);
    s.count = Some(next);
    let mut c = Compound::new();
    c.set("map", Tag::Short(next as i16));
    let _ = std::fs::create_dir_all(dir.join("data"));
    // 정품 ath.a(): idcounts.dat 는 압축 없이 (dz.a(dn, DataOutput))
    let _ = std::fs::write(dir.join("data/idcounts.dat"), crate::nbt::write(&c));
    next as i16
}

/// 비교기·조합이 읽는 크기 (container::map_scale)
pub fn scale(dir: &Path, id: i16) -> Option<i32> {
    with(dir, |s| if load(s, dir, id) { s.maps.get(&id).map(|m| m.scale as i32) } else { None })
}

/// 저장 (le 저장 때 ath.a saveAllData — 바뀐 것만)
pub fn save(dir: &Path) {
    with(dir, |s| {
        for (id, m) in s.maps.iter_mut() {
            if !m.dirty {
                continue;
            }
            let mut root = Compound::new();
            root.set("data", Tag::Compound(m.write()));
            let _ = std::fs::create_dir_all(dir.join("data"));
            if crate::nbt::save_gzip_file(&file(dir, *id), &root).is_ok() {
                m.dirty = false;
            }
        }
    });
}

/// 시험용: 메모리의 지도
pub fn get(dir: &Path, id: i16) -> Option<MapData> {
    with(dir, |s| if load(s, dir, id) { s.maps.get(&id).cloned() } else { None })
}

// ───────── 블록 색 ─────────

/// 블록 상태 (id<<4|meta) → arn.M
pub fn color_of(state: u16) -> u8 {
    static T: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let mut v = vec![0u8; 4096];
        for l in include_str!("../../../data/mapstate189.txt").lines() {
            if l.starts_with('#') || l.trim().is_empty() {
                continue;
            }
            let n: Vec<u16> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if n.len() == 17 && n[0] < 256 {
                for m in 0..16 {
                    v[(n[0] as usize) << 4 | m] = n[m + 1] as u8;
                }
            }
        }
        v
    });
    t[(state as usize) & 4095]
}

// ───────── 빈 지도 ─────────

/// zh.a(zx, adm, wn) onItemRightClick
pub fn use_empty(srv: &mut Server, i: usize) {
    let dir = srv.level.dir.clone();
    let (x, z) = (srv.players[i].x, srv.players[i].z);
    let dim = srv.world.dim as i8;
    let id = with(&dir, |s| {
        let id = new_id(s, &dir);
        let mut m = MapData::new();
        m.scale = 0;
        m.center(x, z, 0);
        m.dim = dim;
        m.dirty = true;
        s.maps.insert(id, m);
        id
    });
    let map = Item::new(FILLED, 1, id);
    let slot = srv.players[i].inv.held;
    let creative = srv.players[i].creative();
    // zh.a: ☃.b-- (0 이 되면 새 지도를 돌려줘 손 칸을 바꿈). 크리에이티브는 xc.a(tryUseItem) 가 개수를 되돌린다
    let Some(count) = srv.players[i].inv.main[slot].as_ref().map(|s| s.count) else { return };
    if count - 1 <= 0 {
        srv.players[i].inv.main[slot] = Some(map);
    } else {
        if !creative {
            if let Some(st) = srv.players[i].inv.main[slot].as_mut() {
                st.count -= 1;
            }
        }
        if let Some(rest) = srv.players[i].inv.add(map) {
            crate::entity::drop_from_player(srv, i, rest, false);
        }
        srv.add_stat(i, "stat.useItem.minecraft.map", 1);
    }
    srv.send_inventory(i);
}

// ───────── 틱 ─────────

/// atg.a(wn, zx) — `on_frame` 이면 액자 eid
fn update_decos(srv: &Server, m: &mut MapData, i: usize, stack: &Item, on_frame: Option<(i32, (i32, i32, i32), u8)>) {
    let p = &srv.players[i];
    m.tracker(p.eid);
    let has = |p: &crate::player::Player| p.inv.main.iter().chain(p.inv.armor.iter()).flatten().any(|s| s.id == stack.id && s.damage == stack.damage);
    if !has(p) {
        m.remove_deco(&p.name);
    }
    let time = srv.world.time;
    let mut k = 0;
    while k < m.trackers.len() {
        let eid = m.trackers[k].eid;
        let holder = srv.players.iter().find(|q| q.eid == eid && q.joined);
        match holder {
            Some(q) if has(q) || on_frame.is_some() => {
                if on_frame.is_none() && srv.world.dim as i8 == m.dim {
                    let (name, x, z, yaw) = (q.name.clone(), q.x, q.z, q.yaw as f64);
                    m.add_deco(0, time, &name, x, z, yaw);
                }
                k += 1;
            }
            _ => {
                m.trackers.remove(k);
            }
        }
    }
    if let Some((eid, pos, facing)) = on_frame {
        let rot = (crate::hanging::horiz(facing) as i32 * 90) as f64;
        m.add_deco(1, time, &format!("frame-{eid}"), pos.0 as f64, pos.2 as f64, rot);
    }
    if let Some(list) = stack.tag.as_ref().map(|t| t.list("Decorations").to_vec()) {
        for d in list.iter().filter_map(|t| t.compound()) {
            let id = d.str("id").to_string();
            if !m.decos.iter().any(|(n, _)| *n == id) {
                m.add_deco(d.int("type") as u8, time, &id, d.float("x"), d.float("z"), d.float("rot"));
            }
        }
    }
}

/// aab.a(adm, pk, atg) updateMapData — 손에 든 플레이어 둘레 땅 그리기
fn draw(srv: &mut Server, m: &mut MapData, eid: i32, px: f64, pz: f64) {
    if srv.world.dim as i8 != m.dim {
        return;
    }
    let s = 1i32 << m.scale;
    let (cx, cz) = (m.x_center, m.z_center);
    let ix = (px - cx as f64).floor() as i32 / s + 64;
    let iz = (pz - cz as f64).floor() as i32 / s + 64;
    let mut r = 128 / s;
    let no_sky = !srv.world.sky;
    if no_sky {
        r /= 2;
    }
    let step = {
        let t = m.tracker(eid);
        t.step += 1;
        t.step
    };
    let mut flag = false;
    for i in (ix - r + 1)..(ix + r) {
        if (i & 15) != (step & 15) && !flag {
            continue;
        }
        flag = false;
        let mut prev = 0.0f64;
        for j in (iz - r - 1)..(iz + r) {
            if !(i >= 0 && j >= -1 && i < 128 && j < 128) {
                continue;
            }
            let (di, dj) = (i - ix, j - iz);
            let far = di * di + dj * dj > (r - 2) * (r - 2);
            let bx = (cx / s + i - 64) * s;
            let bz = (cz / s + j - 64) * s;
            // ld.d: chunkLoadOverride — 없는 청크도 읽거나 만든다
            srv.world.load_chunk(bx >> 4, bz >> 4);
            let mut counts: Vec<(u8, i32)> = Vec::new();
            let add = |counts: &mut Vec<(u8, i32)>, c: u8, n: i32| {
                if let Some(e) = counts.iter_mut().find(|e| e.0 == c) {
                    e.1 += n;
                } else {
                    counts.push((c, n));
                }
            };
            let mut depth = 0i32;
            let mut height = 0.0f64;
            if no_sky {
                let mut h = bx.wrapping_add(bz.wrapping_mul(231871));
                h = h.wrapping_mul(h).wrapping_mul(31287121).wrapping_add(h.wrapping_mul(11));
                if (h >> 20 & 1) == 0 {
                    add(&mut counts, color_of(3 << 4), 10);
                } else {
                    add(&mut counts, color_of(1 << 4), 100);
                }
                height = 100.0;
            } else {
                for a in 0..s {
                    for b in 0..s {
                        let (wx, wz) = (bx + a, bz + b);
                        let ch = &srv.world.chunks[&(wx >> 4, wz >> 4)];
                        let mut y = ch.height[(((wz & 15) << 4) | (wx & 15)) as usize] + 1;
                        let mut state = 0u16;
                        if y > 1 {
                            loop {
                                y -= 1;
                                state = srv.world.get(wx, y, wz);
                                if !(color_of(state) == 0 && y > 0) {
                                    break;
                                }
                            }
                            if y > 0 && crate::randtick::mat_liquid(crate::randtick::mat(state)) {
                                let mut k = y - 1;
                                loop {
                                    let st = srv.world.get(wx, k, wz);
                                    k -= 1;
                                    depth += 1;
                                    if !(k > 0 && crate::randtick::mat_liquid(crate::randtick::mat(st))) {
                                        break;
                                    }
                                }
                            }
                        }
                        height += y as f64 / (s * s) as f64;
                        add(&mut counts, color_of(state), 1);
                    }
                }
            }
            depth /= s * s;
            let mut d = (height - prev) * 4.0 / (s + 4) as f64 + (((i + j) & 1) as f64 - 0.5) * 0.4;
            let mut shade = 1u8;
            if d > 0.6 {
                shade = 2;
            }
            if d < -0.6 {
                shade = 0;
            }
            // Multisets.copyHighestCountFirst 의 첫 것 (같은 수면 먼저 나온 것)
            let mut color = 0u8;
            let mut best = 0;
            for &(c, n) in &counts {
                if n > best {
                    best = n;
                    color = c;
                }
            }
            if color == 12 {
                d = depth as f64 * 0.1 + ((i + j) & 1) as f64 * 0.2;
                shade = 1;
                if d < 0.5 {
                    shade = 2;
                }
                if d > 0.9 {
                    shade = 0;
                }
            }
            prev = height;
            if j >= 0 && di * di + dj * dj < r * r && (!far || ((i + j) & 1) != 0) {
                let k = (i + j * 128) as usize;
                let new = color * 4 + shade;
                if m.colors[k] != new {
                    m.colors[k] = new;
                    m.changed(i, j);
                    flag = true;
                }
            }
        }
    }
}

/// atg.a.a(zx) → gu
fn packet(m: &mut MapData, eid: i32, id: i16) -> Option<Out> {
    let scale = m.scale;
    let decos: Vec<Deco> = m.decos.iter().map(|(_, d)| *d).collect();
    let t = m.trackers.iter_mut().find(|t| t.eid == eid)?;
    let (x0, z0, w, h) = if t.dirty {
        t.dirty = false;
        (t.x0, t.z0, t.x1 + 1 - t.x0, t.z1 + 1 - t.z0)
    } else {
        let send = t.ticks % 5 == 0;
        t.ticks += 1;
        if !send {
            return None;
        }
        (0, 0, 0, 0)
    };
    let mut o = Out::id(0x34);
    o.varint(id as i32).i8(scale).varint(decos.len() as i32);
    for d in &decos {
        o.u8(((d.ty & 15) << 4) | (d.rot as u8 & 15)).i8(d.x).i8(d.z);
    }
    o.u8(w as u8);
    if w > 0 {
        o.u8(h as u8).u8(x0 as u8).u8(z0 as u8);
        let mut bytes = Vec::with_capacity((w * h) as usize);
        for z in 0..h {
            for x in 0..w {
                bytes.push(m.colors[(x0 + x + (z0 + z) * 128) as usize]);
            }
        }
        o.varint(bytes.len() as i32);
        o.0.extend_from_slice(&bytes);
    }
    Some(o)
}

/// aab.a(zx, adm): 자료가 없으면 크기 3 으로 새로 (번호가 바뀜) — 바뀐 번호를 돌려줌
fn ensure(srv: &Server, dir: &Path, stack: &Item, i: usize) -> i16 {
    let (x, z, dim) = (srv.players[i].x, srv.players[i].z, srv.world.dim as i8);
    let _ = (x, z);
    with(dir, |s| {
        if load(s, dir, stack.damage) {
            return stack.damage;
        }
        let id = new_id(s, dir);
        let mut m = MapData::new();
        m.scale = 3;
        // ☃.P().c(), ☃.P().e(): 세계 스폰 x, z
        m.center(srv.level.spawn().0 as f64, srv.level.spawn().2 as f64, 3);
        m.dim = dim;
        m.dirty = true;
        s.maps.insert(id, m);
        id
    })
}

/// 플레이어 틱: wm.k (가방 36 칸 aab.a) → lf.l (40 칸 보내기)
pub fn player_tick(srv: &mut Server, i: usize) {
    if !srv.players[i].joined || srv.players[i].dead {
        return;
    }
    let dir = srv.level.dir.clone();
    let held = srv.players[i].inv.held;
    for k in 0..36 {
        let Some(st) = srv.players[i].inv.main[k].clone() else { continue };
        if st.id != FILLED {
            continue;
        }
        let id = ensure(srv, &dir, &st, i);
        if id != st.damage {
            if let Some(s) = srv.players[i].inv.main[k].as_mut() {
                s.damage = id;
            }
            srv.send_inventory(i);
        }
        let st = srv.players[i].inv.main[k].clone().unwrap();
        let mut m = with(&dir, |s| s.maps.remove(&id)).unwrap();
        update_decos(srv, &mut m, i, &st, None);
        if k == held {
            let (eid, x, z) = (srv.players[i].eid, srv.players[i].x, srv.players[i].z);
            draw(srv, &mut m, eid, x, z);
        }
        with(&dir, |s| s.maps.insert(id, m));
    }
    let eid = srv.players[i].eid;
    let slots: Vec<Item> = srv.players[i].inv.main.iter().chain(srv.players[i].inv.armor.iter()).flatten().filter(|s| s.id == FILLED).cloned().collect();
    for st in slots {
        let pkt = with(&dir, |s| {
            let m = s.maps.get_mut(&st.damage)?;
            packet(m, eid, st.damage)
        });
        if let Some(o) = pkt {
            srv.players[i].conn.send(o);
        }
    }
}

/// lh.a (10 틱마다): 액자 속 지도 → 그 세계 플레이어마다 표시·보내기
pub fn frames_tick(srv: &mut Server) {
    if srv.tick % 10 != 0 {
        return;
    }
    let frames: Vec<(i32, (i32, i32, i32), u8, Item)> = crate::hanging::with(|s| {
        s.list
            .iter()
            .filter_map(|h| match &h.kind {
                crate::hanging::HKind::Frame { item: Some(it), .. } if it.id == FILLED && !h.removed => Some((h.eid, h.pos, h.facing, it.clone())),
                _ => None,
            })
            .collect()
    });
    let dir = srv.level.dir.clone();
    for (feid, pos, facing, st) in frames {
        for i in 0..srv.players.len() {
            if !srv.players[i].joined {
                continue;
            }
            let Some(mut m) = with(&dir, |s| if load(s, &dir, st.damage) { s.maps.remove(&st.damage) } else { None }) else { continue };
            update_decos(srv, &mut m, i, &st, Some((feid, pos, facing)));
            let eid = srv.players[i].eid;
            let pkt = packet(&mut m, eid, st.damage);
            with(&dir, |s| s.maps.insert(st.damage, m));
            if let Some(o) = pkt {
                srv.players[i].conn.send(o);
            }
        }
    }
}

/// uo.b(zx): 액자에서 빠진 지도의 "frame-<eid>" 표시를 지움
pub fn frame_removed(srv: &Server, it: &Item, frame: i32) {
    if it.id != FILLED {
        return;
    }
    let dir = srv.level.dir.clone();
    with(&dir, |s| {
        if load(s, &dir, it.damage) {
            if let Some(m) = s.maps.get_mut(&it.damage) {
                m.remove_deco(&format!("frame-{frame}"));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_colors_table_and_center() {
        assert_eq!(color_of(0), 0);
        assert_eq!(color_of(2 << 4), 1, "잔디");
        assert_eq!(color_of(9 << 4), 12, "물");
        assert_eq!(color_of(35 << 4 | 14), 28, "빨강 양털");
        let mut m = MapData::new();
        m.center(10.0, -10.0, 0);
        assert_eq!((m.x_center, m.z_center), (0, 0));
        m.center(70.0, 0.0, 0);
        assert_eq!(m.x_center, 128);
        m.center(0.0, 0.0, 3);
        assert_eq!((m.x_center, m.z_center), (448, 448));
    }

    #[test]
    fn decoration_bytes_and_off_map() {
        let mut m = MapData::new();
        m.add_deco(0, 0, "p", 10.0, -20.0, 90.0);
        assert_eq!(m.decos[0].1, Deco { ty: 0, x: 20, z: -39, rot: 4 }, "x = (byte)(10·2+0.5), rot = (90+8)·16/360");
        m.add_deco(0, 0, "p", 200.0, 0.0, 0.0);
        assert_eq!(m.decos[0].1, Deco { ty: 6, x: 127, z: 0, rot: 0 }, "지도 밖 → 6, 오른쪽 끝");
        m.add_deco(0, 0, "p", 400.0, 0.0, 0.0);
        assert!(m.decos.is_empty(), "320 넘으면 지움");
    }

    #[test]
    fn empty_map_draws_flat_world_and_sends_packet() {
        let mut s = crate::randtick::tests::overworld("map-draw");
        let rx = crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5);
        s.players[0].mode = 0;
        s.players[0].inv.held = 0;
        s.players[0].inv.main[0] = Some(Item::new(EMPTY, 1, 0));
        use_empty(&mut s, 0);
        let st = s.players[0].inv.main[0].clone().unwrap();
        assert_eq!((st.id, st.damage), (FILLED, 0), "첫 번호 0");
        for _ in 0..20 {
            player_tick(&mut s, 0);
        }
        let dir = s.level.dir.clone();
        let m = get(&dir, 0).unwrap();
        // 평지 (풀 덮인 땅): 가운데 근처 칸은 잔디 색(1) × 4 + 그늘
        let c = m.colors[64 + 64 * 128];
        assert_eq!(c / 4, 1, "잔디 색: {c}");
        assert!(m.decos.iter().any(|(n, d)| n == &s.players[0].name && d.ty == 0));
        let mut got = false;
        while let Ok(msg) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = msg {
                if b.first() == Some(&0x34) {
                    got = true;
                }
            }
        }
        assert!(got, "S34 지도 보냄");
        save(&dir);
        assert!(dir.join("data/map_0.dat").exists() && dir.join("data/idcounts.dat").exists());
    }
}

/// aab.d(zx, adm, wn) onCreated: map_is_scaling 이면 새 번호에 크기 +1(최대 4), 옛 가운데 기준 격자, 차원 그대로.
/// 돌려주는 값 = 새 번호 (만들 때 바뀐 아이템의 damage)
pub fn on_created(srv: &Server, it: &Item) -> Option<i16> {
    if it.id != FILLED || !it.tag.as_ref().is_some_and(|t| t.boolean("map_is_scaling")) {
        return None;
    }
    let dir = srv.level.dir.clone();
    let (sx, sz) = (srv.level.spawn().0 as f64, srv.level.spawn().2 as f64);
    let dim = srv.world.dim as i8;
    Some(with(&dir, |s| {
        // zy.bd.a(zx, adm): 없으면 크기 3 으로 만든 뒤
        let old = if load(s, &dir, it.damage) {
            s.maps[&it.damage].clone()
        } else {
            let id = new_id(s, &dir);
            let mut m = MapData::new();
            m.scale = 3;
            m.center(sx, sz, 3);
            m.dim = dim;
            m.dirty = true;
            s.maps.insert(id, m.clone());
            m
        };
        let id = new_id(s, &dir);
        let mut m = MapData::new();
        m.scale = (old.scale + 1).min(4);
        m.center(old.x_center as f64, old.z_center as f64, m.scale as i32);
        m.dim = old.dim;
        m.dirty = true;
        s.maps.insert(id, m);
        id
    }))
}

/// ---- fix12s-mob ---- 1.12 탐험 지도 (ady.h): aiw.a(amu, x, z, 크기 2, 추적, 무제한) 새 지도 + bev.a(aip, et, "+", 종류) Decorations 한 줄
/// (+ 종류 c() 면 display.MapColor) + f("filled_map.<이름>") 번역 이름. `ty` = beu.a 번호 (8 대저택 · 9 해양 기념물), `color` = beu.a.d().
/// 미확인: aiw.a(amu, aip) 의 생물군계 미리 그리기(renderBiomePreviewMap) 는 안 한다 — 지도 칸은 들고 다니며 그릴 때 채워진다
pub fn explorer(srv: &Server, x: i32, z: i32, ty: u8, color: i32, name: &str) -> Item {
    let dir = srv.level.dir.clone();
    let dim = srv.world.dim as i8;
    let id = with(&dir, |s| {
        let id = new_id(s, &dir);
        let mut m = MapData::new();
        m.scale = 2;
        m.center(x as f64, z as f64, 2);
        m.dim = dim;
        m.dirty = true;
        s.maps.insert(id, m);
        id
    });
    let mut it = Item::new(FILLED, 1, id);
    let mut t = Compound::new();
    let mut d = Compound::new();
    d.set("type", Tag::Byte(ty as i8));
    d.set("id", Tag::Str("+".into()));
    d.set("x", Tag::Double(x as f64));
    d.set("z", Tag::Double(z as f64));
    d.set("rot", Tag::Double(180.0));
    t.set("Decorations", Tag::List(10, vec![Tag::Compound(d)]));
    let mut disp = Compound::new();
    disp.set("MapColor", Tag::Int(color));
    // aip.f(String) setTranslatableName: display.LocName
    disp.set("LocName", Tag::Str(format!("filled_map.{}", name.to_ascii_lowercase())));
    t.set("display", Tag::Compound(disp));
    it.tag = Some(t);
    it
}

#[cfg(test)]
mod scale_tests {
    use super::*;

    #[test]
    fn extending_map_makes_new_id_with_bigger_scale() {
        let mut s = crate::randtick::tests::overworld("map-scale");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 300.0, 4.0, 0.5));
        s.players[0].inv.held = 0;
        s.players[0].inv.main[0] = Some(Item::new(EMPTY, 1, 0));
        use_empty(&mut s, 0);
        let mut it = s.players[0].inv.main[0].clone().unwrap();
        let mut t = Compound::new();
        t.set("map_is_scaling", Tag::Byte(1));
        it.tag = Some(t);
        let id = on_created(&s, &it).unwrap();
        assert_eq!(id, 1);
        let dir = s.level.dir.clone();
        let (a, b) = (get(&dir, 0).unwrap(), get(&dir, 1).unwrap());
        // 크기 0: floor((300+64)/128)=2 → 2·128+64−64 = 256
        assert_eq!((a.scale, a.x_center), (0, 256));
        // 크기 1: 256 칸 격자, 옛 가운데 256 → floor((256+64)/256)=1 → 256+128−64 = 320
        assert_eq!((b.scale, b.x_center, b.z_center), (1, 320, 64));
        assert!(on_created(&s, &Item::new(FILLED, 1, 0)).is_none(), "표시 없으면 아님");
    }
}
