//! ---- fix12s-struct ---- 1.12 화석 (정품 azw WorldGenFossils — 1.10). 틀 `fossils/fossil_{spine,skull}_0N(_coal)` 은 실행 때 정품 jar 에서.
//! 사막(ano)·늪(aof) decorate 끝의 nextInt(64) == 0 에서 부른다 (populate.rs). 장식 rand 는 쓰지 않는다 — 청크 씨앗 Random 하나로 전부.

use super::template::{self, Mirror, Place, Rot};
use super::{BB, R};
use crate::WorldAccess;

const BONES: [&str; 8] = ["spine_01", "spine_02", "spine_03", "spine_04", "skull_01", "skull_02", "skull_03", "skull_04"];

/// axw.f(et).a(987234911) Chunk.getRandomWithSeed: Random(seed + (x·x·4987142) + (x·5947611) + (z·z)·4392871 + (z·389711) ^ s) — int 곱은 int 로 넘침
pub fn chunk_random(seed: i64, cx: i32, cz: i32, s: i64) -> R {
    let a = cx.wrapping_mul(cx).wrapping_mul(4987142) as i64;
    let b = cx.wrapping_mul(5947611) as i64;
    let c = (cz.wrapping_mul(cz) as i64).wrapping_mul(4392871);
    let d = cz.wrapping_mul(389711) as i64;
    R::new(seed.wrapping_add(a).wrapping_add(b).wrapping_add(c).wrapping_add(d) ^ s)
}

/// azw.b(amu, Random, et) — `x`·`z` = decorate 자리 (청크 모서리). 틀이 없으면 아무것도 안 함 (기록은 template::get 이 한 번)
pub fn generate<W: WorldAccess>(w: &mut W, seed: i64, x: i32, z: i32) -> bool {
    let (cx, cz) = (x >> 4, z >> 4);
    let mut r = chunk_random(seed, cx, cz, 987234911);
    let rot = Rot::random(&mut r);
    let k = r.next_int_n(BONES.len() as i32) as usize;
    let (Some(bone), Some(coal)) = (template::get(&format!("fossils/fossil_{}", BONES[k])), template::get(&format!("fossils/fossil_{}_coal", BONES[k]))) else {
        return false;
    };
    let bb = BB::new(cx << 4, 0, cz << 4, (cx << 4) + 15, 256, (cz << 4) + 15);
    let mut place = Place { rot, bb: Some(bb), ..Default::default() };
    let sz = bone.size_t(rot);
    let i = r.next_int_n(16 - sz.0);
    let j = r.next_int_n(16 - sz.2);
    let mut h = 256;
    // 정품 그대로 두 고리 모두 size.x (p())
    for a in 0..sz.0 {
        for b in 0..sz.0 {
            h = h.min(w.height(x + a + i, z + b + j));
        }
    }
    let y = (h - 15 - r.next_int_n(10)).max(10);
    let p = template::zero_pos((x + i, y, z + j), Mirror::None, rot, bone.size.0, bone.size.2);
    place.integrity = 0.9;
    bone.place(w, p, &place, Some(&mut r));
    place.integrity = 0.1;
    coal.place(w, p, &place, Some(&mut r));
    true
}
