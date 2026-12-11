//! 접속한 플레이어 (정품 lf EntityPlayerMP + wn EntityPlayer + pr EntityLivingBase 의 서버 쪽 상태) 와 저장 NBT.

use crate::conn::Conn;
use crate::inventory::{DragState, Inventory};
use crate::nbt::{Compound, Tag};
use std::collections::HashSet;

pub struct Player {
    pub eid: i32,
    pub name: String,
    pub uuid: u128,
    /// 프로필 속성 (online-mode textures 값·서명) — rs-online
    pub properties: Vec<crate::online::Property>,
    pub conn: Conn,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    /// 0 서바이벌 1 크리에이티브 2 모험 3 관전
    pub mode: i32,
    pub flying: bool,
    pub inv: Inventory,
    pub drag: DragState,
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    /// zr FoodStats.d foodTimer
    pub food_timer: i32,
    pub fall: f32,
    pub xp_level: i32,
    pub xp_bar: f32,
    pub xp_total: i32,
    pub dead: bool,
    /// pr.ax hurtResistantTime (무적 틱)
    pub hurt_time: i32,
    pub last_damage: f32,
    pub sneaking: bool,
    pub sprinting: bool,
    pub view: i32,
    /// lh: DataWatcher 10 — 스킨 겉 레이어 (C15 마지막 바이트, wn.a(10, (byte)0))
    pub skin_parts: u8,
    /// pk.Y inWater — 지난 이동 패킷의 W() handleWaterMovement 결과 (player_phys). wn.f 치명 조건 !V()
    pub in_water: bool,
    /// 서버 쪽 속도 (pk.v·w·x) — player_phys 가 이동 패킷마다 갱신, 넉백이 절반을 쓴다
    pub vel: crate::mob::phys::DVec3,
    /// 남들에게 마지막으로 보낸 장비 (S04 0 손·1 발·2 다리·3 몸·4 머리) — ma EntityTrackerEntry 비교용
    pub sent_equip: [Option<crate::proto::Item>; 5],
    /// ---- s1122 ---- 남들에게 마지막으로 보낸 보조손 (1.12.2 만, S04 칸 -1)
    pub sent_offhand: Option<crate::proto::Item>,
    /// player_env::sync_meta 가 마지막으로 보낸 DataWatcher 0(플래그)·1(숨)
    /// + DW7 물약 색·DW8 은은함 (pr.B)
    pub sent_meta: Option<(i8, i16, i32, bool)>,
    /// 클라가 가진 청크
    pub sent: HashSet<(i32, i32)>,
    /// S08 을 보내고 아직 확인(같은 위치 C06)이 안 옴 (NetHandlerPlayServer.hasMoved = false)
    pub teleport_pending: Option<(f64, f64, f64)>,
    pub keepalive: Option<(i32, u64)>,
    /// ---- s1165b ---- 1.16.5 마지막 킵얼라이브 보낸 때 (ms, 0 = 아직)
    pub ka16_ms: i64,
    pub last_recv_tick: u64,
    /// 부수기 시작 (블록 좌표, 틱)
    /// lg ItemInWorldManager 파기 상태 (dig.rs)
    pub dig: crate::dig::Dig,
    /// 마지막으로 보낸 체력/허기 (바뀌면 S06)
    pub sent_health: Option<(f32, i32, f32)>,
    pub spawn_point: Option<(i32, i32, i32)>,
    /// wn.d spawnForced (/spawnpoint 은 참, 침대는 거짓)
    pub spawn_forced: bool,
    /// ---- isrv165 ---- 리스폰 차원 (0 = 겉세계, -1 = 네더 리스폰 정박기, 1 = 엔드)
    pub spawn_dim: i32,
    /// wn.bw sleeping · wn.b sleepTimer · wn.bx 누운 침대(playerLocation) — sleep.rs
    pub sleeping: bool,
    /// ---- 1.7.10 ---- 이번 이동 패킷의 stance − minY (v1710::up 이 1.8 본문 뒤에 붙여 준 값). 1.8 은 늘 None
    pub stance17: Option<f64>,
    pub sleep_timer: i32,
    pub bed: Option<(i32, i32, i32)>,
    /// 읽어 온 NBT 의 나머지 (보존)
    pub extra: Compound,
    pub joined: bool,
    /// 먹기 시작 틱 (C08 아이템 사용)
    pub using: Option<u64>,
    pub air: i32,
    pub fire: i32,
    /// ---- sp18 ---- DataWatcher 0 의 불 비트 (pk.K 끝 `this.b(0, this.i > 0)` — K 때 값). 그 뒤 wn.t_ 의 크리에이티브 불 끄기(N())·
    /// pr.K 의 젖음 끄기가 i 를 0 으로 해도 깃발은 다음 K 까지 그대로다
    pub fire_flag: bool,
    /// 타고 있는 엔티티 eid (pr.l ridingEntity) — 말 (rs-dim 6번)
    pub vehicle: Option<i32>,
    /// ---- postfx ---- 관전 중인 엔티티 eid (lf.bU spectatingEntity, S43 Camera)
    pub spectating: Option<i32>,
    /// C0C SteerVehicle 입력 (sideways, forward, jumping)
    pub steer: (f32, f32, bool),
    /// 접속 IP (ban-ip·pardon-ip). 오프라인이면 빈 문자열
    pub ip: String,
    /// 통계·업적 (정품 `stats/<uuid>.json` — nb StatFileWriter). 키는 `stat.*`/`achievement.*`
    pub stats: std::collections::BTreeMap<String, i32>,
    /// mv.e: 아직 S37 로 안 보낸 통계 (정품은 300틱마다, 업적이면 바로)
    pub stat_dirty: std::collections::BTreeSet<String>,
    /// wn.k() 이동 통계용 지난 틱 자리
    pub stat_pos: (f64, f64, f64),
    /// wn.bN()/m(float) 흡수 체력 (DataWatcher 17, NBT AbsorptionAmount) — 피해는 여기서 먼저 깎인다 (wn.d)
    pub absorption: f32,
    /// player_env::sync_meta 가 마지막으로 보낸 DW17 (새 엔티티는 0 — 클라 기본값과 같아 안 보냄)
    pub sent_absorption: Option<f32>,
    /// lf.a(ip): 체력+흡수 변화 감지 (auu.g health 목표)
    pub last_health_total: f32,
    /// 병렬 청크 생성 요청 목록 — 정품 lf.f 큐와 같은 순서(시야 사각형 거리순, 청크마다 3×3)
    /// docs/lanes/rs-mt.md
    pub req_list: Vec<(i32, i32)>,
    /// req_list 에서 다음에 요청할 자리
    pub req_at: usize,
    /// req_list 를 만든 청크 좌표 (바뀌면 다시 만든다)
    pub req_pos: (i32, i32),
    /// req_list 를 만든 차원 — 차원을 옮기면 같은 청크 좌표라도 다시 만든다
    pub req_dim: i32,
    /// wn.e startMinecartRidingCoordinate (onARail) — 안 타면 None
    pub rail_start: Option<(i32, i32, i32)>,
    /// mr.L exploreAllBiomes 의 nc 진행 (가 본 생물군 이름) — stats json 의 {"value", "progress"}
    pub explored: Vec<String>,
    /// pk.W ticksExisted (lf.l 의 20 틱 주기)
    pub ticks_existed: u64,
    /// ---- fix12s-core ---- pr.bs / vp.ch CombatTracker (S42 전투 사건)
    pub combat: crate::combat_track::Tracker,
    /// ---- fix12s-core ---- vp.bV prevBlockpos (발 칸이 바뀌면 vp.b(et) — 1.12 서리 걷기)
    pub block_pos: (i32, i32, i32),
    /// qi.e dirty 속성 (attr_sync::MAX_HEALTH·MOVE_SPEED) — 새 lf 는 wn.aX 의 movementSpeed 기본값 0.1 설정으로 dirty
    pub attr_dirty: u8,
    /// ---- s1122 ---- 1.12.2 서버일 때만 쓰는 상태 (공격 쿨다운·아이템 쿨다운·속성 동기화)
    pub v12: crate::v1122::combat::PlayerV12,
    /// ---- isrv12 ---- 1.12.2 발전 과제 (np). 1.8.9 서버면 on = false
    pub adv12: crate::v1122::advance::Progress,
    /// ---- isrv12c ---- 1.12.2 조합법 책 (qm). 1.8.9 서버면 on = false
    pub rbook: crate::v1122::recipe::Book,
    /// ---- sp1165b ---- 1.16.5 조합법 책 (adv ServerRecipeBook). 1.16.5 서버가 아니면 on = false
    pub rbook16: crate::v1165::rbook::Book16,
    /// lf.bQ 되살아남·접속 무적 (새 lf 마다 60, lf.t_ 마다 −1). Player::new 는 0 — 접속·리스폰이 60 을 넣는다
    pub spawn_invuln: i32,
    /// lm.g floatingTickCount (allow-flight 꺼짐에서 80 넘으면 킥)
    pub float_ticks: i32,
    /// **isrvsec** lm.l chatSpamThresholdCount (채팅·명령마다 +20, 틱마다 −1, 200 넘으면 op 아니면 disconnect.spam)
    pub chat_spam: i32,
    /// **isrvsec** lm.m itemDropThreshold (크리에이티브 C10 버리기마다 +20, 틱마다 −1, 200 이상이면 안 버림)
    pub drop_spam: i32,
    /// **isrvsec** C15 채팅 표시 (wn.b: 0 보임 · 1 명령만 · 2 숨김) — 숨김이면 lm.a(ie) chat.cannotSend
    pub chat_mode: i8,
    /// **isrvsec** aln.h: 이 사람이 놓아 편집 창(S36)을 연 표지판 (차원, x, y, z). C12 는 이 칸만 받는다
    pub sign_edit: Option<(i32, i32, i32, i32)>,
    /// mods v5 접속 절차 (v5/srv.rs). v5 모드가 없는 서버는 늘 Off
    pub v5: crate::v5::srv::PlayerV5,
    /// ---- isrvscale ---- 정품 lh EntityTrackerEntry (이 플레이어를 남에게 보이기 — ptrack.rs)
    pub trk: crate::ptrack::PTrack,
    /// ---- isrvscale ---- stream_chunks 가 「시야가 다 찼다」고 본 (청크 x, z, 시야, 보낸 수, 차원)
    pub stream_done: Option<(i32, i32, i32, usize, i32)>,
}

impl Player {
    pub fn new(eid: i32, name: String, uuid: u128, conn: Conn) -> Player {
        Player {
            eid,
            name,
            uuid,
            properties: Vec::new(),
            conn,
            x: 0.5,
            y: 64.0,
            z: 0.5,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            mode: 0,
            flying: false,
            inv: Inventory::default(),
            drag: DragState::default(),
            health: 20.0,
            food: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            food_timer: 0,
            fall: 0.0,
            xp_level: 0,
            xp_bar: 0.0,
            xp_total: 0,
            dead: false,
            hurt_time: 0,
            last_damage: 0.0,
            sneaking: false,
            sprinting: false,
            view: 10,
            skin_parts: 0,
            vel: crate::mob::phys::DVec3::ZERO,
            sent_equip: Default::default(),
            sent_offhand: None,
            sent_meta: None,
            sent: HashSet::new(),
            teleport_pending: None,
            keepalive: None,
            ka16_ms: 0,
            last_recv_tick: 0,
            dig: Default::default(),
            sent_health: None,
            spawn_point: None,
            spawn_forced: false,
            spawn_dim: 0,
            sleeping: false,
            stance17: None,
            sleep_timer: 0,
            bed: None,
            extra: Compound::new(),
            joined: false,
            using: None,
            air: 300,
            fire: -20,
            fire_flag: false,
            vehicle: None,
            spectating: None,
            steer: (0.0, 0.0, false),
            ip: String::new(),
            stats: Default::default(),
            stat_dirty: Default::default(),
            stat_pos: (0.5, 64.0, 0.5),
            absorption: 0.0,
            in_water: false,
            sent_absorption: Some(0.0),
            last_health_total: 20.0,
            req_list: Vec::new(),
            req_at: 0,
            req_pos: (i32::MIN, i32::MIN),
            req_dim: i32::MIN,
            rail_start: None,
            explored: Vec::new(),
            ticks_existed: 0,
            combat: Default::default(),
            block_pos: (i32::MIN, i32::MIN, i32::MIN),
            attr_dirty: crate::attr_sync::MOVE_SPEED,
            v12: Default::default(),
            adv12: Default::default(),
            rbook: Default::default(),
            rbook16: Default::default(),
            spawn_invuln: 0,
            float_ticks: 0,
            chat_spam: 0,
            drop_spam: 0,
            chat_mode: 0,
            sign_edit: None,
            v5: Default::default(),
            trk: Default::default(),
            stream_done: None,
        }
    }

    pub fn creative(&self) -> bool {
        self.mode == 1
    }
    pub fn spectator(&self) -> bool {
        self.mode == 3
    }
    /// pr.bu() getMaxHealth: 기본 20 + 체력 신장(21) 4 × (amp + 1)
    pub fn max_health(&self) -> f32 {
        let boost = crate::potion::amplifier(self.eid, 21).map(|amp| 4.0 * (amp + 1) as f32).unwrap_or(0.0);
        (20.0 + boost).max(1.0)
    }
    /// pk.aR() 상자: wn 은 0.6 × 1.8 (웅크려도 1.8 그대로 — 1.8 에는 웅크린 키가 없다). 잠잘 때(wn.a(cj))·죽었을 때(wn.a(ow))는
    /// setSize(0.2, 0.2) 뒤 setPosition 이라 가운데 맞춘 0.2 상자
    pub fn bb(&self) -> crate::mob::phys::Aabb {
        let (w, h) = if self.sleeping || self.dead { (0.2f32 / 2.0, 0.2f32) } else { (0.6f32 / 2.0, 1.8f32) };
        let (w, h) = (w as f64, h as f64);
        crate::mob::phys::Aabb::new(self.x - w, self.y, self.z - w, self.x + w, self.y + h, self.z + w)
    }
    pub fn bb6(&self) -> [f64; 6] {
        let b = self.bb();
        [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z]
    }
    /// wl PlayerCapabilities 의 비행 허용
    pub fn may_fly(&self) -> bool {
        self.mode == 1 || self.mode == 3
    }
    pub fn eye(&self) -> (f64, f64, f64) {
        (self.x, self.y + if self.sneaking { 1.54 } else { 1.62 }, self.z)
    }
    pub fn chunk(&self) -> (i32, i32) {
        ((self.x.floor() as i32) >> 4, (self.z.floor() as i32) >> 4)
    }
    /// S39 플래그: 1 무적 2 나는 중 4 비행 허용 8 즉시 부수기 (wl.a(em))
    pub fn ability_flags(&self) -> i8 {
        let mut f = 0;
        if self.mode == 1 || self.mode == 3 {
            f |= 1 | 4;
        }
        if self.flying || self.mode == 3 {
            f |= 2;
        }
        if self.mode == 1 {
            f |= 8;
        }
        f
    }

    /// lf.a(dn) + wn.a(dn) + pr.a(dn) + pk.f(dn) readFromNBT 의 우리가 쓰는 칸
    pub fn load_nbt(&mut self, c: &Compound, default_mode: i32) {
        let pos = c.list("Pos");
        if pos.len() == 3 {
            self.x = pos[0].float().unwrap_or(0.5);
            self.y = pos[1].float().unwrap_or(64.0);
            self.z = pos[2].float().unwrap_or(0.5);
        }
        let rot = c.list("Rotation");
        if rot.len() == 2 {
            self.yaw = rot[0].float().unwrap_or(0.0) as f32;
            self.pitch = rot[1].float().unwrap_or(0.0) as f32;
        }
        self.on_ground = c.boolean("OnGround");
        self.fall = c.float("FallDistance") as f32;
        self.health = match c.get("HealF").and_then(Tag::float) {
            Some(h) => h as f32,
            None => c.opt_int("Health").map(|h| h as f32).unwrap_or(20.0),
        };
        if c.has("foodLevel") {
            self.food = c.int("foodLevel") as i32;
            self.saturation = c.float("foodSaturationLevel") as f32;
            self.exhaustion = c.float("foodExhaustionLevel") as f32;
            self.food_timer = c.int("foodTickTimer") as i32;
        }
        self.inv.from_nbt(c.list("Inventory"));
        self.inv.held = (c.int("SelectedItemSlot").clamp(0, 8)) as usize;
        self.mode = c.opt_int("playerGameType").map(|m| m as i32).unwrap_or(default_mode);
        if let Some(a) = c.compound("abilities") {
            self.flying = a.boolean("flying") && self.may_fly();
        }
        self.xp_level = c.int("XpLevel") as i32;
        self.xp_bar = c.float("XpP") as f32;
        self.xp_total = c.int("XpTotal") as i32;
        self.air = c.opt_int("Air").map(|a| a as i32).unwrap_or(300);
        self.fire = c.opt_int("Fire").map(|a| a as i32).unwrap_or(-20);
        if c.has("SpawnX") && c.has("SpawnY") && c.has("SpawnZ") {
            self.spawn_point = Some((c.int("SpawnX") as i32, c.int("SpawnY") as i32, c.int("SpawnZ") as i32));
            self.spawn_forced = c.boolean("SpawnForced");
            self.spawn_dim = match c.str("SpawnDimension") {
                "minecraft:the_nether" | "the_nether" => -1,
                "minecraft:the_end" | "the_end" => 1,
                _ => 0,
            };
        }
        // wn.a(dn): Sleeping 이면 그 자리에서 곧 깨운다 (a(true, true, false)) — 침대 밖으로 나온 상태로 읽는다
        self.sleep_timer = c.opt_int("SleepTimer").map(|v| v as i32).unwrap_or(0);
        // pr.a(dn) 351: m(c.h("AbsorptionAmount")) — wn.m 은 0 아래를 0 으로
        self.absorption = (c.float("AbsorptionAmount") as f32).max(0.0);
        self.dead = self.health <= 0.0;
        self.extra = c.clone();
        // ---- itemalias ---- 엔더상자는 열 때까지 NBT 그대로 들고 있으므로(container/mod.rs) 읽는 이 자리에서 옛 이름을 바꾼다
        if let Some(crate::nbt::Tag::List(_, l)) = self.extra.get_mut("EnderItems") {
            for t in l.iter_mut() {
                if let crate::nbt::Tag::Compound(ic) = t {
                    crate::v5::item::alias_nbt(ic);
                }
            }
        }
    }

    /// 저장 NBT (모르는 칸은 읽은 그대로 두고 덮어쓴다)
    pub fn save_nbt(&self, dim: i32) -> Compound {
        let mut c = self.extra.clone();
        // ---- isrv12c ---- oq.b(fy): recipeBook (qm.c())
        if self.rbook.on {
            c.set("recipeBook", Tag::Compound(self.rbook.to_nbt()));
        }
        // ---- sp1165b ---- aah.b(md): recipeBook (adv.b())
        if self.rbook16.on {
            c.set("recipeBook", Tag::Compound(self.rbook16.to_nbt()));
        }
        c.set("Pos", Tag::doubles(&[self.x, self.y, self.z]));
        if !c.has("Motion") {
            c.set("Motion", Tag::doubles(&[0.0, 0.0, 0.0]));
        }
        c.set("Rotation", Tag::floats(&[self.yaw, self.pitch]));
        c.set("FallDistance", Tag::Float(self.fall));
        c.set("Fire", Tag::Short(self.fire as i16));
        c.set("Air", Tag::Short(self.air as i16));
        c.set("OnGround", Tag::Byte(self.on_ground as i8));
        c.set("Dimension", Tag::Int(dim));
        c.set("UUIDMost", Tag::Long((self.uuid >> 64) as i64));
        c.set("UUIDLeast", Tag::Long(self.uuid as i64));
        c.set("HealF", Tag::Float(self.health));
        // pr.b(dn) 322
        c.set("AbsorptionAmount", Tag::Float(self.absorption));
        c.set("Health", Tag::Short(self.health.ceil() as i16));
        c.set("Inventory", self.inv.to_nbt());
        c.set("SelectedItemSlot", Tag::Int(self.inv.held as i32));
        c.set("XpLevel", Tag::Int(self.xp_level));
        c.set("XpP", Tag::Float(self.xp_bar));
        c.set("XpTotal", Tag::Int(self.xp_total));
        c.set("foodLevel", Tag::Int(self.food));
        c.set("foodTickTimer", Tag::Int(self.food_timer));
        c.set("foodSaturationLevel", Tag::Float(self.saturation));
        c.set("foodExhaustionLevel", Tag::Float(self.exhaustion));
        c.set("playerGameType", Tag::Int(self.mode));
        if let Some((x, y, z)) = self.spawn_point {
            c.set("SpawnX", Tag::Int(x));
            c.set("SpawnY", Tag::Int(y));
            c.set("SpawnZ", Tag::Int(z));
            c.set("SpawnForced", Tag::Byte(self.spawn_forced as i8));
            if self.spawn_dim != 0 {
                let dname = match self.spawn_dim {
                    -1 => "minecraft:the_nether",
                    1 => "minecraft:the_end",
                    _ => "minecraft:overworld",
                };
                c.set("SpawnDimension", Tag::Str(dname.into()));
            }
        }
        c.set("Sleeping", Tag::Byte(self.sleeping as i8));
        c.set("SleepTimer", Tag::Short(self.sleep_timer as i16));
        let mut a = c.compound("abilities").cloned().unwrap_or_default();
        a.set("invulnerable", Tag::Byte((self.mode == 1 || self.mode == 3) as i8));
        a.set("flying", Tag::Byte(self.flying as i8));
        a.set("mayfly", Tag::Byte(self.may_fly() as i8));
        a.set("instabuild", Tag::Byte((self.mode == 1) as i8));
        a.set("mayBuild", Tag::Byte((self.mode != 2 && self.mode != 3) as i8));
        if !a.has("flySpeed") {
            a.set("flySpeed", Tag::Float(0.05));
            a.set("walkSpeed", Tag::Float(0.1));
        }
        c.set("abilities", Tag::Compound(a));
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nbt_roundtrip_keeps_unknown() {
        let (conn, _rx) = Conn::test();
        let mut p = Player::new(1, "a".into(), 5, conn);
        let mut c = Compound::new();
        c.set("Pos", Tag::doubles(&[1.0, 70.5, -3.25]));
        c.set("HealF", Tag::Float(7.5));
        c.set("Custom", Tag::Int(4));
        c.set("playerGameType", Tag::Int(1));
        p.load_nbt(&c, 0);
        assert_eq!((p.x, p.y, p.z, p.health, p.mode), (1.0, 70.5, -3.25, 7.5, 1));
        let out = p.save_nbt(0);
        assert_eq!(out.int("Custom"), 4);
        assert_eq!(out.int("Health"), 8);
    }
}

#[cfg(test)]
mod bb_tests {
    /// wn.a(cj) 잠자기·wn.a(ow) 죽음: setSize(0.2, 0.2) — 가운데 맞춘 0.2 상자. 웅크려도 1.8 (1.8 엔 웅크린 키 없음)
    #[test]
    fn sleeping_and_dead_player_box_is_0_2() {
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = super::Player::new(1, "p".into(), 1, conn);
        p.x = 10.5;
        p.y = 64.0;
        p.z = -3.5;
        p.sneaking = true;
        let b = p.bb();
        assert_eq!(b.max.y - b.min.y, 1.8f32 as f64);
        assert_eq!(b.max.x - b.min.x, 2.0 * (0.6f32 / 2.0) as f64);
        p.sleeping = true;
        let b = p.bb();
        assert!((b.max.y - b.min.y - 0.2f32 as f64).abs() < 1e-12);
        assert!((b.min.x - (10.5 - 0.1f32 as f64)).abs() < 1e-12 && (b.max.z - (-3.5 + 0.1f32 as f64)).abs() < 1e-12);
        p.sleeping = false;
        p.dead = true;
        assert!((p.bb().max.y - 64.0 - 0.2f32 as f64).abs() < 1e-12);
    }
}
