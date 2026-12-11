//! mods v6 정책 (docs/lanes/mods-v6.md): 기능 그룹 · 접속 정책 `gesshoku:policy` · 정적 심사.
//!
//! 클라(src/mods/policy.rs)와 isrv 가 같이 쓰는 순수 부분 (wasmtime·서명 없음):
//! - **그룹**: wasm import 모듈 이름 → 기능 그룹. 모드는 매니페스트 `mc189-mod` 의 `groups` 에 쓰는 그룹을 적는다.
//!   적지 않은 그룹의 import 는 링크 단계에서 거부한다 ([`check_link`]). `groups` 가 없는 v1~v5 모드는 1~5단계 그룹을
//!   적은 것으로 본다 (그대로 돈다). v6 새 그룹(ui·container·store·gameplay·net)은 꼭 적어야 한다.
//! - **정책**: 서버가 접속 때 S3F `gesshoku:policy` 로 보낸다 ([`Policy::encode`]). 안 보내면 클라는 [`Policy::remote_default`]
//!   (승인 모드만, gameplay 그룹 없음). 싱글(내장 isrv)은 클라가 스스로 [`Policy::allow_all`].
//! - **정적 심사**: [`review`] — 자동 승인 가능(그리기·UI·정보만)인지, 사람이 봐야 하는지 (gameplay·net·caps·입력 import).

use std::collections::HashSet;

/// 기능 그룹 (비트 번호 = 판 안에서 고정. 새 그룹은 끝에만 붙인다)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Group {
    /// `mc` — v1~v3 HUD·채팅·키·읽기·설정·모델·애니(v4-anim 은 `mc` 안)
    Base = 0,
    /// `mc_fx` — v4 이펙트
    Fx = 1,
    /// `mc_render` — v4 후처리·모델 교체·동적 조명 (+ 예약 `mc_draw3`)
    Render = 2,
    /// `mc_caps` — v4 권한 기능 (이동·히트박스·리치, 따로 서명·서버 허락 — mods-v4-caps.md)
    Caps = 3,
    /// `mc_reg`·`mc_block`·`mc_item`·`mc_ent` — v5 콘텐츠 (서버와 등록표를 맞춘다)
    Content = 4,
    /// `mc_srv`·`mc_srv_block`·`mc_srv_item`·`mc_srv_ent` — v5 서버 전용 (클라는 트랩). v6 `mc_srv_data`·`mc_srv_event`·`mc_net`, v7 `mc_srv_body`·`mc_srv_pack`·`mc_srv_anim` 도
    Server = 5,
    /// `mc_ui2` — v6 자유 UI (레인 C)
    Ui = 6,
    /// `mc_container` — v6 컨테이너 GUI (레인 B)
    Container = 7,
    /// `mc_store` — v6 세계별 모드 저장 (레인 B)
    Store = 8,
    /// `mc_input`·`mc_collide` — 플레이에 영향 (입력 넣기·움직이는 충돌). 서버가 명시로 허락할 때만 링크
    Gameplay = 9,
    /// `mc_http` — 바깥 네트워크
    Net = 10,
}

pub const ALL_GROUPS: &[Group] = &[Group::Base, Group::Fx, Group::Render, Group::Caps, Group::Content, Group::Server, Group::Ui, Group::Container, Group::Store, Group::Gameplay, Group::Net];

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Group::Base => "base",
            Group::Fx => "fx",
            Group::Render => "render",
            Group::Caps => "caps",
            Group::Content => "content",
            Group::Server => "server",
            Group::Ui => "ui",
            Group::Container => "container",
            Group::Store => "store",
            Group::Gameplay => "gameplay",
            Group::Net => "net",
        }
    }
    pub fn parse(s: &str) -> Option<Group> {
        ALL_GROUPS.iter().copied().find(|g| g.name() == s)
    }
    pub fn bit(self) -> u32 {
        1 << self as u8
    }
}

/// 그룹 묶음 (비트)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GroupSet(pub u32);

impl GroupSet {
    pub const NONE: GroupSet = GroupSet(0);
    /// 아는 그룹 전부
    pub const ALL: GroupSet = GroupSet((1 << 11) - 1);
    pub fn of(gs: &[Group]) -> GroupSet {
        GroupSet(gs.iter().fold(0, |a, g| a | g.bit()))
    }
    pub fn has(self, g: Group) -> bool {
        self.0 & g.bit() != 0
    }
    pub fn with(self, g: Group) -> GroupSet {
        GroupSet(self.0 | g.bit())
    }
    pub fn without(self, g: Group) -> GroupSet {
        GroupSet(self.0 & !g.bit())
    }
    pub fn subset_of(self, o: GroupSet) -> bool {
        self.0 & !o.0 == 0
    }
    pub fn minus(self, o: GroupSet) -> GroupSet {
        GroupSet(self.0 & !o.0)
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    /// 모르는 비트는 버린다 (새 서버가 보낸 새 그룹)
    pub fn known(self) -> GroupSet {
        GroupSet(self.0 & Self::ALL.0)
    }
    pub fn groups(self) -> Vec<Group> {
        ALL_GROUPS.iter().copied().filter(|g| self.has(*g)).collect()
    }
    pub fn names(self) -> Vec<&'static str> {
        self.groups().into_iter().map(Group::name).collect()
    }
    pub fn label(self) -> String {
        if self.is_empty() { "-".into() } else { self.names().join(",") }
    }
    pub fn from_names<S: AsRef<str>>(names: &[S]) -> Result<GroupSet, String> {
        let mut s = GroupSet::NONE;
        for n in names {
            let n = n.as_ref().trim();
            s = s.with(Group::parse(n).ok_or_else(|| format!("모르는 그룹 `{n}` (아는 것: {})", GroupSet::ALL.label()))?);
        }
        Ok(s)
    }
}

/// import 모듈 → 그룹. (이름, 그룹, 이 판에 구현됐나). **예약만 된 이름도 여기 있다** — 레인이 구현하면 `true` 로
pub const MODULES: &[(&str, Group, bool)] = &[
    ("mc", Group::Base, true),
    ("mc_fx", Group::Fx, true),
    // v4-anim 은 실제로는 `mc` 안(`mc.anim_*`·`actor_*`). isrv 의 CLIENT_MODULES 에 이름만 있어 같은 그룹으로 둔다
    ("mc_anim", Group::Base, true), // ---- animlib ---- 구현 (클라: 정품 몸·몹에 키프레임 클립)
    ("mc_render", Group::Render, true),
    ("mc_caps", Group::Caps, true),
    ("mc_reg", Group::Content, true),
    ("mc_p4", Group::Content, true),
    ("mc_block", Group::Content, true),
    ("mc_item", Group::Content, true),
    ("mc_ent", Group::Content, true),
    ("mc_srv", Group::Server, true),
    ("mc_srv_block", Group::Server, true),
    ("mc_srv_item", Group::Server, true),
    ("mc_srv_ent", Group::Server, true),
    // ---- mods v7 몸 ---- (docs/lanes/mods-v7.md)
    ("mc_srv_body", Group::Server, true),
    ("mc_sound", Group::Fx, true),
    ("mc_srv_pack", Group::Server, true), // ---- rtmpack ---- 서버 팩 읽기 (v7)
    // ---- animlib ---- 서버가 엔티티에 클립 틀기 (docs/lanes/animlib.md)
    ("mc_srv_anim", Group::Server, true),
    // ---- modgroups ---- v6 서버 레인 모듈 (docs/lanes/mods-v6-server.md §7). 묶음표에 없어 「쓰는 것」·자동 승인 판정에서 빠졌었다
    // (`exec`=명령 실행·`op_set`·`explode` 같은 센 함수도 「자동 승인 가능」). 서버 상태 읽기·쓰기·사건 버스·모드 패킷 = server (사람 심사).
    // mc_net 은 클라 쪽 `send` 도 있지만 같은 모드의 서버 짝과만 말하는 길이라 server 에 둔다 (`net` 은 바깥 네트워크 mc_http 자리,
    // LEGACY 밖이라 groups 없는 옛 모드 rtm·srv_showcase 가 링크 거부된다)
    ("mc_srv_data", Group::Server, true),
    ("mc_srv_event", Group::Server, true),
    ("mc_net", Group::Server, true),
    // ---- v6 예약 (레인 B·C·이후 단계) ----
    ("mc_ui2", Group::Ui, false),
    ("mc_container", Group::Container, false),
    ("mc_store", Group::Store, false),
    // ---- brmod ---- mc_input: 클라에 일반 입력 원시 기능 (키·단추·시선·핫바·상태, src/mods/input.rs). isrv 에는 없다
    ("mc_input", Group::Gameplay, true),
    ("mc_collide", Group::Gameplay, false),
    ("mc_draw3", Group::Render, true), // ---- mods v7b ---- 구현 (docs/lanes/mods-v7-render.md)
    ("mc_http", Group::Net, false),
];

/// 이 import 모듈의 그룹 (모르는 모듈이면 None — 링커가 「호스트에 없다」로 거부한다)
pub fn group_of(module: &str) -> Option<Group> {
    MODULES.iter().find(|(m, _, _)| *m == module).map(|(_, g, _)| *g)
}

/// `groups` 를 적지 않은 v1~v5 모드가 쓸 수 있는 그룹 (1~5단계 모듈 전부)
pub const LEGACY: GroupSet = GroupSet((1 << Group::Base as u8) | (1 << Group::Fx as u8) | (1 << Group::Render as u8) | (1 << Group::Caps as u8) | (1 << Group::Content as u8) | (1 << Group::Server as u8));

/// 사람 심사 없이 자동 승인될 수 있는 그룹 (그리기·UI·정보·저장)
pub const AUTO_GROUPS: GroupSet = GroupSet((1 << Group::Base as u8) | (1 << Group::Fx as u8) | (1 << Group::Render as u8) | (1 << Group::Ui as u8) | (1 << Group::Store as u8));

/// 서버가 정책을 안 보냈을 때 링크해도 되는 그룹 (gameplay 만 뺀다 — 「서버가 명시로 허락할 때만」)
pub const DEFAULT_REMOTE_GROUPS: GroupSet = GroupSet(GroupSet::ALL.0 & !(1 << Group::Gameplay as u8));

/// `mc` 안에서 입력·송신에 닿는 import (그룹은 base 지만 자동 승인에서 뺀다 — 사람 심사)
pub const INPUT_FLAGGED: &[&str] = &["chat_send", "channel_send", "action", "set_hold", "freelook", /* ---- engcli ---- 내 달리기 끄기 (set_hold 와 같은 입력) */ "stop_sprint", /* ---- eng3 ---- 내 몸 자리 (서버 허락 안) */ "pos_set", /* ---- eng4 ---- 휠을 핫바에서 빼앗기 */ "wheel_grab"];

/// 매니페스트 JSON(`mc189-mod`)의 `groups`. 없으면 None (= v1~v5 방식), 있으면 이름 검사
pub fn manifest_groups(body: &[u8]) -> Result<Option<GroupSet>, String> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|e| format!("`mc189-mod` JSON 오류: {e}"))?;
    match v.get("groups") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Array(a)) => {
            let names: Vec<&str> = a.iter().map(|x| x.as_str().ok_or("`groups` 는 문자열 배열이어야 한다")).collect::<Result<_, _>>()?;
            GroupSet::from_names(&names).map(Some)
        }
        Some(_) => Err("`groups` 는 문자열 배열이어야 한다".into()),
    }
}

/// wasm 파일에서 바로 (커스텀 섹션이 없으면 None)
pub fn wasm_groups(wasm: &[u8]) -> Result<Option<GroupSet>, String> {
    match super::v5::custom_section(wasm, super::v5::SECTION)? {
        Some(b) => manifest_groups(b),
        None => Ok(None),
    }
}

/// 이 import 들이 쓰는 그룹 (모르는 모듈은 뺀다)
pub fn used_groups<'a>(imports: impl Iterator<Item = (&'a str, &'a str)>) -> GroupSet {
    imports.filter_map(|(m, _)| group_of(m)).fold(GroupSet::NONE, |s, g| s.with(g))
}

/// 링크 단계 판정 (인스턴스 전). 선언 밖 그룹의 import 가 하나라도 있으면 Err → 모드를 올리지 않는다. Ok = 쓰는 그룹
pub fn check_link<'a>(imports: impl Iterator<Item = (&'a str, &'a str)>, declared: Option<GroupSet>) -> Result<GroupSet, String> {
    let mut used = GroupSet::NONE;
    for (m, n) in imports {
        let Some(g) = group_of(m) else { continue };
        used = used.with(g);
        match declared {
            Some(d) if !d.has(g) => {
                return Err(format!("`{m}.{n}` 은 그룹 `{}` 인데 매니페스트 `groups` 에 없다 — 링크하지 않는다 (적은 것: {})", g.name(), d.label()));
            }
            None if !LEGACY.has(g) => {
                return Err(format!("`{m}.{n}` 은 v6 그룹 `{}` — 매니페스트 `mc189-mod` 에 `\"groups\": [..., \"{}\"]` 를 적어야 링크한다", g.name(), g.name()));
            }
            _ => {}
        }
    }
    Ok(used)
}

/// 정적 심사 결과 (月蝕 업로드 때 자동으로 돌리는 것과 같다)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    /// 쓰는 그룹
    pub used: GroupSet,
    /// 선언한 그룹 (없으면 v1~v5 방식)
    pub declared: Option<GroupSet>,
    /// 사람이 봐야 하는 까닭 (비면 자동 승인 가능)
    pub flags: Vec<String>,
}

impl Review {
    pub fn auto(&self) -> bool {
        self.flags.is_empty()
    }
}

/// 자동 승인 판정: 링크 판정(선언) 통과 + 쓰는 그룹이 [`AUTO_GROUPS`] 안 + `mc` 의 입력·송신 import 없음.
/// 선언이 틀린 모드는 Err (올라가지도 않는다)
pub fn review<'a>(imports: impl Iterator<Item = (&'a str, &'a str)> + Clone, declared: Option<GroupSet>) -> Result<Review, String> {
    let used = check_link(imports.clone(), declared)?;
    let mut flags = Vec::new();
    for g in used.minus(AUTO_GROUPS).groups() {
        flags.push(format!("그룹 `{}`", g.name()));
    }
    let mut seen = HashSet::new();
    for (m, n) in imports {
        if m == "mc" && INPUT_FLAGGED.contains(&n) && seen.insert(n) {
            flags.push(format!("입력·송신 import `mc.{n}`"));
        }
    }
    Ok(Review { used, declared, flags })
}

// ------------------------------------------------------------------ 바이트만으로 심사 (月蝕 운영 서버 제출 심사, wasmtime 없음)

/// wasm 바이트에서 import (모듈, 이름) 목록 — 섹션 2 를 직접 읽는다 (wasmtime 없이, 운영 서버 제출 심사용).
/// 클라는 wasmtime 으로 같은 목록을 뽑는다 (`policy::review_bytes`). 둘이 다르면 승인 항목의 그룹이 클라 판정과 어긋나
/// 「승인 안 된 그룹을 쓴다」로 **닫힌 쪽으로** 실패한다. 모르는 import 종류·깨진 바이트는 Err
pub fn wasm_imports(wasm: &[u8]) -> Result<Vec<(String, String)>, String> {
    use super::v5::{leb_u32, sections};
    fn name(b: &[u8], p: &mut usize) -> Result<String, String> {
        let n = leb_u32(b, p).ok_or("import 이름이 깨졌다")? as usize;
        let e = p.checked_add(n).filter(|&e| e <= b.len()).ok_or("import 이름이 깨졌다")?;
        let s = std::str::from_utf8(&b[*p..e]).map_err(|_| "import 이름이 UTF-8 이 아니다")?.to_string();
        *p = e;
        Ok(s)
    }
    fn byte(b: &[u8], p: &mut usize) -> Result<u8, String> {
        let v = *b.get(*p).ok_or("import 섹션이 짧다")?;
        *p += 1;
        Ok(v)
    }
    fn leb64(b: &[u8], p: &mut usize) -> Result<(), String> {
        for _ in 0..10 {
            if byte(b, p)? & 0x80 == 0 {
                return Ok(());
            }
        }
        Err("import 섹션 수가 깨졌다".into())
    }
    fn limits(b: &[u8], p: &mut usize) -> Result<(), String> {
        let f = byte(b, p)?;
        if f > 0x07 {
            return Err(format!("모르는 limits 표시 {f:#x}"));
        }
        leb64(b, p)?;
        if f & 1 != 0 {
            leb64(b, p)?;
        }
        Ok(())
    }
    let mut out = Vec::new();
    let mut seen = false;
    for (id, body) in sections(wasm)? {
        if id != 2 {
            continue;
        }
        if seen {
            return Err("import 섹션이 둘이다".into());
        }
        seen = true;
        let mut p = 0;
        let n = leb_u32(body, &mut p).ok_or("import 개수가 깨졌다")?;
        for _ in 0..n {
            let m = name(body, &mut p)?;
            let f = name(body, &mut p)?;
            match byte(body, &mut p)? {
                0x00 => {
                    leb_u32(body, &mut p).ok_or("import 함수 형이 깨졌다")?;
                }
                0x01 => {
                    byte(body, &mut p)?; // reftype
                    limits(body, &mut p)?;
                }
                0x02 => limits(body, &mut p)?,
                0x03 => {
                    byte(body, &mut p)?; // valtype
                    byte(body, &mut p)?; // mut
                }
                0x04 => {
                    byte(body, &mut p)?; // tag 속성 0
                    leb_u32(body, &mut p).ok_or("import tag 형이 깨졌다")?;
                }
                k => return Err(format!("모르는 import 종류 {k:#x} (`{m}.{f}`)")),
            }
            out.push((m, f));
        }
        if p != body.len() {
            return Err("import 섹션 끝에 남는 바이트가 있다".into());
        }
    }
    Ok(out)
}

/// 제출 심사 한 번: 매니페스트(id·이름·판) + 정적 심사 결과. 클라 `policy::review_bytes` 와 같은 판정 (wasm 검증만 빠짐 — 클라가 불러올 때 한다)
pub fn review_wasm(wasm: &[u8]) -> Result<(super::v5::Manifest, Review), String> {
    let man = super::v5::manifest(wasm)?;
    let declared = wasm_groups(wasm)?;
    let imports = wasm_imports(wasm)?;
    let r = review(imports.iter().map(|(a, b)| (a.as_str(), b.as_str())), declared)?;
    Ok((man, r))
}

// ------------------------------------------------------------------ 접속 정책 `gesshoku:policy`

pub const CH_POLICY: &str = "gesshoku:policy";
/// S→C 정책 (아래 형식)
pub const MSG_POLICY: u8 = 0x01;
/// S→C 정책 지움 (= 정책 없는 서버처럼, 승인 모드만)
pub const MSG_CLEAR: u8 = 0x02;
pub const POLICY_VER: u8 = 1;
/// 허용 목록 최대 (32바이트 × 4096 = 128 KiB, S3F 한도 1 MiB 안)
pub const MAX_LIST: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 月蝕 승인 모드만 (+ 목록의 해시). 기본
    ApprovedOnly = 0,
    /// 다 (모드 서버). 그룹 마스크는 그대로 적용
    AllowAll = 1,
    /// 목록의 해시만 (`approved_too` 면 승인 모드도)
    Allowlist = 2,
}

/// 서버 정책 한 장
#[derive(Clone, Debug, PartialEq)]
pub struct Policy {
    pub mode: Mode,
    /// Allowlist 에서 月蝕 승인 모드도 받나 (ApprovedOnly 는 늘 받는다)
    pub approved_too: bool,
    /// 이 접속에서 링크해도 되는 그룹. gameplay 는 여기 있어야만 링크된다
    pub groups: GroupSet,
    /// 허용 해시 (wasm sha256)
    pub list: Vec<[u8; 32]>,
}

impl Policy {
    /// 정책을 안 보낸 서버 (바닐라 등): 승인 모드만, gameplay 없음
    pub fn remote_default() -> Policy {
        Policy { mode: Mode::ApprovedOnly, approved_too: true, groups: DEFAULT_REMOTE_GROUPS, list: Vec::new() }
    }
    /// 싱글(내장 isrv)
    pub fn allow_all() -> Policy {
        Policy { mode: Mode::AllowAll, approved_too: true, groups: GroupSet::ALL, list: Vec::new() }
    }
    /// ---- lanmods ---- 「LAN 열기」 한 내장 서버가 접속자에게 보내는 기본 정책: 모든 모드 허용, 그룹은 gameplay 를 뺀 전부
    /// (`v6.policy=allow-all` 에 `v6.policy.groups` 를 안 준 것과 같은 뜻)
    pub fn lan_default() -> Policy {
        Policy { mode: Mode::AllowAll, approved_too: true, groups: DEFAULT_REMOTE_GROUPS, list: Vec::new() }
    }
    /// ---- lanmods ---- LAN 열기 화면의 고름 → 보낼 정책. `allow` 끔 = 아무것도 안 보냄(예전처럼 정책 없는 서버 = 승인 모드만).
    /// `gameplay` 켬 = gameplay 그룹까지 허락
    pub fn lan(allow: bool, gameplay: bool) -> Option<Policy> {
        if !allow {
            return None;
        }
        let mut p = Policy::lan_default();
        if gameplay {
            p.groups = p.groups.with(Group::Gameplay);
        }
        Some(p)
    }

    /// `01 ‖ 판(1) ‖ mode u8 ‖ flags u8(bit0 approved_too) ‖ groups u32be ‖ n varint ‖ sha256[32]×n`
    pub fn encode(&self) -> Vec<u8> {
        let mut w = super::v5::wire::W::default();
        w.u8(MSG_POLICY).u8(POLICY_VER).u8(self.mode as u8).u8(self.approved_too as u8).u32(self.groups.0).varint(self.list.len().min(MAX_LIST) as u32);
        for h in self.list.iter().take(MAX_LIST) {
            w.bytes(h);
        }
        w.0
    }

    /// `Ok(None)` = MSG_CLEAR
    pub fn decode(b: &[u8]) -> Result<Option<Policy>, String> {
        let mut r = super::v5::wire::R::new(b);
        match r.u8()? {
            MSG_CLEAR => return Ok(None),
            MSG_POLICY => {}
            k => return Err(format!("모르는 정책 메시지 {k}")),
        }
        let ver = r.u8()?;
        if ver != POLICY_VER {
            return Err(format!("정책 판 {ver} 를 모른다"));
        }
        let mode = match r.u8()? {
            0 => Mode::ApprovedOnly,
            1 => Mode::AllowAll,
            2 => Mode::Allowlist,
            m => return Err(format!("모르는 정책 방식 {m}")),
        };
        let flags = r.u8()?;
        let groups = GroupSet(r.u32()?).known();
        let n = r.varint()? as usize;
        if n > MAX_LIST {
            return Err(format!("허용 목록 {n} 개 (최대 {MAX_LIST})"));
        }
        let mut list = Vec::with_capacity(n);
        for _ in 0..n {
            list.push(r.arr32()?);
        }
        r.end()?;
        Ok(Some(Policy { mode, approved_too: flags & 1 != 0, groups, list }))
    }

    /// isrv 설정 (server.properties 식). `v6.policy` 가 없거나 비었거나 `none` 이면 None = 아무것도 안 보낸다 (클라는 승인 모드만)
    /// - `v6.policy` = `none` | `approved-only` | `allow-all` | `allowlist`
    /// - `v6.policy.groups` = 링크해도 되는 그룹 쉼표 목록, 또는 `all` (기본: gameplay 를 뺀 전부)
    /// - `v6.policy.allow` = `+gameplay,-net` 처럼 기본에서 더하고 빼기 (groups 뒤에 적용)
    /// - `v6.policy.allowlist` = sha256 16진수 쉼표 목록
    /// - `v6.policy.allowlist_approved` = `true`(기본) | `false`
    pub fn from_props(p: &crate::props::Props) -> Result<Option<Policy>, String> {
        // ---- lanmods ---- `none` = 전용 서버 server.properties 에 기본으로 적히는 값 (설정이 있다는 걸 주인이 보게)
        let Some(m) = p.str("v6.policy").map(str::trim).filter(|s| !s.is_empty() && *s != "none") else { return Ok(None) };
        let mode = match m {
            "approved-only" => Mode::ApprovedOnly,
            "allow-all" => Mode::AllowAll,
            "allowlist" => Mode::Allowlist,
            o => return Err(format!("v6.policy = {o} 를 모른다 (none | approved-only | allow-all | allowlist)")),
        };
        let mut groups = match p.str("v6.policy.groups").map(str::trim).filter(|s| !s.is_empty()) {
            None => DEFAULT_REMOTE_GROUPS,
            Some("all") => GroupSet::ALL,
            Some(s) => GroupSet::from_names(&s.split(',').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>())?,
        };
        for t in p.str("v6.policy.allow").unwrap_or("").split(',').map(str::trim).filter(|x| !x.is_empty()) {
            let (add, name) = match t.as_bytes()[0] {
                b'-' => (false, &t[1..]),
                b'+' => (true, &t[1..]),
                _ => (true, t),
            };
            let g = Group::parse(name).ok_or_else(|| format!("v6.policy.allow: 모르는 그룹 `{name}`"))?;
            groups = if add { groups.with(g) } else { groups.without(g) };
        }
        let mut list = Vec::new();
        for h in p.str("v6.policy.allowlist").unwrap_or("").split(',').map(str::trim).filter(|x| !x.is_empty()) {
            list.push(unhex32(h).ok_or_else(|| format!("v6.policy.allowlist: sha256 `{h}` 가 16진수 64자가 아니다"))?);
        }
        if list.len() > MAX_LIST {
            return Err(format!("v6.policy.allowlist 가 {MAX_LIST} 개를 넘는다"));
        }
        let approved_too = !matches!(p.str("v6.policy.allowlist_approved").map(str::trim), Some("false"));
        Ok(Some(Policy { mode, approved_too, groups, list }))
    }

    pub fn label(&self) -> String {
        let m = match self.mode {
            Mode::ApprovedOnly => "승인 모드만",
            Mode::AllowAll => "모두 허용",
            Mode::Allowlist if self.approved_too => "허용 목록+승인",
            Mode::Allowlist => "허용 목록만",
        };
        let extra = if self.list.is_empty() { String::new() } else { format!(" · 목록 {}", self.list.len()) };
        format!("{m} · 그룹 {}{extra}", self.groups.label())
    }
}

/// 16진수 64자 → 32바이트
pub fn unhex32(s: &str) -> Option<[u8; 32]> {
    let s = s.trim();
    if s.len() != 64 {
        return None;
    }
    let mut o = [0u8; 32];
    for (i, b) in o.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(o)
}

// ------------------------------------------------------------------ 모드별 틱 예산 (isrv 설정)

/// 예산 하한·상한 (ms). 서버 틱 하나가 50 ms 라 그 위는 의미가 없다
pub const BUDGET_MIN_MS: f64 = 0.05;
pub const BUDGET_MAX_MS: f64 = 50.0;

/// `v6.tick_budget_ms.<모드id> = ms` — 서버 주인이 모드마다 예산을 올리거나 내린다 (없으면 `v5.tick_budget_ms`, 기본 2 ms).
/// 범위 밖은 자르고, 숫자가 아니면 무시(로그)
pub fn budget_overrides(p: &crate::props::Props) -> Vec<(String, f64)> {
    let mut v: Vec<(String, f64)> = Vec::new();
    for (k, val) in p.raw.iter() {
        let Some(id) = k.strip_prefix("v6.tick_budget_ms.") else { continue };
        match val.trim().parse::<f64>() {
            Ok(ms) if ms.is_finite() && ms > 0.0 => v.push((id.to_string(), ms.clamp(BUDGET_MIN_MS, BUDGET_MAX_MS))),
            _ => eprintln!("[isrv] {k} = {val} 는 양수 ms 가 아니다 — 무시"),
        }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[cfg(test)]
mod tests;

// ------------------------------------------------------------------ isrv 쪽 보내기

/// 이 접속자에게 보낼 정책 (없으면 None = 안 보냄). 순서:
/// 1. 설정 `v6.policy` (전용 서버 server.properties · 내장 서버 props) — 서버 주인이 적은 것이 이긴다
/// 2. ---- lanmods ---- 「LAN 열기」 한 내장 서버: LAN 화면에서 주인이 고른 정책 (기본 [`Policy::lan_default`], 끄면 안 보냄)
/// 3. 그 밖: 안 보냄 — 클라는 정책 없는 서버(승인 모드만)로 본다
///
/// 설정이 틀리면 로그만 남기고 안 보낸다(= 가장 좁은 기본). LAN 고름으로 메우지 않는다 — 주인이 적은 설정이 틀린 것이라서
pub fn join_policy(srv: &crate::server::Server) -> Option<Policy> {
    match Policy::from_props(&srv.props) {
        Ok(Some(p)) => Some(p),
        Ok(None) => srv.lan().and_then(|_| srv.lan_policy()),
        Err(e) => {
            eprintln!("[isrv] v6 정책 설정 오류: {e} — 정책을 보내지 않는다 (클라는 승인 모드만)");
            None
        }
    }
}

/// Server::join 끝 (v5 Hello 보다 먼저): [`join_policy`] 가 있으면 S3F `gesshoku:policy` 한 통
pub fn on_join(srv: &mut crate::server::Server, i: usize) {
    if let Some(p) = join_policy(srv) {
        let mut o = crate::proto::Out::id(0x3F);
        o.string(CH_POLICY).bytes(&p.encode());
        srv.players[i].conn.send(o);
    }
}
