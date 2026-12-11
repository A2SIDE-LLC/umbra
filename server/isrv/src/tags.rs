//! ---- iscmd ---- 엔티티 태그 (1.9+ `Tags`). 정품 1.12.2 vg.aH (Set<String> = Sets.newHashSet()) · vg.a(String)/b(String)/T() ·
//! vg.e(fy) 1316 `Tags` 쓰기 · vg.f(fy) 1405 읽기. 1.13+ 도 같은 칸(Entity.tags, HashSet)이다.
//!
//! isrv 는 플레이어 `extra`·몹 `nbt_extra` 에 읽은 NBT 를 통째로 들고 다시 쓰므로, 태그는 그 안의 `Tags` 목록에 바로 둔다
//! (저장·읽기·/summon {Tags:[…]} 가 저절로 따라온다). 목록 순서는 늘 정품 HashSet 순회 순서로 맞춰 둔다 —
//! 정품은 `Tags` 를 HashSet 순회로 쓰고 `scoreboard players tag … list`·`/tag … list` 도 그 순서로 보인다.
//! 미확인: HashSet 은 줄지 않으므로 정품 칸 수는 「지금까지 가장 많았던 개수」로 정해진다 — 여기서는 지금 개수로 정한다
//! (태그를 많이 넣었다 지운 뒤에만 순서가 다를 수 있다). 수레·보트·아이템(Target::Other)은 태그 칸이 없다 (미구현).

use crate::cmd_sel::Target;
use crate::nbt::{Compound, Tag};
use crate::server::Server;

/// 정품 vg.a(String): 1024 개 이상이면 거짓
pub const MAX: usize = 1024;

/// Java String.hashCode (UTF-16 단위)
pub fn java_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for u in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as i32);
    }
    h
}

/// java.util.HashMap 순회 순서: 칸 = (h ^ h>>>16) & (cap-1), 칸이 같으면 넣은 차례. cap 은 16 에서 시작해 개수 > cap*0.75 면 두 배
pub fn hashset_order(items: &mut Vec<String>) {
    let n = items.len();
    let mut cap = 16usize;
    while n as f64 > cap as f64 * 0.75 {
        cap *= 2;
    }
    let idx = |s: &str| {
        let h = java_hash(s);
        ((h ^ ((h as u32) >> 16) as i32) as u32 as usize) & (cap - 1)
    };
    // 안정 정렬 — 같은 칸 안은 넣은 차례 그대로
    items.sort_by_key(|s| idx(s));
}

fn store(srv: &Server, t: Target) -> Option<&Compound> {
    match t {
        Target::Player(i) => Some(&srv.players[i].extra),
        Target::Mob(i) => Some(&srv.mobs.list[i].nbt_extra),
        // ---- iscmd ---- 갑옷 거치대 (aqa.addTag 는 모든 엔티티 — 수레·보트·아이템은 isrv 칸이 없어 미확인)
        Target::Other(e) => srv.dims.here.stands.iter().find(|s| s.eid == e).map(|s| &s.nbt_extra),
    }
}

fn store_mut(srv: &mut Server, t: Target) -> Option<&mut Compound> {
    match t {
        Target::Player(i) => Some(&mut srv.players[i].extra),
        Target::Mob(i) => Some(&mut srv.mobs.list[i].nbt_extra),
        Target::Other(e) => srv.dims.here.stands.iter_mut().find(|s| s.eid == e).map(|s| &mut s.nbt_extra),
    }
}

/// 정품 vg.T(): 태그들 (HashSet 순회 순서)
pub fn get(srv: &Server, t: Target) -> Vec<String> {
    let Some(c) = store(srv, t) else { return Vec::new() };
    c.list("Tags").iter().filter_map(|t| t.str().map(|s| s.to_string())).collect()
}

/// 태그 칸이 있는 대상인가 (Target::Other 는 없다)
pub fn supported(t: Target) -> bool {
    // Other 는 store() 가 None 이면 저절로 빠진다 (거치대만 칸이 있다)
    let _ = t;
    true
}

fn put(srv: &mut Server, t: Target, mut v: Vec<String>) {
    hashset_order(&mut v);
    if let Some(c) = store_mut(srv, t) {
        if v.is_empty() {
            // vg.e(fy): 비어 있으면 Tags 를 안 쓴다
            c.remove("Tags");
        } else {
            c.set("Tags", Tag::List(8, v.into_iter().map(Tag::Str).collect()));
        }
    }
}

/// 정품 vg.a(String): 1024 개 이상이면 거짓, 아니면 넣고 참 (이미 있어도 참 — 1.12.2 vg.java:149)
pub fn add(srv: &mut Server, t: Target, tag: &str) -> bool {
    if store(srv, t).is_none() {
        return false;
    }
    let mut v = get(srv, t);
    if v.len() >= MAX {
        return false;
    }
    if !v.iter().any(|x| x == tag) {
        v.push(tag.to_string());
    }
    put(srv, t, v);
    true
}

/// 1.13+ Entity.addTag: 이미 있거나 1024 개면 거짓 (1.16.5 Entity.addTag `tags.size() >= 1024 ? false : tags.add(tag)`)
pub fn add13(srv: &mut Server, t: Target, tag: &str) -> bool {
    if store(srv, t).is_none() {
        return false;
    }
    let v = get(srv, t);
    if v.len() >= MAX || v.iter().any(|x| x == tag) {
        return false;
    }
    add(srv, t, tag)
}

/// 정품 vg.b(String) Set.remove
pub fn remove(srv: &mut Server, t: Target, tag: &str) -> bool {
    let mut v = get(srv, t);
    let n = v.len();
    v.retain(|x| x != tag);
    if v.len() == n {
        return false;
    }
    put(srv, t, v);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_hash_matches() {
        // "a".hashCode() = 97, "ab" = 3105, "hello" = 99162322
        assert_eq!(java_hash("a"), 97);
        assert_eq!(java_hash("ab"), 3105);
        assert_eq!(java_hash("hello"), 99162322);
    }
    #[test]
    fn hashset_order_buckets() {
        // HashSet 에 b, a, c 를 넣으면 순회는 a(97&15=1) b(2) c(3)
        let mut v = vec!["b".to_string(), "a".to_string(), "c".to_string()];
        hashset_order(&mut v);
        assert_eq!(v, ["a", "b", "c"]);
        // 같은 칸(97 과 113='q': 113&15=1)은 넣은 차례
        let mut v = vec!["q".to_string(), "a".to_string()];
        hashset_order(&mut v);
        assert_eq!(v, ["q", "a"]);
    }
}
