//! 플레이어 인벤토리 (정품 wm InventoryPlayer) 와 플레이어 창 0 (xy ContainerPlayer) 의 slotClick (xi.a(int,int,int,wn)).
//!
//! 창 칸: 0 조합 결과, 1..=4 조합 2×2, 5..=8 갑옷(머리·몸·다리·발), 9..=35 가방, 36..=44 핫바.
//! 인벤토리 칸(wm.a): 0..=8 핫바, 9..=35 가방, 갑옷 0 발 .. 3 머리.

use crate::nbt::{Compound, Tag};
use crate::proto::Item;

#[derive(Clone)]
pub struct Inventory {
    pub main: [Option<Item>; 36],
    pub armor: [Option<Item>; 4],
    pub craft: [Option<Item>; 4],
    /// wm.p() 커서에 든 것
    pub cursor: Option<Item>,
    /// wm.c currentItem (0..8)
    pub held: usize,
    // ---- s1122 ----
    /// 1.12.2 aec.c offHandInventory (인벤토리 40 = 창 칸 45). v12 일 때만 씀
    pub offhand: Option<Item>,
    /// 1.12.2 서버로 돌 때 (agi ContainerPlayer 46칸). false 면 1.8.9 xy 그대로
    pub v12: bool,
}

impl Default for Inventory {
    fn default() -> Self {
        Inventory { main: std::array::from_fn(|_| None), armor: Default::default(), craft: Default::default(), cursor: None, held: 0, offhand: None, v12: false }
    }
}

/// 칸에서 떨어뜨릴 것 (서버가 아이템 엔티티로 던진다)
pub type Drops = Vec<Item>;

fn armor_type(it: &Item) -> Option<usize> {
    // yj ItemArmor.b armorType: 0 머리 1 몸 2 다리 3 발 (가죽 298 .. 금 317)
    match it.id {
        298..=317 => Some(((it.id - 298) % 4) as usize),
        _ => None,
    }
}

/// ---- s1122 ---- 1.12.2 vq.d(aip) getSlotForItemStack 를 창 0 칸 번호로: 머리 5 몸 6 다리 7 발 8, 보조손 45.
/// 호박 86·머리 397 → 머리, 갑옷 → 그 칸, 겉날개 443 → 몸, 방패 442 → 보조손, 그 밖(주손) → None
fn slot_of(it: &Item) -> Option<usize> {
    match it.id {
        86 | 397 => Some(5),
        443 => Some(6),
        442 => Some(45),
        _ => armor_type(it).map(|t| 5 + t),
    }
}

impl Inventory {
    /// 창 칸 → 저장소 참조
    pub fn slot_mut(&mut self, slot: usize) -> Option<&mut Option<Item>> {
        Some(match slot {
            0 => return None,
            1..=4 => &mut self.craft[slot - 1],
            5..=8 => &mut self.armor[8 - slot],
            9..=35 => &mut self.main[slot],
            36..=44 => &mut self.main[slot - 36],
            45 if self.v12 => &mut self.offhand,
            _ => return None,
        })
    }
    pub fn slot(&self, slot: usize) -> Option<&Item> {
        match slot {
            1..=4 => self.craft[slot - 1].as_ref(),
            5..=8 => self.armor[8 - slot].as_ref(),
            9..=35 => self.main[slot].as_ref(),
            36..=44 => self.main[slot - 36].as_ref(),
            45 if self.v12 => self.offhand.as_ref(),
            _ => None,
        }
    }
    /// 창 0 칸 수: 1.8.9 xy 45, 1.12.2 agi 46 (보조손 45)
    pub fn n(&self) -> usize {
        if self.v12 {
            46
        } else {
            45
        }
    }
    /// 창 0 전체 45칸 (1.12.2: 46칸) (S30 용)
    pub fn window(&self) -> Vec<Option<Item>> {
        (0..self.n()).map(|i| self.slot(i).cloned()).collect()
    }
    pub fn held_item(&self) -> Option<&Item> {
        self.main[self.held].as_ref()
    }
    pub fn held_mut(&mut self) -> &mut Option<Item> {
        &mut self.main[self.held]
    }

    /// yg.a(zx) isItemValid. 1.12.2 agi 갑옷 칸: vq.d(item) == 그 칸 (겉날개 443 → 몸)
    fn valid(&self, slot: usize, it: &Item) -> bool {
        match slot {
            0 => false,
            5..=8 if self.v12 => slot_of(it) == Some(slot),
            5..=8 => {
                let want = slot - 5;
                match armor_type(it) {
                    Some(t) => t == want,
                    None => want == 0 && (it.id == 86 || it.id == 397),
                }
            }
            _ => true,
        }
    }
    /// ---- s1122 ---- agr.a(aed) canTakeStack. 1.12.2 agi 갑옷 칸: 귀속 저주(alm.d, ench 10)면 창작 아니면 못 꺼냄.
    /// 1.8.9 은 언제나 true
    fn can_take(&self, slot: usize, creative: bool) -> bool {
        if !self.v12 || creative || !(5..=8).contains(&slot) {
            return true;
        }
        !self.slot(slot).is_some_and(|it| crate::enchant::level(Some(it), 10) > 0)
    }
    /// yg.b(zx) getItemStackLimit
    fn limit(slot: usize, it: &Item) -> i32 {
        if (5..=8).contains(&slot) {
            1
        } else {
            it.max_stack().min(64)
        }
    }

    /// wm.c(zx) addItemStackToInventory 의 칸 찾기 부분: 같은 것 쌓기 → 빈 칸. 남은 개수
    pub fn add(&mut self, mut it: Item) -> Option<Item> {
        if self.v12 {
            return self.add_v12(it);
        }
        let max = it.max_stack();
        if max > 1 {
            for i in 0..36 {
                if let Some(s) = &mut self.main[i] {
                    if s.stacks_with(&it) && (s.count as i32) < max {
                        let room = max - s.count as i32;
                        let mv = room.min(it.count as i32);
                        s.count += mv as i8;
                        it.count -= mv as i8;
                        if it.count <= 0 {
                            return None;
                        }
                    }
                }
            }
        }
        for i in 0..36 {
            if self.main[i].is_none() {
                self.main[i] = Some(it);
                return None;
            }
        }
        Some(it)
    }

    /// ---- s1122 ---- 1.12.2 aec.e(aip) storePartialItemStack 되풀이: 칸 = aec.d (든 칸 → 보조손 40 → 0..35 쌓을 수 있는 칸),
    /// 없으면 aec.k() 첫 빈 칸(0..35). aec.a(aip,aip): 같은 것·쌓임·개수 < 최대 && < 64
    fn add_v12(&mut self, mut it: Item) -> Option<Item> {
        loop {
            let max = it.max_stack();
            let ok = |h: &Option<Item>| h.as_ref().is_some_and(|h| max > 1 && h.stacks_with(&it) && (h.count as i32) < max && h.count < 64);
            let target: Option<&mut Option<Item>> = if ok(&self.main[self.held]) {
                Some(&mut self.main[self.held])
            } else if ok(&self.offhand) {
                Some(&mut self.offhand)
            } else if let Some(i) = (0..36).find(|&i| ok(&self.main[i])) {
                Some(&mut self.main[i])
            } else {
                (0..36).find(|&i| self.main[i].is_none()).map(|i| &mut self.main[i])
            };
            let Some(t) = target else { return Some(it) };
            match t {
                None => {
                    // aec.e: 빈 칸이면 개수 0 짜리를 놓고 최대·64 까지만 채움 (남으면 다시 돎)
                    let mv = max.min(64).min(it.count as i32);
                    let mut put = it.clone();
                    put.count = mv as i8;
                    *t = Some(put);
                    it.count -= mv as i8;
                    if it.count <= 0 {
                        return None;
                    }
                }
                Some(h) => {
                    let mv = (max.min(64) - h.count as i32).min(it.count as i32);
                    h.count += mv as i8;
                    it.count -= mv as i8;
                    if it.count <= 0 {
                        return None;
                    }
                }
            }
        }
    }

    /// xi.a(zx, int start, int end, boolean reverse) mergeItemStack (창 칸 번호)
    fn merge(&mut self, it: &mut Item, start: usize, end: usize, reverse: bool) -> bool {
        let mut moved = false;
        let order: Vec<usize> = if reverse { (start..end).rev().collect() } else { (start..end).collect() };
        if it.max_stack() > 1 {
            for &i in &order {
                if it.count <= 0 {
                    break;
                }
                let max = it.max_stack();
                if let Some(Some(s)) = self.slot_mut(i) {
                    if s.stacks_with(it) {
                        let total = s.count as i32 + it.count as i32;
                        if total <= max {
                            it.count = 0;
                            s.count = total as i8;
                            moved = true;
                        } else if (s.count as i32) < max {
                            it.count -= (max - s.count as i32) as i8;
                            s.count = max as i8;
                            moved = true;
                        }
                    }
                }
            }
        }
        if it.count > 0 {
            for &i in &order {
                if self.v12 {
                    // ---- s1122 ---- 1.12.2 afr.a(aip,int,int,boolean): 빈 칸은 agr.a(aip) isItemValid 이고 agr.a() 한도만큼만
                    if self.slot(i).is_none() && self.valid(i, it) {
                        let n = (it.count as i32).min(Self::limit(i, it));
                        let mut put = it.clone();
                        put.count = n as i8;
                        *self.slot_mut(i).unwrap() = Some(put);
                        it.count -= n as i8;
                        moved = true;
                        break;
                    }
                    continue;
                }
                if let Some(slot @ None) = self.slot_mut(i) {
                    *slot = Some(it.clone());
                    it.count = 0;
                    moved = true;
                    break;
                }
            }
        }
        moved
    }

    /// xy.b(wn, int) transferStackInSlot (shift 클릭). 옮긴 원래 칸 내용 (없으면 None)
    fn transfer(&mut self, slot: usize) -> Option<Item> {
        let mut it = self.slot(slot)?.clone();
        let orig = it.clone();
        let ok = if slot == 0 {
            self.merge(&mut it, 9, 45, true)
        } else if (1..=4).contains(&slot) || (5..=8).contains(&slot) {
            self.merge(&mut it, 9, 45, false)
        } else if self.v12 && slot_of(&it).is_some_and(|s| self.slot(s).is_none()) {
            // ---- s1122 ---- 1.12.2 agi.b: vq.d 가 갑옷 칸이면 8 - 인덱스, 방패(vl.b 보조손)면 45..46
            let s = slot_of(&it).unwrap();
            self.merge(&mut it, s, s + 1, false)
        } else if let Some(t) = armor_type(&it).filter(|&t| !self.v12 && self.slot(5 + t).is_none()) {
            let s = 5 + t;
            self.merge(&mut it, s, s + 1, false)
        } else if (9..36).contains(&slot) {
            self.merge(&mut it, 36, 45, false)
        } else if slot == 45 {
            // ---- s1122 ---- 1.12.2 agi.b 마지막 else: 보조손 → 9..45
            self.merge(&mut it, 9, 45, false)
        } else {
            self.merge(&mut it, 9, 36, false)
        };
        if !ok {
            return None;
        }
        *self.slot_mut(slot)? = if it.count <= 0 { None } else { Some(it.clone()) };
        if it.count == orig.count {
            return None;
        }
        Some(orig)
    }

    /// xi.a(int slot, int button, int mode, wn) slotClick. 돌려주는 값은 정품처럼 「클릭 전 그 칸의 복사」
    /// (클라가 보낸 값과 비교해 거래 확인을 보낸다). creative = 플레이어 능력 instabuild
    pub fn click(&mut self, slot: i16, button: u8, mode: u8, creative: bool, drag: &mut DragState, drops: &mut Drops) -> Option<Item> {
        let mut result = None;
        if mode == 5 {
            // 끌기: button = (단계 & 3) | (종류 << 2). 단계 0 시작, 1 칸 추가, 2 끝
            let prev = drag.stage;
            drag.stage = (button & 3) as i32;
            if (prev != 1 || drag.stage != 2) && prev != drag.stage || self.cursor.is_none() {
                drag.reset();
            } else if drag.stage == 0 {
                drag.kind = (button >> 2 & 3) as i32;
                if drag.kind == 0 || drag.kind == 1 || (drag.kind == 2 && creative) {
                    drag.stage = 1;
                    drag.slots.clear();
                } else {
                    drag.reset();
                }
            } else if drag.stage == 1 {
                let s = slot as usize;
                let cur = self.cursor.clone().unwrap();
                if slot >= 0 && s < self.n() && can_add(self.slot(s), &cur) && self.valid(s, &cur) && (cur.count as usize) > drag.slots.len() && !drag.slots.contains(&s) {
                    drag.slots.push(s);
                }
            } else if drag.stage == 2 {
                if !drag.slots.is_empty() {
                    let base = self.cursor.clone().unwrap();
                    let mut left = base.count as i32;
                    let n = drag.slots.len() as i32;
                    for &s in &drag.slots.clone() {
                        if can_add(self.slot(s), &base) && self.valid(s, &base) && base.count as i32 >= n {
                            let had = self.slot(s).map(|i| i.count as i32).unwrap_or(0);
                            // xi.a(Set, int, zx, int) computeStackSize
                            let mut c = match drag.kind {
                                0 => base.count as i32 / n,
                                1 => 1,
                                _ => base.max_stack(),
                            } + had;
                            c = c.min(base.max_stack()).min(Self::limit(s, &base));
                            left -= c - had;
                            let mut put = base.clone();
                            put.count = c as i8;
                            *self.slot_mut(s).unwrap() = Some(put);
                        }
                    }
                    let mut cur = base;
                    cur.count = left as i8;
                    self.cursor = if left <= 0 { None } else { Some(cur) };
                }
                drag.reset();
            } else {
                drag.reset();
            }
            return None;
        }
        if drag.stage != 0 {
            drag.reset();
            return None;
        }
        match mode {
            0 | 1 if button <= 1 => {
                if slot == -999 {
                    if let Some(c) = self.cursor.take() {
                        if button == 0 {
                            drops.push(c);
                        } else {
                            let mut one = c.clone();
                            one.count = 1;
                            drops.push(one);
                            if c.count > 1 {
                                let mut rest = c;
                                rest.count -= 1;
                                self.cursor = Some(rest);
                            }
                        }
                    }
                } else if mode == 1 {
                    if slot < 0 || slot as usize >= self.n() {
                        return None;
                    }
                    let s = slot as usize;
                    if !self.can_take(s, creative) {
                        return None;
                    }
                    if let Some(moved) = self.transfer(s) {
                        let id = moved.id;
                        result = Some(moved);
                        // 정품: 같은 칸에 같은 종류가 남아 있으면 되풀이 (retrySlotClick)
                        if self.slot(s).is_some_and(|i| i.id == id) {
                            self.click(slot, button, 1, creative, drag, drops);
                        }
                    }
                } else {
                    if slot < 0 || slot as usize >= self.n() {
                        return None;
                    }
                    let s = slot as usize;
                    let here = self.slot(s).cloned();
                    let cur = self.cursor.clone();
                    result = here.clone();
                    match (here, cur) {
                        (None, Some(mut c)) => {
                            if self.valid(s, &c) {
                                let mut n = if button == 0 { c.count as i32 } else { 1 };
                                n = n.min(Self::limit(s, &c));
                                if c.count as i32 >= n {
                                    let mut put = c.clone();
                                    put.count = n as i8;
                                    *self.slot_mut(s).unwrap() = Some(put);
                                    c.count -= n as i8;
                                }
                                self.cursor = if c.count <= 0 { None } else { Some(c) };
                            }
                        }
                        (Some(mut h), None) => {
                            if s != 0 && self.can_take(s, creative) {
                                let n = if button == 0 { h.count as i32 } else { (h.count as i32 + 1) / 2 };
                                let mut take = h.clone();
                                take.count = n as i8;
                                h.count -= n as i8;
                                self.cursor = Some(take);
                                *self.slot_mut(s).unwrap() = if h.count <= 0 { None } else { Some(h) };
                            }
                        }
                        (Some(mut h), Some(mut c)) => {
                            if s == 0 || !self.can_take(s, creative) {
                                // 결과 칸: 조합은 아직 없음 / 1.12.2 afr PICKUP: agr.a(aed) 못 꺼내면 아무것도 안 함
                            } else if self.valid(s, &c) {
                                if h.stacks_with(&c) {
                                    let mut n = if button == 0 { c.count as i32 } else { 1 };
                                    n = n.min(Self::limit(s, &c) - h.count as i32).min(c.max_stack() - h.count as i32);
                                    if n > 0 {
                                        c.count -= n as i8;
                                        h.count += n as i8;
                                    }
                                    *self.slot_mut(s).unwrap() = Some(h);
                                    self.cursor = if c.count <= 0 { None } else { Some(c) };
                                } else if c.count as i32 <= Self::limit(s, &c) {
                                    *self.slot_mut(s).unwrap() = Some(c);
                                    self.cursor = Some(h);
                                }
                            }
                        }
                        (None, None) => {}
                    }
                }
            }
            2 if button < 9 => {
                if slot < 0 || slot as usize >= self.n() {
                    return None;
                }
                let s = slot as usize;
                let hb = self.main[button as usize].clone();
                let here = self.slot(s).cloned();
                if s == 0 {
                    return None;
                }
                // ---- s1122 ---- 1.12.2 afr SWAP: 칸에 물건이 있으면 agr.a(aed) 도 맞아야 함
                if here.is_some() && !self.can_take(s, creative) {
                    return None;
                }
                if hb.as_ref().is_none_or(|h| self.valid(s, h)) {
                    let target = 36 + button as usize;
                    if s != target {
                        result = here.clone();
                        *self.slot_mut(s).unwrap() = hb;
                        self.main[button as usize] = here;
                    }
                }
            }
            3 => {
                if creative && self.cursor.is_none() && slot >= 0 {
                    if let Some(h) = self.slot(slot as usize) {
                        let mut c = h.clone();
                        c.count = c.max_stack() as i8;
                        self.cursor = Some(c);
                    }
                }
            }
            4 => {
                if self.cursor.is_none() && slot >= 0 && slot != 0 && self.can_take(slot as usize, creative) {
                    let s = slot as usize;
                    if let Some(Some(mut h)) = self.slot_mut(s).map(|x| x.clone()) {
                        result = Some(h.clone());
                        let n = if button == 0 { 1 } else { h.count };
                        let mut d = h.clone();
                        d.count = n;
                        h.count -= n;
                        drops.push(d);
                        *self.slot_mut(s).unwrap() = if h.count <= 0 { None } else { Some(h) };
                    }
                }
            }
            6 => {
                if slot >= 0 {
                    if let Some(mut c) = self.cursor.clone() {
                        let max = c.max_stack();
                        let rev = button != 0;
                        for pass in 0..2 {
                            let order: Vec<usize> = if rev { (0..self.n()).rev().collect() } else { (0..self.n()).collect() };
                            for i in order {
                                if c.count as i32 >= max {
                                    break;
                                }
                                if i == 0 || !self.can_take(i, creative) {
                                    continue;
                                }
                                let Some(h) = self.slot(i).cloned() else { continue };
                                if !h.stacks_with(&c) || (pass == 0 && h.count as i32 == h.max_stack()) {
                                    continue;
                                }
                                let n = (max - c.count as i32).min(h.count as i32);
                                c.count += n as i8;
                                let mut rest = h;
                                rest.count -= n as i8;
                                *self.slot_mut(i).unwrap() = if rest.count <= 0 { None } else { Some(rest) };
                            }
                        }
                        self.cursor = Some(c);
                    }
                }
            }
            _ => {}
        }
        result
    }

    /// wm.a(du) writeToNBT: 가방 Slot 0..35, 갑옷 100..103
    pub fn to_nbt(&self) -> Tag {
        let mut v = Vec::new();
        for (i, s) in self.main.iter().enumerate() {
            if let Some(it) = s {
                v.push(Tag::Compound(it.to_nbt(Some(i as i8))));
            }
        }
        for (i, s) in self.armor.iter().enumerate() {
            if let Some(it) = s {
                v.push(Tag::Compound(it.to_nbt(Some((100 + i) as i8))));
            }
        }
        // ---- s1122 ---- 1.12.2 aec.a(gj): 보조손 Slot 150 (바이트 -106)
        if let (true, Some(it)) = (self.v12, &self.offhand) {
            v.push(Tag::Compound(it.to_nbt(Some(150u8 as i8))));
        }
        Tag::List(10, v)
    }

    /// wm.b(du) readFromNBT
    pub fn from_nbt(&mut self, list: &[Tag]) {
        self.main = std::array::from_fn(|_| None);
        self.armor = Default::default();
        self.offhand = None;
        for t in list {
            let Some(c) = t.compound() else { continue };
            let slot = (c.int("Slot") & 255) as usize;
            let Some(it) = Item::from_nbt(c) else { continue };
            if slot < 36 {
                self.main[slot] = Some(it);
            } else if (100..104).contains(&slot) {
                self.armor[slot - 100] = Some(it);
            } else if slot == 150 && self.v12 {
                self.offhand = Some(it);
            }
        }
    }
}

fn can_add(here: Option<&Item>, it: &Item) -> bool {
    // xi.a(yg, zx, boolean) canAddItemToSlot (끌기: 개수는 신경 씀)
    match here {
        None => true,
        Some(h) => h.stacks_with(it) && h.count as i32 <= it.max_stack(),
    }
}

#[derive(Default)]
pub struct DragState {
    pub stage: i32,
    pub kind: i32,
    pub slots: Vec<usize>,
}

impl DragState {
    fn reset(&mut self) {
        self.stage = 0;
        self.slots.clear();
    }
}

pub fn compound_item(c: &Compound) -> Option<Item> {
    Item::from_nbt(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn it(id: i16, n: i8) -> Option<Item> {
        Some(Item::new(id, n, 0))
    }
    #[test]
    fn pickup_split_place_merge() {
        let mut inv = Inventory::default();
        let (mut d, mut drops) = (DragState::default(), Vec::new());
        inv.main[9] = it(1, 64);
        inv.click(9, 1, 0, false, &mut d, &mut drops); // 오른쪽: 반 집기
        assert_eq!(inv.cursor, it(1, 32));
        assert_eq!(inv.main[9], it(1, 32));
        inv.click(10, 1, 0, false, &mut d, &mut drops); // 오른쪽: 하나 놓기
        assert_eq!(inv.main[10], it(1, 1));
        inv.click(10, 0, 0, false, &mut d, &mut drops); // 왼쪽: 다 놓기(합치기)
        assert_eq!(inv.main[10], it(1, 32));
        assert!(inv.cursor.is_none());
        // shift: 가방 → 핫바
        inv.click(10, 0, 1, false, &mut d, &mut drops);
        assert_eq!(inv.main[0], it(1, 32));
        assert!(inv.main[10].is_none());
        // 숫자키: 9번 칸 ↔ 핫바 2
        inv.click(9, 2, 2, false, &mut d, &mut drops);
        assert_eq!(inv.main[2], it(1, 32));
        // 갑옷 shift → 갑옷 칸 (철 투구 306 → 창 5)
        inv.main[20] = it(306, 1);
        inv.click(20, 0, 1, false, &mut d, &mut drops);
        assert_eq!(inv.armor[3], it(306, 1));
        // Q 버리기
        inv.click(36, 0, 4, false, &mut d, &mut drops);
        assert_eq!(drops, vec![Item::new(1, 1, 0)]);
        assert_eq!(inv.main[0], it(1, 31));
        // 끌기 왼쪽 3칸 고르게
        inv.cursor = it(4, 30);
        inv.click(-999, 0, 5, false, &mut d, &mut drops);
        for s in [11, 12, 13] {
            inv.click(s, 1, 5, false, &mut d, &mut drops);
        }
        inv.click(-999, 2, 5, false, &mut d, &mut drops);
        assert_eq!((inv.main[11].clone(), inv.main[13].clone(), inv.cursor.clone()), (it(4, 10), it(4, 10), None));
        // 두 번 누르기 모으기
        inv.click(11, 0, 0, false, &mut d, &mut drops);
        inv.click(11, 0, 6, false, &mut d, &mut drops);
        assert_eq!(inv.cursor, it(4, 30));
        // NBT
        let mut b = Inventory::default();
        b.from_nbt(inv.to_nbt().list());
        assert_eq!(b.armor[3], it(306, 1));
        assert_eq!(b.main[2], it(1, 32));
    }
}
