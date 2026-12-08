//! 양조대 틱 (정품 akx TileEntityBrewingStand.c update / n canBrew / o brewPotions). 결과 meta 는 potion.rs 의 정품 표.
//! 정품과 다른 점: 병 꽂힘 표시 (afl 블록 상태 has_bottle_0..2 = meta 1·2·4) 는 바꾸지만 미확인 (정품은 flag 2 로 이웃 갱신 없음 — 같음).

use crate::container::tiles::{self, Pos};
use crate::potion;
use crate::proto::Item;
use crate::server::Server;

/// 두 meta 의 효과 목록이 정품 비교 (List 참조 같음 || equals) 로 같은가
fn same(a: i32, b: i32) -> (bool, bool) {
    let (fa, fb) = (potion::effects_of_meta(a), potion::effects_of_meta(b));
    // 정품 aai.e 는 meta 마다 목록을 캐시하므로 "같은 참조" = 같은 meta 이거나 둘 다 null
    let same_ref = a == b || (fa.is_none() && fb.is_none());
    let equals = match (&fa, &fb) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    };
    (same_ref, equals || (fa.is_some() && fb.is_none()))
}

/// akx.n() canBrew
fn can_brew(items: &[Option<Item>]) -> bool {
    let Some(ing) = items[3].as_ref().filter(|x| x.count > 0) else { return false };
    let Some(k) = potion::ingredient(ing) else { return false };
    for s in items.iter().take(3).flatten() {
        if s.id != 373 {
            continue;
        }
        let m = s.damage as i32;
        let n = potion::brew_result(m, k);
        if !potion::is_splash(m) && potion::is_splash(n) {
            return true;
        }
        let (fa, fb) = (potion::effects_of_meta(m), potion::effects_of_meta(n));
        let same_ref = m == n || (fa.is_none() && fb.is_none());
        // (m <= 0 || a != b) && (a == null || !a.equals(b) && b != null) && m != n
        let a_eq_b = matches!((&fa, &fb), (Some(x), Some(y)) if x == y);
        if (m <= 0 || !same_ref) && (fa.is_none() || (!a_eq_b && fb.is_some())) && m != n {
            return true;
        }
    }
    false
}

/// akx.o() brewPotions
fn brew(items: &mut [Option<Item>]) {
    if !can_brew(items) {
        return;
    }
    let ing = items[3].clone().unwrap();
    let k = potion::ingredient(&ing).unwrap();
    for s in items.iter_mut().take(3) {
        let Some(p) = s.as_mut().filter(|p| p.id == 373) else { continue };
        let m = p.damage as i32;
        let n = potion::brew_result(m, k);
        let (same_ref, eq_or_null) = same(m, n);
        let fa = potion::effects_of_meta(m);
        if (m > 0 && same_ref) || (fa.is_some() && eq_or_null) {
            if !potion::is_splash(m) && potion::is_splash(n) {
                p.damage = n as i16;
            }
        } else if m != n {
            p.damage = n as i16;
        }
    }
    // zw.r() hasContainerItem → 용기 (재료 중엔 없음), 아니면 하나 줄임
    match crate::craft::container_item(ing.id) {
        Some(c) => items[3] = Some(c),
        None => {
            let g = items[3].as_mut().unwrap();
            g.count -= 1;
            if g.count <= 0 {
                items[3] = None;
            }
        }
    }
}

pub fn tick(srv: &mut Server, p: Pos) {
    let bottles = tiles::with(|t| {
        let b = t.map.get_mut(&p)?;
        if b.brew > 0 {
            b.brew -= 1;
            if b.brew == 0 {
                brew(&mut b.items);
                b.dirty = true;
            } else if !can_brew(&b.items) {
                b.brew = 0;
                b.dirty = true;
            } else if b.items[3].as_ref().map(|x| x.id) != Some(b.brew_item) {
                b.brew = 0;
                b.dirty = true;
            }
        } else if can_brew(&b.items) {
            b.brew = 400;
            b.brew_item = b.items[3].as_ref().unwrap().id;
            b.dirty = true;
        }
        // akx.m(): 칸 0..2 에 물약이 있나
        Some((0..3).map(|k| b.items[k].is_some()).collect::<Vec<_>>())
    });
    let Some(bottles) = bottles else { return };
    let st = srv.world.get(p.0, p.1, p.2);
    if st >> 4 != 117 {
        return;
    }
    let meta = bottles.iter().enumerate().fold(0u16, |m, (k, &b)| if b { m | (1 << k) } else { m });
    if st & 7 != meta {
        crate::tick::set_block(srv, p.0, p.1, p.2, (117 << 4) | (st & 8) | meta);
    }
}
