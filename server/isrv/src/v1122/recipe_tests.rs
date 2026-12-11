//! ---- isrv12c ---- 조합법 책 · 1.12 조합 표 · aef 매칭 시험
use super::*;
use crate::craft::{self, Grid};
use crate::ver::{set_current, SrvVer};

fn on12<T>(f: impl FnOnce() -> T) -> T {
    set_current(SrvVer::V1_12_2);
    let r = f();
    set_current(SrvVer::V1_8_9);
    r
}

fn find(slots: &[Option<Item>], n: usize) -> Option<(Item, usize)> {
    craft::find(&Grid { slots, w: n, h: n }, &|_| None)
}

/// Paper 1.12.2 에서 받은 번호 (/recipe give → js 0x31)
#[test]
fn ids_match_paper() {
    on12(|| {
        assert_eq!(craft::tables().book.len(), 443);
        assert_eq!(id_of("stick"), Some(60));
        assert_eq!(id_of("minecraft:diamond_sword"), Some(329));
        assert_eq!(id_of("crafting_table"), Some(360));
        assert_eq!(id_of("yellow_wool"), Some(11));
        // 특수 11개는 숨김 (aku.a 앞 11개)
        assert!((0..11).all(hidden));
        assert!(!hidden(60));
        assert_eq!(id_of("nothing_here"), None);
    });
}

/// 1.12 표로 조합: 판자 4 → 작업대 (번호 360), 다이아 2 + 막대 → 다이아 검 (329)
#[test]
fn crafting_uses_1122_table() {
    on12(|| {
        let p = Some(Item::new(5, 1, 0));
        let (it, k) = find(&[p.clone(), p.clone(), p.clone(), p], 2).unwrap();
        assert_eq!((it.id, it.count, k), (58, 1, 360));
        let d = Some(Item::new(264, 1, 0));
        let s = Some(Item::new(280, 1, 0));
        let g = [None, d.clone(), None, None, d, None, None, s, None];
        let (it, k) = find(&g, 3).unwrap();
        assert_eq!((it.id, k), (276, 329));
        // 아무 판자(메타 무관): 가문비 판자 2개 세로 → 막대 4
        let sp = Some(Item::new(5, 1, 1));
        let (it, k) = find(&[sp.clone(), None, sp, None], 2).unwrap();
        assert_eq!((it.id, it.count, k), (280, 4, 60));
    });
}

/// qm.c()/a(fy): NBT 왕복 · 숨김은 안 들어감 · 모르는 이름 버림
#[test]
fn book_nbt_round_trip() {
    on12(|| {
        let mut b = Book::new();
        b.add(60);
        b.add(360);
        b.add(0); // 숨김 → 안 들어감
        b.shown[60] = true;
        b.gui_open = true;
        let mut c = b.to_nbt();
        assert_eq!(c.list("recipes").len(), 2);
        let back = Book::from_nbt(Some(&c));
        assert!(back.knows(60) && back.knows(360) && !back.knows(0));
        assert!(back.shown[60] && !back.shown[360] && back.gui_open && !back.filter);
        c.set("recipes", crate::nbt::Tag::List(8, vec![crate::nbt::Tag::Str("minecraft:nope".into())]));
        assert!(!Book::from_nbt(Some(&c)).known.iter().any(|x| *x));
        // js 처음: 동작 0 · 열림 · 거르기 · 아는 수 + 번호 · 보여 줄 수 + 번호
        let o = back.init_packet();
        assert_eq!(o.0, vec![0x31, 0, 1, 0, 2, 60, 0xE8, 0x02, 1, 60]);
    });
}

/// aef: 가방 재료로 몇 벌 · 모자라면 거짓
#[test]
fn stacked_matcher() {
    on12(|| {
        let k = id_of("crafting_table").unwrap();
        let all = ingredients(k);
        let mut st = Stacked::default();
        st.account(&Item::new(5, 3, 0));
        assert!(!st.can_craft(&all, None));
        st.account(&Item::new(5, 9, 2));
        let mut list = Vec::new();
        assert!(st.can_craft(&all, Some(&mut list)));
        assert_eq!(list.len(), 4);
        // 판자 12 → 작업대 3 벌
        assert_eq!(st.biggest(&all, None), 3);
        // 다이아 검: 다이아 2 + 막대 1, 막대 없으면 못 함
        let sw = ingredients(id_of("diamond_sword").unwrap());
        let mut st = Stacked::default();
        st.account(&Item::new(264, 5, 0));
        assert!(!st.can_craft(&sw, None));
        st.account(&Item::new(280, 1, 0));
        assert!(st.can_craft(&sw, None));
        assert_eq!(st.biggest(&sw, None), 1);
    });
}
