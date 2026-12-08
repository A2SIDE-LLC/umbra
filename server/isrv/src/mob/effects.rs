//! 몹 물약 효과 (정품 pr.g activePotionsMap, pr.bi updatePotionEffects, pr.c(pf) addPotionEffect, pr.d(pf) isPotionApplicable,
//! pe.a(pr,int) performEffect / pe.a(int,int) isReady, pd 즉시 효과, pr.B updatePotionMetadata + abe.a/b 물약 색·은은함).
//! 속성 효과: 이동 속도(pe.c +0.2·(a+1), pe.d −0.15·(a+1), 둘 다 연산 2), 공격력(pe.t 나약함 −0.5·(a+1) 연산 0,
//! pe.g 힘 1.3·(a+1) 연산 2 — pb.a(int, qd)), 저항(pr.c(ow,float)), 화염 저항(pr.a(ow,float) 의 isFireDamage).
//! 미구현(미확인): 체력 증진·흡수(pc·pa)·점프 강화가 몹 점프에 주는 영향 — 몹이 이런 효과를 받는 경로는 명령·신호기뿐.

use super::{Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::potion::Effect;

/// pe 색 (pe 생성자 넷째 인자) — 1..=23
/// 0..=23 = 1.8.9 pe, 24..=27 = 1.12 (발광·공중부양·행운·불운) — 범위 밖 번호는 색 없음(0)
const COLOR: [i32; 28] = [
    0, 8171462, 5926017, 14270531, 4866583, 9643043, 16262179, 4393481, 2293580, 5578058, 13458603, 10044730, 14981690, 3035801, 8356754, 2039587,
    2039713, 5797459, 4738376, 5149489, 3484199, 16284963, 2445989, 16262179,
    9740385, 13565951, 3381504, 12624973,
];

/// pr.bm() isEntityUndead: 언데드(pw.b)
pub fn undead(kind: Kind) -> bool {
    matches!(kind, Kind::Zombie | Kind::Skeleton | Kind::PigZombie | Kind::Wither)
}

/// pr.d(pf) isPotionApplicable (+ wc 거미: 독 안 받음, 동굴 거미는 wc 를 물려받음)
pub fn applicable(m: &Mob, id: i32) -> bool {
    if matches!(m.kind, Kind::Spider | Kind::CaveSpider) && id == 19 {
        return false;
    }
    !(undead(m.kind) && (id == 10 || id == 19))
}

pub fn has(m: &Mob, id: i32) -> bool {
    m.effects.contains_key(&id)
}

pub fn amp(m: &Mob, id: i32) -> Option<i32> {
    m.effects.get(&id).map(|e| e.amp)
}

/// pr.c(pf) addPotionEffect: 받을 수 없으면 무시, 있으면 pf.a(pf) combine
pub fn add(m: &mut Mob, e: Effect) {
    if !applicable(m, e.id) {
        return;
    }
    match m.effects.get_mut(&e.id) {
        Some(h) => {
            if e.amp > h.amp {
                h.amp = e.amp;
                h.dur = e.dur;
            } else if e.amp == h.amp && h.dur < e.dur {
                h.dur = e.dur;
            } else if !e.ambient && h.ambient {
                h.ambient = e.ambient;
            }
            h.particles = e.particles;
        }
        None => {
            m.effects.insert(e.id, e);
        }
    }
    m.effects_dirty = true;
}

/// pr.m(int) removePotionEffect
pub fn remove(m: &mut Mob, id: i32) {
    if m.effects.remove(&id).is_some() {
        m.effects_dirty = true;
    }
}

/// pe.a(int dur, int amp) isReady
fn ready(id: i32, dur: i32, amp: i32) -> bool {
    let every = |base: i32| {
        let k = base >> amp;
        if k > 0 {
            dur % k == 0
        } else {
            true
        }
    };
    match id {
        10 => every(50),
        19 => every(25),
        20 => every(40),
        17 => true,
        6 | 7 | 23 => dur >= 1,
        _ => false,
    }
}

/// 효과가 몸에 하는 일 (performEffect) — 피해는 받은 쪽이 처리하도록 돌려준다
pub enum Act {
    Heal(f32),
    Hurt(super::living::Source, f32),
}

/// pe.a(pr, int) performEffect (몹: 허기·포만은 플레이어만)
pub fn perform(m: &Mob, id: i32, amp: i32) -> Option<Act> {
    use super::living::Source;
    let und = undead(m.kind);
    match id {
        10 => (m.health < m.max_health()).then_some(Act::Heal(1.0)),
        19 => (m.health > 1.0).then_some(Act::Hurt(Source::PotionMagic, 1.0)),
        20 => Some(Act::Hurt(Source::Wither, 1.0)),
        // (h 가 아니거나 언데드) 이고 (i 가 아니거나 언데드 아님) → 피해 쪽, 아니면 회복
        6 | 7 => {
            if (id != 6 || und) && (id != 7 || !und) {
                ((id == 7 && !und) || (id == 6 && und)).then_some(Act::Hurt(Source::PotionMagic, (6 << amp) as f32))
            } else {
                Some(Act::Heal((4 << amp).max(0) as f32))
            }
        }
        _ => None,
    }
}

/// pd.a(pr, pr, pr, int, double) affectEntity — 투척 물약의 즉시 효과 (거리 factor)
pub fn instant(m: &Mob, id: i32, amp: i32, factor: f64) -> Option<Act> {
    use super::living::Source;
    let und = undead(m.kind);
    if (id == 6 && !und) || (id == 7 && und) {
        Some(Act::Heal((factor * (4 << amp) as f64 + 0.5) as i32 as f32))
    } else if (id == 7 && !und) || (id == 6 && und) {
        Some(Act::Hurt(Source::PotionMagic, (factor * (6 << amp) as f64 + 0.5) as i32 as f32))
    } else {
        None
    }
}

/// pr.bi 한 틱: 효과마다 pf.a(pr) — 남았으면 isReady 일 때 효과, 하나 줄임. 끝난 것은 뺀다
pub fn tick(m: &mut Mob) -> Vec<Act> {
    let mut acts = Vec::new();
    let ids: Vec<i32> = m.effects.keys().copied().collect();
    for id in ids {
        let Some(e) = m.effects.get(&id).cloned() else { continue };
        let mut left = e.dur;
        if left > 0 {
            if ready(id, left, e.amp) {
                if let Some(a) = perform(m, id, e.amp) {
                    acts.push(a);
                }
            }
            left -= 1;
        }
        if left > 0 {
            m.effects.get_mut(&id).unwrap().dur = left;
        } else {
            m.effects.remove(&id);
            m.effects_dirty = true;
        }
    }
    acts
}

/// pr.B updatePotionMetadata: (메타 7 색, 메타 8 은은함, 투명)
pub fn metadata(m: &Mob) -> (i32, bool, bool) {
    let (color, ambient) = color_of(m.effects.values());
    (color, ambient, has(m, 14))
}

/// pr.B updatePotionMetadata 의 DW7·DW8: 효과가 없으면 (0, 거짓), 아니면 abe.a 색·abe.b 모두 은은함
pub fn color_of<'a>(effects: impl Iterator<Item = &'a crate::potion::Effect> + Clone) -> (i32, bool) {
    if effects.clone().next().is_none() {
        return (0, false);
    }
    // abe.a(Collection): 보이는 효과마다 세기+1 번 색 더해 평균
    let (mut r, mut g, mut b, mut n) = (0f32, 0f32, 0f32, 0f32);
    for e in effects.clone() {
        if e.particles {
            let c = COLOR.get(e.id as usize).copied().unwrap_or(0);
            for _ in 0..=e.amp {
                r += (c >> 16 & 255) as f32 / 255.0;
                g += (c >> 8 & 255) as f32 / 255.0;
                b += (c & 255) as f32 / 255.0;
                n += 1.0;
            }
        }
    }
    let color = if n == 0.0 { 0 } else { ((r / n * 255.0) as i32) << 16 | ((g / n * 255.0) as i32) << 8 | (b / n * 255.0) as i32 };
    let ambient = effects.into_iter().all(|e| e.ambient);
    (color, ambient)
}

/// 이동 속도 배율 (vy.d 의 연산 2 수정자: 속도·느림)
pub fn speed_factor(m: &Mob) -> f64 {
    let mut f = 1.0;
    if let Some(a) = amp(m, 1) {
        f *= 1.0 + (0.2f32 as f64) * (a + 1) as f64;
    }
    if let Some(a) = amp(m, 2) {
        f *= 1.0 + (-0.15f32 as f64) * (a + 1) as f64;
    }
    f
}

/// 공격력 (vy.e): 연산 0 나약함 −0.5·(a+1) 를 기본에 더하고, 연산 2 힘 ×(1 + 1.3·(a+1))
pub fn attack(m: &Mob, base: f64) -> f64 {
    let mut v = base;
    if let Some(a) = amp(m, 18) {
        v += (-0.5f32 * (a + 1) as f32) as f64;
    }
    if let Some(a) = amp(m, 5) {
        v *= 1.0 + 1.3 * (a + 1) as f64;
    }
    v
}

/// pr.c(ow, float) 의 저항: 절대 피해가 아니고 공허(ow.j)가 아니면 (25 − (a+1)·5)/25
pub fn resist(m: &Mob, out_of_world: bool, amount: f32) -> f32 {
    match amp(m, 11) {
        Some(a) if !out_of_world => {
            let k = (a + 1) * 5;
            amount * (25 - k) as f32 / 25.0
        }
        _ => amount,
    }
}

pub fn load(m: &mut Mob, t: &Compound) {
    m.effects.clear();
    for c in t.list("ActiveEffects").iter().filter_map(|e| e.compound()) {
        let id = c.int("Id") as i32 & 255;
        if !(1..=23).contains(&id) {
            continue;
        }
        let particles = !c.has("ShowParticles") || c.int("ShowParticles") != 0;
        m.effects.insert(id, Effect { id, amp: c.int("Amplifier") as i8 as i32, dur: c.int("Duration") as i32, ambient: c.int("Ambient") != 0, particles });
    }
    m.effects_dirty = !m.effects.is_empty();
}

pub fn store(m: &Mob, t: &mut Compound) {
    if m.effects.is_empty() {
        t.0.retain(|(k, _)| k != "ActiveEffects");
        return;
    }
    let list = m
        .effects
        .values()
        .map(|e| {
            Tag::Compound(Compound(vec![
                ("Id".into(), Tag::Byte(e.id as i8)),
                ("Amplifier".into(), Tag::Byte(e.amp as i8)),
                ("Duration".into(), Tag::Int(e.dur)),
                ("Ambient".into(), Tag::Byte(e.ambient as i8)),
                ("ShowParticles".into(), Tag::Byte(e.particles as i8)),
            ]))
        })
        .collect();
    t.set("ActiveEffects", Tag::List(10, list));
}
