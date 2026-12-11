//! 몹 저장/불러오기: 청크 `Entities` 목록 (정품 pk.e/f writeToNBT/readFromNBT, pr.b/a, ps.b/a, ph, tm, 몹별 b/a).
//!
//! - 청크가 메모리에 올라오면 (`ingest`) 아는 몹 id 만 꺼내 목록에 넣고 나머지 엔티티(아이템 액자·말·광산 수레 …)는 그대로 남긴다.
//! - 읽은 NBT 를 통째로 `nbt_extra` 에 들고 있다가 쓸 때 아는 칸만 덮어쓴다 → Attributes·ActiveEffects·Leash 같은 모르는 칸이 사라지지 않는다.
//! - 저장 직전 (`store_all`) 몹을 지금 있는 청크의 Entities 에 다시 넣고, 저장이 끝나면 (`after_store`) 다시 뺀다.

use super::{Animal, Extra, Kind, Mob, SkeletonKind, ZombieKind};
use crate::nbt::{Compound, Tag};
use crate::proto::Item;
use crate::server::Server;

fn list_of(t: &Compound, k: &str) -> Vec<f64> {
    t.list(k).iter().map(|v| v.float().unwrap_or(0.0)).collect()
}

/// 정품 저장 NBT → 새 몹 (모르는 id 면 None)
pub fn read(t: &Compound, seed: i64) -> Option<Mob> {
    // ---- mods v5 5단계 ---- 모드 몹 태그 (모드가 없으면 None — 태그는 부른 쪽에 남는다)
    if t.str("id") == crate::v5::ent::SAVE_ID {
        return crate::v5::ent::read(t, seed);
    }
    let kind = Kind::from_save_id(t.str("id"))?;
    let pos = list_of(t, "Pos");
    if pos.len() != 3 {
        return None;
    }
    let mut m = Mob::new(kind, pos[0], pos[1], pos[2], seed);
    read_into(&mut m, t);
    Some(m)
}

/// 정품 pk.f(dn) readEntityFromNBT — **이미 있는 몹**의 NBT 칸만 다시 읽는다.
/// 정품도 /entitydata 에서 readFromNBT 만 부르므로 AI 작업·대상·길·추적 같은
/// 비NBT 상태는 그대로 남는다. id 는 무시한다 (정품도 객체 종류를 바꾸지 않는다).
pub fn read_into(m: &mut Mob, t: &Compound) {
    let kind = m.kind;
    let pos = list_of(t, "Pos");
    if pos.len() != 3 {
        return;
    }
    // pk.f(dn)
    let mot = list_of(t, "Motion");
    if mot.len() == 3 {
        let c = |v: f64| if v.abs() > 10.0 { 0.0 } else { v };
        m.b.vel = super::DVec3::new(c(mot[0]), c(mot[1]), c(mot[2]));
    }
    let rot = list_of(t, "Rotation");
    let (yaw, pitch) = if rot.len() == 2 { (rot[0] as f32, rot[1] as f32) } else { (0.0, 0.0) };
    m.b.fall_distance = t.float("FallDistance") as f32;
    m.fire = t.int("Fire") as i32;
    if t.has("Air") {
        m.air = t.int("Air") as i32;
    } else if crate::flat::on() {
        // ---- sp1165b ---- 1.16 aqa.f(md) load: j(md.g("Air")) — 칸이 없으면 0 (/summon NBT)
        m.air = 0;
    }
    m.b.on_ground = t.boolean("OnGround");
    if t.has("UUIDMost") {
        m.uuid = ((t.int("UUIDMost") as u64 as u128) << 64) | t.int("UUIDLeast") as u64 as u128;
    }
    m.custom_name = t.str("CustomName").to_string();
    // pr.a(dn)
    let health = if t.has("HealF") {
        t.float("HealF") as f32
    } else {
        match t.get("Health") {
            Some(Tag::Float(f)) => *f,
            Some(v) => v.int().unwrap_or(20) as f32,
            None => m.max_health(),
        }
    };
    m.hurt_time = t.int("HurtTime") as i32;
    m.death_time = t.int("DeathTime") as i32;
    // ps.a(dn)
    m.can_pick_up = t.boolean("CanPickUpLoot");
    m.persistent = t.boolean("PersistenceRequired");
    crate::lead::read(m, t);
    for (k, e) in t.list("Equipment").iter().take(5).enumerate() {
        m.equipment[k] = e.compound().and_then(Item::from_nbt);
    }
    for (k, e) in t.list("DropChances").iter().take(5).enumerate() {
        m.drop_chances[k] = e.float().unwrap_or(0.085) as f32;
    }
    // ---- fix12s-mob ---- 1.12 vq.a(fy): HandItems [주손, 보조손] · ArmorItems [발, 다리, 몸, 머리] (Equipment 가 없을 때 — /summon NBT)
    if crate::ver::current().v19() {
        let hands = t.list("HandItems");
        if !t.has("Equipment") {
            if let Some(e) = hands.first() {
                m.equipment[0] = e.compound().and_then(Item::from_nbt);
            }
            for (k, e) in t.list("ArmorItems").iter().take(4).enumerate() {
                m.equipment[1 + k] = e.compound().and_then(Item::from_nbt);
            }
        }
        m.offhand = hands.get(1).and_then(|e| e.compound()).and_then(Item::from_nbt);
    }
    m.no_ai = t.boolean("NoAI");
    super::effects::load(m, t);
    // 몹별
    match &mut m.x {
        Extra::Zombie { child, kind, profession } => {
            *child = t.boolean("IsBaby");
            // adu.a(fy): Profession (1.12 좀비 주민만)
            *profession = if crate::v1122::item::on() { t.int("Profession") as i32 } else { 0 };
            // 허스크: 1.10 꼴 ZombieType 6 (isrv 세계 저장 — 정품 1.12 는 엔티티 id 가 따로). 1.12.2 서버가 아니면 좀비로
            *kind = if crate::v1122::item::on() && t.int("ZombieType") == 6 {
                ZombieKind::Husk
            } else if t.boolean("IsVillager") {
                ZombieKind::Villager
            } else {
                ZombieKind::Plain
            };
            // we.a(dn): ConversionTime > -1 이면 치료 중
            if t.has("ConversionTime") && t.int("ConversionTime") > -1 {
                m.convert = Some(t.int("ConversionTime") as i32);
            }
        }
        Extra::Skeleton { kind, .. } => {
            // 스트레이: 1.10 꼴 SkeletonType 2. 1.12.2 서버가 아니면 보통 스켈레톤으로
            *kind = match t.int("SkeletonType") {
                1 => SkeletonKind::Wither,
                2 if crate::v1122::item::on() => SkeletonKind::Stray,
                _ => SkeletonKind::Normal,
            };
        }
        Extra::Creeper { powered, fuse, radius, ignited, .. } => {
            *powered = t.boolean("powered");
            if t.has("Fuse") {
                *fuse = t.int("Fuse") as i32;
            }
            if t.has("ExplosionRadius") {
                *radius = t.int("ExplosionRadius") as i32;
            }
            *ignited = t.boolean("ignited");
        }
        Extra::Enderman { carried, .. } => {
            // vo.a(dn): carried 가 문자열이면 이름, 아니면 short id
            let id = match t.get("carried") {
                Some(Tag::Str(s)) => crate::block::item_by_name(s.trim_start_matches("minecraft:")).map(|r| r.block as u16).unwrap_or(0),
                Some(v) => v.int().unwrap_or(0) as u16,
                None => 0,
            };
            *carried = (id << 4) | (t.int("carriedData") as u16 & 15);
        }
        Extra::Animal(a) => {
            a.age = t.int("Age") as i32;
            a.forced_age = t.int("ForcedAge") as i32;
            a.in_love = t.int("InLove") as i32;
            match kind {
                Kind::Pig => a.saddle = t.boolean("Saddle"),
                Kind::Sheep => {
                    a.sheared = t.boolean("Sheared");
                    a.color = (t.int("Color") & 15) as u8;
                }
                Kind::Chicken => {
                    a.jockey = t.boolean("IsChickenJockey");
                    if t.has("EggLayTime") {
                        a.egg_time = t.int("EggLayTime") as i32;
                    }
                }
                Kind::Wolf => {
                    a.angry = t.boolean("Angry");
                    // ua.a(dn): CollarColor 가 있으면 (숫자 태그 99)
                    if t.has("CollarColor") {
                        a.color = (t.int("CollarColor") & 15) as u8;
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
    super::more::read_nbt(t, m);
    super::nether::read_nbt(t, m);
    super::more2::read_nbt(t, m);
    super::guardian::read_nbt(t, m);
    super::wither::read_nbt(t, m);
    super::m12::read_nbt(t, m);
    super::m16::read_nbt(t, m);
    if m.kind == Kind::Villager {
        // wi.a(dn) 끝: j(true) (줍기) + cv()
        super::villager::additional_tasks(m);
    }
    if kind == Kind::Wolf {
        // qa.a(dn): OwnerUUID (문자열) — 옛 Owner (이름) 는 이름→UUID 를 못 해 버린다 (미확인)
        let owner = super::more::parse_uuid(t.str("OwnerUUID"));
        super::more::wolf_loaded(m, owner, t.boolean("Sitting"));
    }
    if kind.slimy() {
        // wb.a(dn): Size+1, 0 아래면 0
        let s = (t.int("Size") as i32).max(0) + 1;
        m.set_slime_size(s);
        if let Extra::Slime { was_on_ground, .. } = &mut m.x {
            *was_on_ground = t.boolean("wasOnGround");
        }
    }
    m.refresh_size();
    // wa.a(dn): 스켈레톤은 읽은 뒤 n() setCombatTask (위더 스켈레톤 = 돌칼 → 근접)
    super::ai::combat_task(m);
    m.place(pos[0], pos[1], pos[2], yaw, pitch);
    m.health = health;
    super::guardian::after_read(m);
    m.nbt_extra = t.clone();
}

/// 몹 → 정품 저장 NBT
pub fn write(m: &Mob) -> Compound {
    let mut t = m.nbt_extra.clone();
    // Riding 은 지금 사슬로만 다시 쓴다 (write_node) — 읽어 둔 옛 태그가 남지 않게
    t.remove("Riding");
    t.set("id", Tag::Str(m.kind.name().into()));
    t.set("Pos", Tag::doubles(&[m.b.pos.x, m.b.pos.y, m.b.pos.z]));
    t.set("Motion", Tag::doubles(&[m.b.vel.x, m.b.vel.y, m.b.vel.z]));
    t.set("Rotation", Tag::floats(&[m.yaw, m.pitch]));
    t.set("FallDistance", Tag::Float(m.b.fall_distance));
    t.set("Fire", Tag::Short(m.fire as i16));
    t.set("Air", Tag::Short(m.air as i16));
    t.set("OnGround", Tag::Byte(m.b.on_ground as i8));
    if !t.has("Dimension") {
        t.set("Dimension", Tag::Int(0));
    }
    if !t.has("Invulnerable") {
        t.set("Invulnerable", Tag::Byte(0));
    }
    if !t.has("PortalCooldown") {
        t.set("PortalCooldown", Tag::Int(0));
    }
    t.set("UUIDMost", Tag::Long((m.uuid >> 64) as u64 as i64));
    t.set("UUIDLeast", Tag::Long(m.uuid as u64 as i64));
    if !m.custom_name.is_empty() {
        t.set("CustomName", Tag::Str(m.custom_name.clone()));
    }
    // pr.b(dn)
    super::effects::store(m, &mut t);
    t.set("HealF", Tag::Float(m.health));
    t.set("Health", Tag::Short(m.health.ceil() as i16));
    t.set("HurtTime", Tag::Short(m.hurt_time as i16));
    t.set("HurtByTimestamp", Tag::Int(m.revenge_timer));
    t.set("DeathTime", Tag::Short(m.death_time as i16));
    if !t.has("AbsorptionAmount") {
        t.set("AbsorptionAmount", Tag::Float(0.0));
    }
    // ps.b(dn)
    t.set("CanPickUpLoot", Tag::Byte(m.can_pick_up as i8));
    t.set("PersistenceRequired", Tag::Byte(m.persistent as i8));
    t.set("Equipment", Tag::List(10, m.equipment.iter().map(|e| Tag::Compound(e.as_ref().map(|i| i.to_nbt(None)).unwrap_or_default())).collect()));
    t.set("DropChances", Tag::List(5, m.drop_chances.iter().map(|&f| Tag::Float(f)).collect()));
    // ---- fix12s-mob ---- 1.12 보조손 (HandItems[1])
    if crate::ver::current().v19() && m.offhand.is_some() {
        let c = |e: &Option<Item>| Tag::Compound(e.as_ref().map(|i| i.to_nbt(None)).unwrap_or_default());
        t.set("HandItems", Tag::List(10, vec![c(&m.equipment[0]), c(&m.offhand)]));
    }
    crate::lead::write(m, &mut t);
    if m.no_ai {
        t.set("NoAI", Tag::Byte(1));
    }
    match &m.x {
        Extra::Zombie { child, kind, profession } => {
            if *kind == ZombieKind::Villager && crate::v1122::item::on() {
                t.set("Profession", Tag::Int(*profession));
            }
            if *kind == ZombieKind::Husk {
                t.set("ZombieType", Tag::Int(6));
            }
            if *child {
                t.set("IsBaby", Tag::Byte(1));
            } else {
                t.remove("IsBaby");
            }
            if *kind == ZombieKind::Villager {
                t.set("IsVillager", Tag::Byte(1));
            }
            t.set("ConversionTime", Tag::Int(m.convert.unwrap_or(-1)));
            t.set("CanBreakDoors", Tag::Byte(0));
        }
        Extra::Skeleton { kind, .. } => t.set("SkeletonType", Tag::Byte(kind.id())),
        Extra::Creeper { powered, fuse, radius, ignited, .. } => {
            if *powered {
                t.set("powered", Tag::Byte(1));
            }
            t.set("Fuse", Tag::Short(*fuse as i16));
            t.set("ExplosionRadius", Tag::Byte(*radius as i8));
            t.set("ignited", Tag::Byte(*ignited as i8));
        }
        Extra::Slime { size, was_on_ground, .. } => {
            t.set("Size", Tag::Int(size - 1));
            t.set("wasOnGround", Tag::Byte(*was_on_ground as i8));
        }
        Extra::Enderman { carried, .. } => {
            t.set("carried", Tag::Short((carried >> 4) as i16));
            t.set("carriedData", Tag::Short((carried & 15) as i16));
        }
        Extra::Animal(a) => {
            write_animal(&mut t, m.kind, a);
            super::more2::write_nbt(m, &mut t);
            super::m12::write_nbt(m, &mut t);
            super::m16::write_nbt(m, &mut t);
        }
        Extra::More(_) => super::more::write_nbt(m, &mut t),
        Extra::Nether(_) => super::nether::write_nbt(m, &mut t),
        Extra::Guardian(_) => super::guardian::write_nbt(m, &mut t),
        Extra::Wither(_) => super::wither::write_nbt(m, &mut t),
        Extra::M12(_) => super::m12::write_nbt(m, &mut t),
        Extra::M16(_) => super::m16::write_nbt(m, &mut t),
        // ---- mods v5 5단계 ---- E 이름 · D 모드 바이트
        Extra::V5(_) => crate::v5::ent::write(m, &mut t),
        _ => {}
    }
    // ---- raid1165 ---- bhc/bdr 습격자 칸
    super::raid::write_nbt(m, &mut t);
    t
}

fn write_animal(t: &mut Compound, kind: Kind, a: &Animal) {
    t.set("Age", Tag::Int(a.age));
    t.set("ForcedAge", Tag::Int(a.forced_age));
    t.set("InLove", Tag::Int(a.in_love));
    match kind {
        Kind::Pig => t.set("Saddle", Tag::Byte(a.saddle as i8)),
        Kind::Sheep => {
            t.set("Sheared", Tag::Byte(a.sheared as i8));
            t.set("Color", Tag::Byte(a.color as i8));
        }
        Kind::Chicken => {
            t.set("IsChickenJockey", Tag::Byte(a.jockey as i8));
            t.set("EggLayTime", Tag::Int(a.egg_time));
        }
        Kind::Wolf => {
            // qa.b: OwnerUUID (없으면 ""), Sitting / ua.b: Angry, CollarColor
            t.set("OwnerUUID", Tag::Str(a.owner.map(super::more::uuid_str).unwrap_or_default()));
            t.set("Sitting", Tag::Byte(a.sitting as i8));
            t.set("Angry", Tag::Byte(a.angry as i8));
            t.set("CollarColor", Tag::Byte(a.color as i8));
        }
        _ => {}
    }
}

fn entities_mut(c: &mut crate::chunk::Chunk) -> &mut Vec<Tag> {
    if !matches!(c.extra.get("Entities"), Some(Tag::List(..))) {
        c.extra.set("Entities", Tag::List(10, vec![]));
    }
    match c.extra.get_mut("Entities") {
        Some(Tag::List(ty, v)) => {
            *ty = 10;
            v
        }
        _ => unreachable!(),
    }
}

fn is_mob_tag(t: &Tag) -> bool {
    // ---- mods v5 5단계 ---- 모드 엔티티는 그 모드가 살아 있을 때만 (빠지면 청크에 태그 그대로)
    t.compound().is_some_and(|c| Kind::from_save_id(c.str("id")).is_some() || crate::v5::ent::is_live_tag(c))
}

/// 메모리에서 다루는 엔티티 (몹 + 화살 — 화살은 crate::bow)
fn is_live_tag(t: &Tag) -> bool {
    is_mob_tag(t) || crate::bow::is_arrow_tag(t) || crate::vehicle::is_tag(t) || t.compound().is_some_and(|c| crate::hanging::is_save_id(c.str("id")) || crate::armorstand::is_save_id(c.str("id")) || crate::entity::is_save_id(c.str("id")))
}

/// 엔티티 태그 하나 + "Riding" 사슬을 세계에 넣는다. 돌려주는 값은 사슬 끝 eid.
fn load_tree(srv: &mut Server, t: &Compound) -> Option<i32> {
    let mut parent = load_one(srv, t)?;
    let mut child = t.compound("Riding");
    while let Some(c) = child {
        let eid = load_one(srv, c)?;
        // 정품 parent.mountEntity(child): parent 가 child 를 탄다 (몹이 아닌 탄 쪽도 — ride::mount)
        crate::ride::mount(srv, parent, eid);
        parent = eid;
        child = c.compound("Riding");
    }
    Some(parent)
}

/// 태그 하나를 세계에 넣고 eid 를 돌려준다 (몹·수레·보트·화살)
fn load_one(srv: &mut Server, t: &Compound) -> Option<i32> {
    // ---- mods v5 5단계 ----
    if crate::v5::ent::is_live_tag(t) {
        let seed = srv.mobs.rng().next_long();
        let m = crate::v5::ent::read(t, seed)?;
        if srv.mobs.list.iter().any(|o| o.uuid == m.uuid) {
            return None;
        }
        return Some(super::add_loaded(srv, m));
    }
    if Kind::from_save_id(t.str("id")).is_some() {
        let seed = srv.mobs.rng().next_long();
        let m = read(t, seed)?;
        // 이미 같은 UUID 몹이 있으면 (청크를 내렸다 다시 올림 등) 겹치지 않게 건너뛴다
        if srv.mobs.list.iter().any(|o| o.uuid == m.uuid) {
            return None;
        }
        let rd = super::raid::read_nbt(t, &m);
        let eid = super::add_loaded(srv, m);
        if let Some((r, id)) = rd {
            super::raid::attach_loaded(srv, eid, r, id);
        }
        return Some(eid);
    }
    if t.str("id") == "Arrow" {
        crate::bow::load_tag(srv, t);
        return None;
    }
    if crate::armorstand::is_save_id(t.str("id")) {
        return crate::armorstand::load_tag(srv, t);
    }
    // ---- onecmd ---- 떨어지는 블록·아이템 (예전엔 저장도 불러오기도 안 했다)
    if crate::entity::is_save_id(t.str("id")) {
        return crate::entity::load_tag(srv, t);
    }
    if crate::hanging::is_save_id(t.str("id")) {
        return crate::hanging::load_tag(srv, t);
    }
    crate::vehicle::load_tag(srv, t)
}

/// 정품 pk.d(dn) writeToNBTOptional: 이 엔티티를 타는 쪽(riddenByEntity)이 있으면 청크 목록에서 빠진다
fn rider_of(srv: &Server, eid: i32) -> bool {
    crate::ride::is_ridden(srv, eid)
}

/// 정품 pk.e(dn) writeToNBT: 이 엔티티가 타는 탈것을 "Riding" 에 넣는다 (사슬 끝까지 — ride::node)
pub fn write_node(srv: &Server, m: &Mob) -> Compound {
    let mut t = write(m);
    if let Some(v) = m.riding {
        if let Some(vt) = crate::ride::node(srv, v) {
            t.set("Riding", Tag::Compound(vt));
        }
    }
    t
}

/// eid 의 엔티티 NBT (Riding 사슬 포함). 없으면 None
pub fn node_for(srv: &Server, eid: i32) -> Option<Compound> {
    crate::ride::node(srv, eid)
}

/// 새로 올라온 청크에서 몹을 꺼낸다. 막 만든 청크 (Entities 칸이 없음) 는 동물 스폰 후보로 둔다
pub fn ingest(srv: &mut Server) {
    let keys: Vec<(i32, i32)> = srv.world.chunks.keys().filter(|k| !srv.mobs.ingested.contains(k)).copied().collect();
    for k in keys {
        srv.mobs.ingested.insert(k);
        let c = srv.world.chunks.get_mut(&k).unwrap();
        if !c.extra.has("Entities") {
            srv.mobs.fresh.insert(k);
            continue;
        }
        let ents = entities_mut(c);
        let (live, rest): (Vec<Tag>, Vec<Tag>) = std::mem::take(ents).into_iter().partition(is_live_tag);
        *ents = rest;
        // 정품 anj.a: 목록의 각 엔티티를 만든 뒤 "Riding" 사슬을 따라 자식을 만들고
        // 부모가 자식(탈것)을 탄다 (parent.mountEntity(child)).
        for t in live {
            if let Some(c) = t.compound() {
                load_tree(srv, c);
            }
        }
    }
}

/// 저장 직전: 몹을 자기 청크의 Entities 에 넣는다 (그 청크는 바뀜 표시)
pub fn store_all(srv: &mut Server) {
    // 먼저 지난번 넣은 몹 칸을 지운다 (store 를 두 번 불러도 겹치지 않게)
    for k in srv.mobs.ingested.iter() {
        if let Some(c) = srv.world.chunks.get_mut(k) {
            if c.extra.has("Entities") {
                entities_mut(c).retain(|t| !is_live_tag(t));
            }
        }
    }
    for (k, t) in crate::armorstand::saved(srv) {
        if let Some(c) = srv.world.chunks.get_mut(&k) {
            entities_mut(c).push(Tag::Compound(t));
            c.dirty = true;
        }
    }
    for (k, t) in crate::entity::saved(srv) {
        if let Some(c) = srv.world.chunks.get_mut(&k) {
            entities_mut(c).push(Tag::Compound(t));
            c.dirty = true;
        }
    }
    for (k, t) in crate::hanging::saved() {
        if let Some(c) = srv.world.chunks.get_mut(&k) {
            entities_mut(c).push(Tag::Compound(t));
            c.dirty = true;
        }
    }
    for (k, t) in crate::bow::saved() {
        if let Some(c) = srv.world.chunks.get_mut(&k) {
            entities_mut(c).push(Tag::Compound(t));
            c.dirty = true;
        }
    }
    crate::lead::prepare_save(srv);
    // 정품 anj: 청크 목록에는 아무도 안 타는(riddenByEntity 가 없는) 엔티티만 쓴다.
    // 탄 엔티티는 기수 NBT 의 "Riding" 에 들어간다 (write_node).
    let mut out = Vec::new();
    for m in &srv.mobs.list {
        if m.removed || !m.alive() || rider_of(srv, m.eid) {
            continue;
        }
        let k = ((m.b.pos.x.floor() as i32) >> 4, (m.b.pos.z.floor() as i32) >> 4);
        out.push((k, Tag::Compound(write_node(srv, m))));
    }
    for (k, t) in out {
        if let Some(c) = srv.world.chunks.get_mut(&k) {
            entities_mut(c).push(t);
            c.dirty = true;
        }
    }
    crate::vehicle::store_all(srv);
    for k in srv.mobs.ingested.iter() {
        if let Some(c) = srv.world.chunks.get_mut(k) {
            // 몹을 꺼냈던 청크는 몹이 떠났어도 다시 써야 한다
            if c.extra.has("Entities") {
                c.dirty = true;
            }
        }
    }
}

/// 저장이 끝난 뒤 (메모리에 남은 청크): 몹 칸을 다시 빼서 두 군데 있지 않게. 내려간 청크의 몹은 목록에서 뺀다
pub fn after_store(srv: &mut Server) {
    for k in srv.mobs.ingested.clone() {
        match srv.world.chunks.get_mut(&k) {
            Some(c) => {
                if c.extra.has("Entities") {
                    entities_mut(c).retain(|t| !is_live_tag(t));
                }
            }
            None => {
                srv.mobs.ingested.remove(&k);
                srv.mobs.fresh.remove(&k);
            }
        }
    }
    crate::bow::forget_unloaded(srv);
    crate::hanging::forget_unloaded(srv);
    crate::armorstand::forget_unloaded(srv);
    crate::entity::forget_unloaded(srv);
    crate::vehicle::after_store(srv);
    let world = &srv.world;
    let mut gone = Vec::new();
    for m in srv.mobs.list.iter_mut() {
        let k = ((m.b.pos.x.floor() as i32) >> 4, (m.b.pos.z.floor() as i32) >> 4);
        if !world.chunks.contains_key(&k) {
            m.removed = true;
            gone.push(m.eid);
        }
    }
}

pub fn after_unload(srv: &mut Server) {
    after_store(srv);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// /entitydata 는 readFromNBT 만 부른다 (정품 ac.java → pk.f(dn)).
    /// NBT 칸은 다시 읽고, AI 기억(대상·작업·길·추적)은 그대로여야 한다.
    #[test]
    fn read_into_keeps_ai_memory() {
        let mut m = Mob::new(Kind::Zombie, 1.0, 4.0, 1.0, 7);
        m.eid = 42;
        m.uuid = 0x1234;
        m.attack_target = Some(9);
        m.revenge = Some(10);
        m.revenge_timer = 33;
        m.attacking_player = Some(11);
        m.seen = vec![(9, true)];
        m.nav.speed = 1.5;
        m.nav.avoid_sun = true;
        m.tasks.exec = vec![1, 2];
        m.ticks = 123;
        m.entity_age = 456;
        m.riding = Some(77);
        m.custom_name = "old".into();
        m.health = 13.0;

        // 저장 NBT 에 CustomName 을 바꿔 넣고 다시 읽는다 (entitydata 가 하는 일)
        let mut t = write(&m);
        t.set("CustomName", Tag::Str("x".into()));
        read_into(&mut m, &t);

        assert_eq!(m.custom_name, "x");
        assert_eq!(m.health, 13.0);
        // 비NBT 상태는 그대로
        assert_eq!(m.eid, 42);
        assert_eq!(m.uuid, 0x1234);
        assert_eq!(m.attack_target, Some(9));
        assert_eq!(m.revenge, Some(10));
        assert_eq!(m.revenge_timer, 33);
        assert_eq!(m.attacking_player, Some(11));
        assert_eq!(m.seen, vec![(9, true)]);
        assert_eq!(m.nav.speed, 1.5);
        assert!(m.nav.avoid_sun);
        assert_eq!(m.tasks.exec, vec![1, 2]);
        assert_eq!(m.ticks, 123);
        assert_eq!(m.entity_age, 456);
        assert_eq!(m.riding, Some(77));
    }
}
