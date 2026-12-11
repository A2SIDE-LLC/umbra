//! ---- fix12s-mob ---- 1.12.2 화살 종류: 분광 화살(aeu, 아이템 439 ajw)·묻은 화살(afa, 아이템 440 aka)·보통 화살(afa 빈 종류, 262 agx).
//! 정품 1.12.2 대조: ahg ItemBow (탄약 찾기 a(aed)·쏘기 a(aip,amu,vp,int)) · agx/ajw/aka.a(amu,aip,vp) createArrow ·
//! afa EntityTippedArrow (a(aip) 아이템에서 · q() 색 · B_ 600틱 지우기 · a(vp) arrowHit 시간/8 · j() 줍는 아이템 · NBT Potion/Color/CustomPotionEffects) ·
//! aeu EntitySpectralArrow (a(vp) 발광 Duration · j() 439) · aeh.a(bhc) (튕김이 느리면 아이템 떨굼) · acp.a(float)/ado.a(float) 몹 화살.
//! 1.8.9·1.7.10 서버는 이 파일을 부르지 않는다 (모두 `ver::current().v19()` 갈래).

use crate::bow::Arrow;
use crate::nbt::{Compound, Tag};
use crate::potion::Effect;
use crate::proto::Item;
use crate::server::Server;

pub const ARROW: i16 = 262;
pub const SPECTRAL: i16 = 439;
pub const TIPPED: i16 = 440;

/// 화살 메타 안 번호 (isrv 1.8 꼴 S1C) — v1122::meta 가 afa.f (1.12 번호 7, VarInt) 로 옮긴다
pub const M_COLOR: u8 = 17;

/// agx 화살 아이템 (ahg.d(aip): `instanceof agx`)
pub fn is_ammo(id: i16) -> bool {
    matches!(id, ARROW | SPECTRAL | TIPPED)
}

/// ahg.b(int) getArrowVelocity: f = 틱/20, (f² + 2f)/3, 1 이 넘으면 1
pub fn bow_force(ticks: i32) -> f32 {
    let mut f = ticks as f32 / 20.0;
    f = (f * f + f * 2.0) / 3.0;
    if f > 1.0 {
        f = 1.0;
    }
    f
}

/// 탄약 자리 (ahg.a(aed) findAmmo): 보조손 → 주손 → 인벤토리 0..(aec.w_ = 41: 본 36·갑옷 4·보조손 1)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Off,
    Main(usize),
}

pub fn find_ammo(srv: &Server, i: usize) -> Option<(Slot, Item)> {
    let inv = &srv.players[i].inv;
    if let Some(it) = inv.offhand.as_ref().filter(|it| is_ammo(it.id)) {
        return Some((Slot::Off, it.clone()));
    }
    let h = inv.held;
    if let Some(it) = inv.main[h].as_ref().filter(|it| is_ammo(it.id)) {
        return Some((Slot::Main(h), it.clone()));
    }
    // 본 36칸 (갑옷 4칸에 화살이 있을 수 없고, 보조손은 위에서 봤다)
    inv.main.iter().enumerate().find(|(_, s)| s.as_ref().is_some_and(|it| is_ammo(it.id))).map(|(k, s)| (Slot::Main(k), s.clone().unwrap()))
}

/// 탄약 하나 쓰기 (aip.g(1) shrink, 0 이면 aec.f(aip) deleteStack)
pub fn consume(srv: &mut Server, i: usize, slot: Slot) {
    let inv = &mut srv.players[i].inv;
    let s = match slot {
        Slot::Off => &mut inv.offhand,
        Slot::Main(k) => &mut inv.main[k],
    };
    if let Some(it) = s.as_mut() {
        it.count -= 1;
        if it.count <= 0 {
            *s = None;
        }
    }
}

fn custom_effects(tag: Option<&Compound>) -> Vec<Effect> {
    match tag.and_then(|t| t.get("CustomPotionEffects")) {
        Some(Tag::List(_, l)) => l.iter().filter_map(|e| e.compound()).filter_map(crate::potion::from_nbt).collect(),
        _ => Vec::new(),
    }
}

/// akg 이름 정리 (aki.d / aki.c: 모르는 이름은 empty)
fn potion_name(tag: Option<&Compound>) -> String {
    let n = tag.map(|t| t.str("Potion").trim_start_matches("minecraft:").to_string()).unwrap_or_default();
    if n.is_empty() || n == "empty" {
        String::new()
    } else {
        n
    }
}

/// 화살 아이템으로 엔티티 꾸미기 (ajw → aeu · aka → afa.a(aip) · agx → afa.a(aip) 빈 종류)
pub fn from_item(a: &mut Arrow, it: &Item) {
    match it.id {
        SPECTRAL => {
            a.spectral = true;
        }
        TIPPED => {
            let tag = it.tag.as_ref();
            a.potion = potion_name(tag);
            a.effects = custom_effects(tag);
            match tag.filter(|t| matches!(t.get("CustomPotionColor"), Some(Tag::Int(_) | Tag::Short(_) | Tag::Byte(_) | Tag::Long(_)))) {
                Some(t) => {
                    a.fixed_color = true;
                    a.color = t.int("CustomPotionColor") as i32;
                }
                None => refresh_color(a),
            }
        }
        _ => {
            a.potion.clear();
            a.effects.clear();
            a.color = -1;
            a.fixed_color = false;
        }
    }
}

/// 종류 효과 (시간 그대로) + 사용자 효과 (aki.a(akg, Collection))
fn all_effects(a: &Arrow) -> Vec<Effect> {
    let mut v: Vec<Effect> = super::cloud::type_effects(&a.potion).iter().map(|&(id, dur, amp)| Effect { id, amp, dur, ambient: false, particles: true }).collect();
    v.extend(a.effects.iter().cloned());
    v
}

/// afa.q(): 정한 색 없음 → 효과 목록 색 (aki.a(Collection) — 비면 3694022)
pub fn refresh_color(a: &mut Arrow) {
    a.fixed_color = false;
    a.color = super::cloud::potion_color(&all_effects(a));
}

/// afa.a(va) 효과 더하기 (스트레이 ado.a(float) 의 구속 600) — 색도 다시 (정한 색이 있어도 정품은 q 를 안 거치고 덮어쓴다)
pub fn add_effect(a: &mut Arrow, e: Effect) {
    if !a.effects.contains(&e) {
        a.effects.push(e);
    }
    a.color = super::cloud::potion_color(&all_effects(a));
}

/// 맞힌 엔티티에 걸 효과 (aeu.a(vp) · afa.a(vp) arrowHit)
pub fn hit_effects(a: &Arrow) -> Vec<Effect> {
    if a.spectral {
        // new va(vb.x 발광, f, 0)
        return vec![Effect { id: 24, amp: 0, dur: a.spectral_dur, ambient: false, particles: true }];
    }
    let mut v: Vec<Effect> = super::cloud::type_effects(&a.potion).iter().map(|&(id, dur, amp)| Effect { id, amp, dur: (dur / 8).max(1), ambient: false, particles: true }).collect();
    v.extend(a.effects.iter().cloned());
    v
}

/// afa.B_ 서버 갈래: 박혀 있고 박힌 틱(aeh.b) ≥ 600 이며 사용자 효과가 있으면 상태 0 (입자) → 종류·효과 지우고 색 -1.
/// 지웠으면 true (메타 보내기)
pub fn ground_tick(srv: &Server, a: &mut Arrow) -> bool {
    if a.spectral || !a.in_ground || a.life == 0 || a.effects.is_empty() || a.life < 600 {
        return false;
    }
    let mut st = crate::proto::Out::id(0x1A);
    st.i32(a.eid).i8(0);
    srv.broadcast(st);
    a.potion.clear();
    a.effects.clear();
    a.color = -1;
    a.fixed_color = false;
    true
}

/// 줍는 아이템 (aeu.j 439 · afa.j: 종류·효과 없으면 262, 아니면 440 + Potion·CustomPotionEffects·CustomPotionColor)
pub fn pickup_item(a: &Arrow) -> Item {
    if a.spectral {
        return Item::new(SPECTRAL, 1, 0);
    }
    if a.effects.is_empty() && a.potion.is_empty() {
        return Item::new(ARROW, 1, 0);
    }
    let mut it = Item::new(TIPPED, 1, 0);
    let mut t = Compound::new();
    if !a.potion.is_empty() {
        t.set("Potion", Tag::Str(format!("minecraft:{}", a.potion)));
    }
    if !a.effects.is_empty() {
        t.set("CustomPotionEffects", Tag::List(10, a.effects.iter().map(crate::potion::to_nbt).collect()));
    }
    if a.fixed_color {
        t.set("CustomPotionColor", Tag::Int(a.color));
    }
    it.tag = Some(t);
    it
}

/// 저장 (afa.b(fy) · aeu.b(fy)) — 칸만 더한다
pub fn write_nbt(a: &Arrow, t: &mut Compound) {
    if a.spectral {
        t.set("id", Tag::Str("SpectralArrow".into()));
        t.set("Duration", Tag::Int(a.spectral_dur));
        return;
    }
    if !a.potion.is_empty() {
        t.set("Potion", Tag::Str(format!("minecraft:{}", a.potion)));
    }
    if a.fixed_color {
        t.set("Color", Tag::Int(a.color));
    }
    if !a.effects.is_empty() {
        t.set("CustomPotionEffects", Tag::List(10, a.effects.iter().map(crate::potion::to_nbt).collect()));
    }
}

/// 읽기 (afa.a(fy) · aeu.a(fy))
pub fn read_nbt(a: &mut Arrow, t: &Compound) {
    if t.str("id") == "SpectralArrow" {
        a.spectral = true;
        if t.has("Duration") {
            a.spectral_dur = t.int("Duration") as i32;
        }
        return;
    }
    if matches!(t.get("Potion"), Some(Tag::Str(_))) {
        a.potion = potion_name(Some(t));
    }
    for e in custom_effects(Some(t)) {
        if !a.effects.contains(&e) {
            a.effects.push(e);
        }
    }
    if matches!(t.get("Color"), Some(Tag::Int(_) | Tag::Short(_) | Tag::Byte(_) | Tag::Long(_))) {
        a.fixed_color = true;
        a.color = t.int("Color") as i32;
    } else if !a.potion.is_empty() || !a.effects.is_empty() {
        refresh_color(a);
    }
}

/// S1C 색 (afa.f) — 1.8 꼴 int (v1122::meta 가 1.12 번호 7 VarInt 로)
pub fn color_meta(a: &Arrow) -> crate::proto::Out {
    let mut m = crate::proto::Out::id(0x1C);
    m.varint(a.eid).u8((2 << 5) | M_COLOR).i32(a.color).u8(0x7F);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tipped(potion: &str) -> Item {
        let mut it = Item::new(TIPPED, 1, 0);
        let mut t = Compound::new();
        t.set("Potion", Tag::Str(potion.into()));
        it.tag = Some(t);
        it
    }

    #[test]
    fn tipped_eighth_and_pickup() {
        let mut a = crate::bow::blank_for_test();
        from_item(&mut a, &tipped("minecraft:long_poison"));
        assert_eq!(a.potion, "long_poison");
        // 독 1800 → 225, 색은 효과 색
        assert_eq!(hit_effects(&a), vec![Effect { id: 19, amp: 0, dur: 225, ambient: false, particles: true }]);
        assert_eq!(a.color, crate::mob::effects::color_of([Effect { id: 19, amp: 0, dur: 1800, ambient: false, particles: true }].iter()).0);
        let p = pickup_item(&a);
        assert_eq!(p.id, TIPPED);
        assert_eq!(p.tag.as_ref().unwrap().str("Potion"), "minecraft:long_poison");
        // 즉시 효과는 1/8 해도 최소 1
        let mut h = crate::bow::blank_for_test();
        from_item(&mut h, &tipped("strong_harming"));
        assert_eq!(hit_effects(&h)[0].dur, 1);
        assert_eq!(hit_effects(&h)[0].amp, 1);
        // 보통 화살은 효과 없음·262
        let mut n = crate::bow::blank_for_test();
        from_item(&mut n, &Item::new(ARROW, 1, 0));
        assert!(hit_effects(&n).is_empty());
        assert_eq!(n.color, -1);
        assert_eq!(pickup_item(&n).id, ARROW);
    }

    #[test]
    fn spectral_glow_and_nbt() {
        let mut a = crate::bow::blank_for_test();
        from_item(&mut a, &Item::new(SPECTRAL, 1, 0));
        assert_eq!(hit_effects(&a), vec![Effect { id: 24, amp: 0, dur: 200, ambient: false, particles: true }]);
        assert_eq!(pickup_item(&a).id, SPECTRAL);
        let mut t = Compound::new();
        a.spectral_dur = 37;
        write_nbt(&a, &mut t);
        assert_eq!(t.str("id"), "SpectralArrow");
        let mut b = crate::bow::blank_for_test();
        read_nbt(&mut b, &t);
        assert!(b.spectral);
        assert_eq!(b.spectral_dur, 37);
    }

    #[test]
    fn stray_slowness_and_custom_color() {
        let mut a = crate::bow::blank_for_test();
        add_effect(&mut a, Effect { id: 2, amp: 0, dur: 600, ambient: false, particles: true });
        assert_eq!(hit_effects(&a)[0].dur, 600, "사용자 효과는 시간 그대로");
        assert_eq!(pickup_item(&a).id, TIPPED);
        let mut it = tipped("swiftness");
        it.tag.as_mut().unwrap().set("CustomPotionColor", Tag::Int(0x123456));
        let mut b = crate::bow::blank_for_test();
        from_item(&mut b, &it);
        assert!(b.fixed_color);
        assert_eq!(b.color, 0x123456);
        assert_eq!(pickup_item(&b).tag.unwrap().int("CustomPotionColor"), 0x123456);
        let mut t = Compound::new();
        write_nbt(&b, &mut t);
        assert_eq!(t.int("Color"), 0x123456);
        assert_eq!(t.str("Potion"), "minecraft:swiftness");
    }
}
