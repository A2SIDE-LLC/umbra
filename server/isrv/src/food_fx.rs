//! 음식을 다 먹었을 때 붙는 물약 효과 — 정품 zs.c(zx, adm, wn) onFoodEaten (zw 등록의 a(id, 초, 세기, 확률)),
//! zt ItemAppleGold.c (황금 사과: 흡수 2400틱, 마법(meta>0) 이면 재생 V 600·저항 6000·화염 저항 6000, 아니면 zs.c 의 재생 II 5초),
//! zp ItemFishFood.c (복어 meta 3: 독 IV 1200·허기 III 300·멀미 II 300 다음 zs.c).
//! 정품과 다른 점: 확률 굴림은 세계 난수 adm.s.nextFloat() 대신 서버 xorshift (값 순서 비트 일치 아님 — 확률 1.0 은 늘 참이라 같음).

use crate::potion::Effect;
use crate::proto::Item;
use crate::server::Server;

/// zw 등록의 zs.a(int 물약, int 초, int 세기, float 확률) — (효과, 초, 세기, 확률)
fn food_potion(id: i16) -> Option<(i32, i32, i32, f32)> {
    Some(match id {
        // golden_apple: .a(pe.l.H, 5, 1, 1.0F) 재생 II 5초 (zw.java:556)
        322 => (10, 5, 1, 1.0),
        // chicken: .a(pe.s.H, 30, 0, 0.3F) (zw.java:600)
        365 => (17, 30, 0, 0.3),
        // rotten_flesh: .a(pe.s.H, 30, 0, 0.8F) (zw.java:602)
        367 => (17, 30, 0, 0.8),
        // spider_eye: .a(pe.u.H, 5, 0, 1.0F) (zw.java:610)
        375 => (19, 5, 0, 1.0),
        // poisonous_potato: .a(pe.u.H, 5, 0, 0.6F) (zw.java:629)
        394 => (19, 5, 0, 0.6),
        _ => return None,
    })
}

fn fx(id: i32, dur: i32, amp: i32) -> Effect {
    // new pf(id, dur, amp): ambient false, showParticles true
    Effect { id, amp, dur, ambient: false, particles: true }
}

/// zs.c(zx, adm, wn) — zs.b onItemUseFinish 에서 허기(zr.a) 다음에 부른다
pub fn on_food_eaten(srv: &mut Server, i: usize, it: &Item) {
    match it.id {
        // zt.c: 흡수 먼저, 마법이면 셋 (zs.c 안 부름), 아니면 super.c
        322 => {
            crate::potion::add(srv, i, fx(22, 2400, 0));
            if it.damage > 0 {
                crate::potion::add(srv, i, fx(10, 600, 4));
                crate::potion::add(srv, i, fx(11, 6000, 0));
                crate::potion::add(srv, i, fx(12, 6000, 0));
                return;
            }
        }
        // zp.c: 복어 (zp.a.d = meta 3)
        349 if it.damage == 3 => {
            crate::potion::add(srv, i, fx(19, 1200, 3));
            crate::potion::add(srv, i, fx(17, 300, 2));
            crate::potion::add(srv, i, fx(9, 300, 1));
        }
        _ => {}
    }
    // zs.c: l > 0 && s.nextFloat() < o 이면 new pf(l, m × 20, n)
    if let Some((pid, secs, amp, prob)) = food_potion(it.id) {
        let r = (srv.rand() >> 40) as f32 / (1u64 << 24) as f32;
        if r < prob {
            crate::potion::add(srv, i, fx(pid, secs * 20, amp));
        }
    }
}
