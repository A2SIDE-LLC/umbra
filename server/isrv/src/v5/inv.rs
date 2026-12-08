//! ---- mods v6 컨테이너 ---- v5 블록의 상자식 인벤토리 정의 (docs/lanes/mods-v6-container.md).
//!
//! 클라와 isrv 가 **같은 코드**로 읽는다 (블록 정의 JSON 의 `inventory` 칸). 정규 바이트는 블록 정의 정규 바이트 끝에
//! `inv-v6` 뒤로 붙는다 — `inventory` 가 없는 블록(v1~v5 모드)은 정규 바이트·등록 해시가 그대로다.
//!
//! - 칸 규칙(`rules`)은 정품 Slot.isItemValid / getSlotStackLimit 와 IInventory.isItemValidForSlot 을 데이터로 적은 것이다.
//!   서버 창 클릭·호퍼·모드 API 와 클라 클릭 예측이 같은 함수([`accepts`]·[`InvDef::limit`])를 쓴다.
//! - 면 규칙(`faces`)은 정품 ISidedInventory(ot) getSlotsForFace 를, 칸의 `extract` 는 canExtractItem 을 옮긴 것이다.
//!   `faces` 가 없으면 ISidedInventory 가 아닌 IInventory 처럼 모든 면에서 모든 칸.
//! - 쉬프트 클릭(transferStackInSlot)은 정품 두 틀 중 하나를 그대로 쓴다 ([`InvDef::shift_plan`]):
//!   모든 칸이 「아무거나·64·꺼내기 됨」이면 xo ContainerChest, 아니면 xu ContainerFurnace 를 칸 규칙으로 일반화한 것.

/// 칸 수 최대 (정품 상자 창 6줄)
pub const MAX_SLOTS: usize = 54;
/// 창 진행값(S31) 수 최대
pub const MAX_PROPS: usize = 32;
/// 그림 막대·글 수 최대
pub const MAX_BARS: usize = 16;
pub const MAX_TEXTS: usize = 16;
/// ---- rtmb 버튼 ---- 창 단추 수 최대 (C11 단추 번호 0..127)
pub const MAX_BUTTONS: usize = 16;
/// 칸 규칙의 아이템 목록 최대
pub const MAX_ACCEPT_ITEMS: usize = 32;

/// 컨테이너 훅 사건 (`mc_container_hook(ev, blk, x, y, z, a, b)`) 과 정의 `inventory.hooks` 이름
pub mod ev {
    /// 플레이어가 창을 열었다 (정품 IInventory.openInventory) — a = eid, b = 창 번호
    pub const OPEN: i32 = 1;
    /// 창을 닫았다 (closeInventory) — a = eid
    pub const CLOSE: i32 = 2;
    /// 칸 내용이 바뀌었다 (markDirty 자리, 알림) — a = 칸, b = 까닭 (0 창 클릭 · 1 그 밖: 호퍼·드로퍼·다른 모드·명령)
    pub const CHANGED: i32 = 3;
    /// 틱마다 (ITickable.update, 정품 화로 alh.c) — 청크가 올라와 있는 동안
    pub const TICK: i32 = 4;
    // ---- rtmb 버튼 ---- 창 단추를 눌렀다 (정품 C11 ContainerEnchantment.enchantItem 과 같은 길 — 창 번호·단추 번호) — a = eid, b = 단추 id
    pub const BUTTON: i32 = 5;
    pub const NAMES: [(&str, i32); 5] = [("open", OPEN), ("close", CLOSE), ("changed", CHANGED), ("tick", TICK), ("button", BUTTON)];
    pub const fn bit(e: i32) -> u8 {
        1 << e
    }
}

/// 칸에 넣을 수 있는 것 (정품 isItemValid)
#[derive(Clone, Debug, PartialEq)]
pub enum Accept {
    /// 아무거나 (정품 Slot 기본)
    Any,
    /// 아무것도 (정품 xv SlotFurnaceOutput — 꺼내기만)
    None,
    /// 화로 연료 (정품 xt SlotFurnaceFuel: getItemBurnTime > 0 또는 빈 양동이 — 빈 양동이는 1개)
    Fuel,
    /// 화로에 구울 수 있는 것 (정품 xu.b 의 abo.a().a(zx) != null)
    Smeltable,
    /// 이 이름들만 (`minecraft:이름` · `모드id:이름`)
    Items(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotRule {
    pub accept: Accept,
    /// 1..64 (정품 getSlotStackLimit — 아이템 최대 개수와 작은 쪽)
    pub max: u8,
    /// 호퍼·`mc_container.extract` 가 꺼낼 수 있나 (ISidedInventory.canExtractItem)
    pub extract: bool,
    /// ---- rtmb ---- 플레이어가 창에서 집을 수 있나 (정품 Slot.canTakeStack — RTM InventoryUneditable 견본 칸은 false)
    pub take: bool,
}

impl Default for SlotRule {
    fn default() -> SlotRule {
        SlotRule { accept: Accept::Any, max: 64, extract: true, take: true }
    }
}

/// 진행 막대 (정품 GuiFurnace 의 drawTexturedModalRect 화살표·불꽃)
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// 값 = 창 진행값 번호
    pub prop: u8,
    /// 최대 = 다른 진행값 번호 (화로 cookTime/totalCookTime) — 없으면 `max`
    pub max_prop: Option<u8>,
    pub max: i32,
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
    /// 0 → · 1 ↑ · 2 ← · 3 ↓ (채워지는 쪽)
    pub dir: u8,
    /// 배경 그림의 이 자리(u, v)를 잘라 그린다 (정품처럼). 없으면 `fill` 색 사각형
    pub uv: Option<(i16, i16)>,
    pub fill: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// `%d` 를 이 진행값으로 (없으면 그대로)
    pub prop: Option<u8>,
    pub x: i16,
    pub y: i16,
    pub argb: u32,
    pub text: String,
}

/// ---- rtmb 버튼 ---- 창 단추 (정품 GuiButton — 누르면 C11 창 번호·id, 서버는 `button` 훅). 바닐라 클라는 상자 창이라 단추가 없다
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub id: u8,
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
    pub text: String,
}

/// 클라 창 모양 (우리 클라만 — 바닐라 클라는 정품 상자 창으로 본다)
#[derive(Clone, Debug, PartialEq)]
pub struct Gui {
    pub width: i16,
    pub height: i16,
    /// 모드 자원 묶음 PNG (`""` = 자동 틀)
    pub background: String,
    /// 배경 그림 크기 (uv 를 0..1 로 바꿀 때, 정품 GUI 그림은 256×256)
    pub tex_w: i16,
    pub tex_h: i16,
    /// 칸마다 (x, y) — 비면 상자 창 배치 (8 + 18·열, 18 + 18·줄)
    pub slots: Vec<(i16, i16)>,
    pub bars: Vec<Bar>,
    pub texts: Vec<Text>,
    /// ---- rtmb 버튼 ---- 비면 정규 바이트가 그대로
    pub buttons: Vec<Button>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InvDef {
    pub slots: u8,
    /// 창 제목 (그대로 보이는 글, 비면 블록 이름) — 타일 CustomName(이름 붙인 블록)이 있으면 그것
    pub title: String,
    pub rules: Vec<SlotRule>,
    /// 면별 칸 (0 아래 1 위 2 북 3 남 4 서 5 동) — None = ISidedInventory 아님 (모든 면 모든 칸)
    pub faces: Option<[Vec<u8>; 6]>,
    pub props: u8,
    pub hooks: u8,
    /// 정품 Container.calcRedstoneFromInventory 를 비교기 값으로
    pub comparator: bool,
    /// 부술 때 내용물을 떨굼 (정품 BlockFurnace/BlockChest.breakBlock 의 InventoryHelper.dropInventoryItems)
    pub drop_on_break: bool,
    pub gui: Gui,
}

fn get_num(v: &serde_json::Value, k: &str, lo: i64, hi: i64, def: i64) -> Result<i64, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(def),
        Some(x) => {
            let n = x.as_i64().ok_or_else(|| format!("inventory `{k}` 는 정수여야 한다"))?;
            if n < lo || n > hi {
                return Err(format!("inventory `{k}` = {n} 가 {lo}..{hi} 밖이다"));
            }
            Ok(n)
        }
    }
}

fn get_bool(v: &serde_json::Value, k: &str, def: bool) -> Result<bool, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(def),
        Some(x) => x.as_bool().ok_or_else(|| format!("inventory `{k}` 는 true/false")),
    }
}

fn color(v: &serde_json::Value, k: &str, def: u32) -> Result<u32, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(def),
        Some(serde_json::Value::Number(n)) => n.as_u64().filter(|n| *n <= u32::MAX as u64).map(|n| n as u32).ok_or_else(|| format!("`{k}` 색이 틀렸다")),
        Some(serde_json::Value::String(s)) => {
            let h = s.trim_start_matches('#').trim_start_matches("0x");
            let n = u32::from_str_radix(h, 16).map_err(|_| format!("`{k}` 색 `{s}` 를 못 읽는다"))?;
            Ok(if h.len() <= 6 { 0xFF00_0000 | n } else { n })
        }
        _ => Err(format!("`{k}` 색은 숫자나 \"#rrggbb\"")),
    }
}

fn item_name_ok(s: &str) -> bool {
    s.split_once(':').is_some_and(|(ns, p)| (ns == "minecraft" || super::valid_id(ns)) && super::valid_name(p))
}

fn parse_rule(v: &serde_json::Value) -> Result<SlotRule, String> {
    let mut r = SlotRule::default();
    if !v.is_object() {
        return Err("칸 규칙은 객체 {accept, max, extract}".into());
    }
    r.accept = match v.get("accept") {
        None | Some(serde_json::Value::Null) => Accept::Any,
        Some(serde_json::Value::String(s)) => match s.as_str() {
            "any" => Accept::Any,
            "none" | "output" => Accept::None,
            "fuel" => Accept::Fuel,
            "smeltable" => Accept::Smeltable,
            o => return Err(format!("accept `{o}` 를 모른다 (any·none·fuel·smeltable·이름 목록)")),
        },
        Some(serde_json::Value::Array(a)) => {
            if a.is_empty() || a.len() > MAX_ACCEPT_ITEMS {
                return Err(format!("accept 목록은 1..{MAX_ACCEPT_ITEMS} 개"));
            }
            let mut out = Vec::new();
            for x in a {
                let s = x.as_str().ok_or("accept 목록은 아이템 이름 문자열")?;
                let s = if s.contains(':') { s.to_string() } else { format!("minecraft:{s}") };
                if !item_name_ok(&s) {
                    return Err(format!("accept 이름 `{s}` 가 틀렸다"));
                }
                out.push(s);
            }
            Accept::Items(out)
        }
        Some(_) => return Err("accept 는 문자열이나 이름 목록".into()),
    };
    r.max = get_num(v, "max", 1, 64, 64)? as u8;
    r.extract = get_bool(v, "extract", true)?;
    r.take = get_bool(v, "take", true)?;
    Ok(r)
}

fn slot_list(v: &serde_json::Value, n: usize) -> Result<Vec<u8>, String> {
    let a = v.as_array().ok_or("faces 값은 칸 번호 목록")?;
    let mut out = Vec::new();
    for x in a {
        let k = x.as_u64().filter(|k| (*k as usize) < n).ok_or_else(|| format!("faces 칸 번호가 0..{} 밖이다", n - 1))? as u8;
        if !out.contains(&k) {
            out.push(k);
        }
    }
    Ok(out)
}

fn dir(v: &serde_json::Value) -> Result<u8, String> {
    match v.get("dir").and_then(|d| d.as_str()).unwrap_or("right") {
        "right" => Ok(0),
        "up" => Ok(1),
        "left" => Ok(2),
        "down" => Ok(3),
        o => Err(format!("막대 dir `{o}` 를 모른다 (right·up·left·down)")),
    }
}

impl InvDef {
    /// 블록 정의의 `inventory` 칸
    pub fn parse(v: &serde_json::Value) -> Result<InvDef, String> {
        if !v.is_object() {
            return Err("inventory 는 객체여야 한다".into());
        }
        let slots = get_num(v, "slots", 1, MAX_SLOTS as i64, -1)?;
        if slots < 1 {
            return Err("inventory 에 `slots`(1..54) 가 없다".into());
        }
        let n = slots as usize;
        let title = v.get("title").and_then(|t| t.as_str()).unwrap_or("").to_string();
        if title.chars().count() > 32 {
            return Err("inventory title 은 32 글자까지 (정품 S2D 제목 칸)".into());
        }
        let mut rules = vec![SlotRule::default(); n];
        match v.get("rules") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::Array(a)) => {
                if a.len() > n {
                    return Err(format!("rules 가 {} 개 — slots {n} 보다 많다", a.len()));
                }
                for (k, x) in a.iter().enumerate() {
                    rules[k] = parse_rule(x)?;
                }
            }
            Some(serde_json::Value::Object(m)) => {
                for (k, x) in m {
                    let i: usize = k.parse().ok().filter(|i| *i < n).ok_or_else(|| format!("rules 칸 `{k}` 가 0..{} 밖이다", n - 1))?;
                    rules[i] = parse_rule(x)?;
                }
            }
            Some(_) => return Err("rules 는 목록이나 {칸: 규칙}".into()),
        }
        let faces = match v.get("faces") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::Object(m)) => {
                // side = 옆 네 면 기본, 면 이름이 있으면 그 면만 덮어씀. 적지 않은 면은 빈 목록(그 면으로는 못 넣고 못 뺌)
                let mut f: [Vec<u8>; 6] = Default::default();
                if let Some(s) = m.get("side") {
                    let l = slot_list(s, n)?;
                    for k in 2..6 {
                        f[k] = l.clone();
                    }
                }
                for (k, x) in m {
                    let i = match k.as_str() {
                        "side" => continue,
                        "down" => 0,
                        "up" => 1,
                        "north" => 2,
                        "south" => 3,
                        "west" => 4,
                        "east" => 5,
                        o => return Err(format!("faces 면 `{o}` 를 모른다 (down·up·north·south·west·east·side)")),
                    };
                    f[i] = slot_list(x, n)?;
                }
                Some(f)
            }
            Some(_) => return Err("faces 는 {면: [칸…]}".into()),
        };
        let props = get_num(v, "props", 0, MAX_PROPS as i64, 0)? as u8;
        let hooks = match v.get("hooks") {
            None | Some(serde_json::Value::Null) => 0,
            Some(serde_json::Value::Array(a)) => {
                let mut b = 0u8;
                for x in a {
                    let s = x.as_str().ok_or("inventory hooks 는 이름 목록")?;
                    let (_, e) = ev::NAMES.iter().find(|(k, _)| *k == s).ok_or_else(|| format!("inventory hook `{s}` 를 모른다 (open·close·changed·tick·button)"))?;
                    b |= ev::bit(*e);
                }
                b
            }
            Some(_) => return Err("inventory hooks 는 이름 목록".into()),
        };
        let comparator = get_bool(v, "comparator", false)?;
        let drop_on_break = get_bool(v, "drop_on_break", true)?;
        let rows = n.div_ceil(9) as i16;
        let mut gui = Gui { width: 176, height: 114 + rows * 18, background: String::new(), tex_w: 256, tex_h: 256, slots: Vec::new(), bars: Vec::new(), texts: Vec::new(), buttons: Vec::new() };
        if let Some(g) = v.get("gui").filter(|g| !g.is_null()) {
            if !g.is_object() {
                return Err("gui 는 객체".into());
            }
            gui.width = get_num(g, "width", 32, 512, 176)? as i16;
            gui.height = get_num(g, "height", 96, 512, gui.height as i64)? as i16;
            gui.background = g.get("background").and_then(|b| b.as_str()).unwrap_or("").to_string();
            if !gui.background.is_empty() && (!gui.background.ends_with(".png") || gui.background.len() > 128 || gui.background.contains("..")) {
                return Err("gui background 는 자원 묶음 .png 이름".into());
            }
            gui.tex_w = get_num(g, "tex_w", 1, 4096, 256)? as i16;
            gui.tex_h = get_num(g, "tex_h", 1, 4096, 256)? as i16;
            if let Some(s) = g.get("slots").filter(|s| !s.is_null()) {
                let a = s.as_array().ok_or("gui slots 는 [[x,y]…]")?;
                if a.len() != n {
                    return Err(format!("gui slots 가 {} 개 — slots {n} 와 같아야 한다", a.len()));
                }
                for p in a {
                    let xy = p.as_array().filter(|q| q.len() == 2).ok_or("gui slots 원소는 [x, y]")?;
                    let x = xy[0].as_i64().filter(|x| (-64..=512).contains(x)).ok_or("gui 칸 x 가 틀렸다")? as i16;
                    let y = xy[1].as_i64().filter(|y| (-64..=512).contains(y)).ok_or("gui 칸 y 가 틀렸다")? as i16;
                    gui.slots.push((x, y));
                }
            }
            if let Some(b) = g.get("bars").filter(|s| !s.is_null()) {
                let a = b.as_array().ok_or("gui bars 는 목록")?;
                if a.len() > MAX_BARS {
                    return Err(format!("gui bars 는 {MAX_BARS} 개까지"));
                }
                for x in a {
                    let prop = get_num(x, "prop", 0, props.max(1) as i64 - 1, -1)?;
                    if prop < 0 || props == 0 {
                        return Err("막대 `prop` 이 없거나 props 밖이다".into());
                    }
                    let max_prop = match x.get("max_prop") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(_) => Some(get_num(x, "max_prop", 0, props as i64 - 1, 0)? as u8),
                    };
                    let uv = match (x.get("u"), x.get("v")) {
                        (Some(_), Some(_)) => Some((get_num(x, "u", 0, 4096, 0)? as i16, get_num(x, "v", 0, 4096, 0)? as i16)),
                        (None, None) => None,
                        _ => return Err("막대 u·v 는 같이".into()),
                    };
                    gui.bars.push(Bar {
                        prop: prop as u8,
                        max_prop,
                        max: get_num(x, "max", 1, i16::MAX as i64, 1000)? as i32,
                        x: get_num(x, "x", -64, 512, 0)? as i16,
                        y: get_num(x, "y", -64, 512, 0)? as i16,
                        w: get_num(x, "w", 1, 512, 16)? as i16,
                        h: get_num(x, "h", 1, 512, 16)? as i16,
                        dir: dir(x)?,
                        uv,
                        fill: color(x, "fill", 0xFFFF_FFFF)?,
                    });
                }
            }
            if let Some(t) = g.get("texts").filter(|s| !s.is_null()) {
                let a = t.as_array().ok_or("gui texts 는 목록")?;
                if a.len() > MAX_TEXTS {
                    return Err(format!("gui texts 는 {MAX_TEXTS} 개까지"));
                }
                for x in a {
                    let text = x.get("text").and_then(|s| s.as_str()).ok_or("글에 `text` 가 없다")?.to_string();
                    if text.chars().count() > 64 {
                        return Err("글은 64 글자까지".into());
                    }
                    let prop = match x.get("prop") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(_) => Some(get_num(x, "prop", 0, props as i64 - 1, 0)? as u8),
                    };
                    gui.texts.push(Text { prop, x: get_num(x, "x", -64, 512, 0)? as i16, y: get_num(x, "y", -64, 512, 0)? as i16, argb: color(x, "color", 0xFF40_4040)?, text });
                }
            }
            // ---- rtmb 버튼 ----
            if let Some(t) = g.get("buttons").filter(|s| !s.is_null()) {
                let a = t.as_array().ok_or("gui buttons 는 목록")?;
                if a.len() > MAX_BUTTONS {
                    return Err(format!("gui buttons 는 {MAX_BUTTONS} 개까지"));
                }
                for x in a {
                    let text = x.get("text").and_then(|s| s.as_str()).unwrap_or("").to_string();
                    if text.chars().count() > 32 {
                        return Err("단추 글은 32 글자까지".into());
                    }
                    let id = get_num(x, "id", 0, 127, -1)?;
                    if id < 0 {
                        return Err("단추에 `id` (0..127) 가 없다".into());
                    }
                    if gui.buttons.iter().any(|b| b.id as i64 == id) {
                        return Err(format!("단추 id {id} 가 두 번"));
                    }
                    gui.buttons.push(Button {
                        id: id as u8,
                        x: get_num(x, "x", -64, 512, 0)? as i16,
                        y: get_num(x, "y", -64, 512, 0)? as i16,
                        w: get_num(x, "w", 4, 512, 20)? as i16,
                        h: get_num(x, "h", 4, 64, 20)? as i16,
                        text,
                    });
                }
            }
        }
        Ok(InvDef { slots: n as u8, title, rules, faces, props, hooks, comparator, drop_on_break, gui })
    }

    /// 정규 바이트 (블록 정의 정규 바이트 끝 `inv-v6` 뒤)
    pub fn canon(&self, o: &mut Vec<u8>) {
        let s = |o: &mut Vec<u8>, t: &str| {
            o.extend((t.len() as u16).to_be_bytes());
            o.extend(t.as_bytes());
        };
        o.push(self.slots);
        s(o, &self.title);
        for r in &self.rules {
            match &r.accept {
                Accept::Any => o.push(0),
                Accept::None => o.push(1),
                Accept::Fuel => o.push(2),
                Accept::Smeltable => o.push(3),
                Accept::Items(l) => {
                    o.push(4);
                    o.push(l.len() as u8);
                    for n in l {
                        s(o, n);
                    }
                }
            }
            o.extend([r.max, r.extract as u8]);
        }
        match &self.faces {
            None => o.push(0),
            Some(f) => {
                o.push(1);
                for l in f {
                    o.push(l.len() as u8);
                    o.extend(l);
                }
            }
        }
        // ---- rtmb ---- 집기 막은 칸이 있을 때만 (없는 정의의 정규 바이트·등록 해시는 그대로)
        let locked: Vec<u8> = self.rules.iter().enumerate().filter(|(_, r)| !r.take).map(|(k, _)| k as u8).collect();
        if !locked.is_empty() {
            o.extend(b"take-v8");
            o.push(locked.len() as u8);
            o.extend(&locked);
        }
        o.extend([self.props, self.hooks, self.comparator as u8 | (self.drop_on_break as u8) << 1]);
        let g = &self.gui;
        for v in [g.width, g.height, g.tex_w, g.tex_h] {
            o.extend(v.to_be_bytes());
        }
        s(o, &g.background);
        o.push(g.slots.len() as u8);
        for (x, y) in &g.slots {
            o.extend(x.to_be_bytes());
            o.extend(y.to_be_bytes());
        }
        o.push(g.bars.len() as u8);
        for b in &g.bars {
            o.extend([b.prop, b.max_prop.map(|p| p + 1).unwrap_or(0)]);
            o.extend(b.max.to_be_bytes());
            for v in [b.x, b.y, b.w, b.h] {
                o.extend(v.to_be_bytes());
            }
            o.push(b.dir);
            match b.uv {
                Some((u, v)) => {
                    o.push(1);
                    o.extend(u.to_be_bytes());
                    o.extend(v.to_be_bytes());
                }
                None => o.push(0),
            }
            o.extend(b.fill.to_be_bytes());
        }
        o.push(g.texts.len() as u8);
        for t in &g.texts {
            o.push(t.prop.map(|p| p + 1).unwrap_or(0));
            o.extend(t.x.to_be_bytes());
            o.extend(t.y.to_be_bytes());
            o.extend(t.argb.to_be_bytes());
            s(o, &t.text);
        }
        // ---- rtmb 버튼 ---- 단추가 있을 때만 (없는 정의의 정규 바이트·등록 해시는 그대로)
        if !g.buttons.is_empty() {
            o.extend(b"btn-v8");
            o.push(g.buttons.len() as u8);
            for b in &g.buttons {
                o.push(b.id);
                for v in [b.x, b.y, b.w, b.h] {
                    o.extend(v.to_be_bytes());
                }
                s(o, &b.text);
            }
        }
    }

    /// 정품 상자 창(S2D `minecraft:chest`)의 칸 수 = 9 의 배수로 올림 (남는 칸은 잠긴 빈칸)
    pub fn window_slots(&self) -> usize {
        (self.slots as usize).div_ceil(9) * 9
    }

    /// 상자 틀(xo)인가: 모든 칸이 아무거나·64·꺼내기 됨
    pub fn chest_like(&self) -> bool {
        self.rules.iter().all(|r| *r == SlotRule::default())
    }

    /// 면에서 보이는 칸 (ot.a(cq) getSlotsForFace). side None = 면 없음 (모든 칸)
    pub fn face_slots(&self, side: Option<u8>) -> Vec<usize> {
        match (&self.faces, side) {
            (Some(f), Some(s)) if s < 6 => f[s as usize].iter().map(|k| *k as usize).collect(),
            _ => (0..self.slots as usize).collect(),
        }
    }

    /// 칸 최대 개수 (yg.a getSlotStackLimit 과 아이템 최대의 작은 쪽, 빈 양동이 연료 칸은 1 — 정품 xt.b)
    pub fn limit(&self, k: usize, id: i16, item_max: i32) -> i32 {
        let Some(r) = self.rules.get(k) else { return 0 };
        let mut m = (r.max as i32).min(item_max);
        if r.accept == Accept::Fuel && id == 325 {
            m = m.min(1);
        }
        m
    }

    /// 쉬프트 클릭 계획 (정품 transferStackInSlot): (넣을 창 칸 차례, 개수가 그대로면 실패로 볼지).
    /// `s` = 누른 창 칸, `c` = 모드 칸 + 잠긴 빈칸 수 ([`InvDef::window_slots`]), 창 전체 = c + 36.
    pub fn shift_plan(&self, s: usize, c: usize, id: i16, damage: i16) -> (Vec<usize>, bool) {
        let n = c + 36;
        let real = self.slots as usize;
        if self.chest_like() {
            // xo.b(wn, int): 상자 칸 → 가방(뒤에서부터), 가방 → 상자 칸
            return if s < c { ((c..n).rev().collect(), false) } else { ((0..real).collect(), false) };
        }
        // xu.b(wn, int) 를 칸 규칙으로: 꺼내기 전용 칸(결과) → 가방 뒤에서부터, 그 밖의 모드 칸 → 가방 앞에서부터
        if s < c {
            return if self.rules.get(s).is_some_and(|r| r.accept == Accept::None) { ((c..n).rev().collect(), true) } else { ((c..n).collect(), true) };
        }
        // 가방 → 받는 첫 칸의 규칙과 같은 규칙인 칸들 (정품: 구울 것 → 0, 연료 → 1). 받는 칸이 없으면 가방 ↔ 핫바
        // 정품 xu.b 는 연료를 alh.c(isItemFuel = 탈 시간 > 0) 로 본다 — 빈 양동이는 연료 칸으로 안 간다
        let shift_ok = |a: &Accept| if *a == Accept::Fuel { id != 325 && accepts(a, id, damage) } else { accepts(a, id, damage) };
        if let Some(first) = (0..real).find(|&k| shift_ok(&self.rules[k].accept)) {
            let r = &self.rules[first];
            return ((0..real).filter(|&k| self.rules[k] == *r).collect(), true);
        }
        if s < c + 27 { ((c + 27..n).collect(), true) } else { ((c..c + 27).collect(), true) }
    }
}

/// 칸 규칙이 이 아이템을 받나 (정품 isItemValid / isItemValidForSlot). 아이템 이름은 이 스레드의 정품·v5 표로 찾는다
pub fn accepts(a: &Accept, id: i16, damage: i16) -> bool {
    match a {
        Accept::Any => true,
        Accept::None => false,
        // xt.a(zx): alh.c(zx) isItemFuel || xt.c_(zx) 빈 양동이
        Accept::Fuel => crate::craft::burn_time(Some(&crate::proto::Item::new(id, 1, damage))) > 0 || id == 325,
        Accept::Smeltable => crate::craft::smelt(&crate::proto::Item::new(id, 1, damage)).is_some(),
        Accept::Items(l) => l.iter().any(|n| crate::block::item_by_name(n).is_some_and(|r| r.id as i16 == id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(j: &str) -> Result<InvDef, String> {
        InvDef::parse(&serde_json::from_str(j).unwrap())
    }

    #[test]
    fn rtmb_집기_막은_칸과_단추() {
        let a = parse(r#"{"slots":3}"#).unwrap();
        let d = parse(r#"{"slots":3,"rules":[{},{"accept":"none","take":false}],"hooks":["button"],"gui":{"buttons":[{"id":0,"x":100,"y":72,"w":48,"h":20,"text":"Crafting"}]}}"#).unwrap();
        assert!(a.rules.iter().all(|r| r.take));
        assert!(!d.rules[1].take && d.rules[0].take);
        assert!(!d.chest_like());
        assert_eq!(d.gui.buttons.len(), 1);
        assert_eq!((d.gui.buttons[0].x, d.gui.buttons[0].w, d.gui.buttons[0].text.as_str()), (100, 48, "Crafting"));
        // 안 쓴 정의의 정규 바이트는 그대로, 쓰면 달라진다
        let (mut x, mut y, mut z) = (Vec::new(), Vec::new(), Vec::new());
        a.canon(&mut x);
        parse(r#"{"slots":3,"rules":[{},{"accept":"none"}]}"#).unwrap().canon(&mut y);
        d.canon(&mut z);
        assert!(!x.windows(7).any(|w| w == b"take-v8") && !z.is_empty() && z.windows(7).any(|w| w == b"take-v8") && y != z);
        for bad in [r#"{"slots":1,"gui":{"buttons":[{"id":0},{"id":0}]}}"#, r#"{"slots":1,"rules":[{"take":1}]}"#] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn 정의_읽기와_기본값() {
        let d = parse(r#"{"slots":27}"#).unwrap();
        assert_eq!(d.slots, 27);
        assert!(d.chest_like());
        assert_eq!(d.window_slots(), 27);
        assert_eq!(d.gui.height, 114 + 3 * 18, "정품 상자 창 높이 (GuiChest ySize = 114 + rows×18)");
        assert!(d.drop_on_break && !d.comparator && d.faces.is_none());
        let f = parse(r#"{"slots":3,"rules":[{"accept":"smeltable"},{"accept":"fuel"},{"accept":"none"}],"faces":{"up":[0],"down":[2,1],"side":[1]},"props":4,
            "gui":{"background":"gui.png","slots":[[56,17],[56,53],[116,35]],"bars":[{"prop":2,"max_prop":3,"x":79,"y":34,"w":24,"h":17,"u":176,"v":14}]}}"#)
            .unwrap();
        assert_eq!(f.window_slots(), 9, "3 칸 → 정품 상자 창 1줄");
        assert!(!f.chest_like());
        assert_eq!(f.face_slots(Some(0)), vec![2, 1]);
        assert_eq!(f.face_slots(Some(1)), vec![0]);
        assert_eq!(f.face_slots(Some(4)), vec![1]);
        assert_eq!(f.face_slots(None), vec![0, 1, 2]);
        assert_eq!(f.gui.bars[0].max_prop, Some(3));
        for bad in [r#"{"slots":0}"#, r#"{"slots":55}"#, r#"{"slots":3,"rules":[{},{},{},{}]}"#, r#"{"slots":3,"rules":[{"accept":"lava"}]}"#, r#"{"slots":2,"faces":{"top":[0]}}"#, r#"{"slots":2,"faces":{"up":[2]}}"#, r#"{"slots":1,"gui":{"bars":[{"prop":0}]}}"#, r#"{"slots":2,"gui":{"slots":[[1,1]]}}"#] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn 정규_바이트는_정의가_다르면_다르다() {
        let a = parse(r#"{"slots":3}"#).unwrap();
        let b = parse(r#"{"slots":3,"rules":[{"max":1}]}"#).unwrap();
        let (mut x, mut y) = (Vec::new(), Vec::new());
        a.canon(&mut x);
        b.canon(&mut y);
        assert_ne!(x, y);
        let mut z = Vec::new();
        parse(r#"{"slots":3}"#).unwrap().canon(&mut z);
        assert_eq!(x, z);
    }

    #[test]
    fn 쉬프트_계획은_정품_화로_상자와_같다() {
        // 정품 화로 xu.b: 칸 0 입력·1 연료·2 결과, 가방 3..30, 핫바 30..39 — 같은 규칙의 모드 화로(창 9칸 = 0..9, 가방 9..36, 핫바 36..45)
        let f = parse(r#"{"slots":3,"rules":[{"accept":"smeltable"},{"accept":"fuel"},{"accept":"none"}]}"#).unwrap();
        let c = f.window_slots();
        assert_eq!(f.shift_plan(2, c, 265, 0).0, (9..45).rev().collect::<Vec<_>>(), "결과 → 가방 뒤에서부터 (mergeItemStack(3,39,true))");
        assert_eq!(f.shift_plan(0, c, 15, 0).0, (9..45).collect::<Vec<_>>(), "입력 → 가방 앞에서부터 (3,39,false)");
        assert_eq!(f.shift_plan(10, c, 15, 0).0, vec![0], "철광석(구울 것) → 칸 0");
        assert_eq!(f.shift_plan(10, c, 263, 0).0, vec![1], "석탄(연료) → 칸 1");
        assert_eq!(f.shift_plan(10, c, 17, 0).0, vec![0], "나무(구울 것이자 연료) → 정품처럼 칸 0 만");
        assert_eq!(f.shift_plan(10, c, 1, 0).0, (36..45).collect::<Vec<_>>(), "돌 → 가방에서 핫바");
        assert_eq!(f.shift_plan(40, c, 1, 0).0, (9..36).collect::<Vec<_>>(), "핫바 → 가방");
        // 상자 틀 xo.b
        let ch = parse(r#"{"slots":27}"#).unwrap();
        assert_eq!(ch.shift_plan(0, 27, 1, 0), ((27..63).rev().collect(), false));
        assert_eq!(ch.shift_plan(40, 27, 1, 0), ((0..27).collect(), false));
        assert_eq!(f.shift_plan(10, c, 325, 0).0, (36..45).collect::<Vec<_>>(), "빈 양동이는 쉬프트로 연료 칸에 안 감 (alh.c)");
        assert_eq!(f.limit(1, 325, 16), 1, "연료 칸 빈 양동이 1 (xt.b)");
        assert_eq!(f.limit(0, 1, 64), 64);
    }
}
