//! 창 시험 도우미 (tests/craft.rs, tests/magic.rs): 받은 창 패킷 기록 + 클릭/열기/닫기
#![allow(dead_code)]
use crate::common::Bot;
use mc189_isrv::proto::{Buf, Item, Out};
use mc189_isrv::{NewWorld, Options};
use std::collections::HashMap;

pub fn flat(dir: &std::path::Path, mode: i32) -> Options {
    let mut o = Options::new(dir);
    o.create = Some(NewWorld { name: "조합".into(), seed: 42, game_mode: mode, hardcore: false, cheats: true, generator: "flat".into(), generator_options: String::new(), map_features: false, difficulty: 2 });
    o.view_distance = 4;
    o.host = Some("host".into());
    o
}

/// 받은 창 패킷(S2D·S30·S2F·S31·S32·S11)을 모아 보는 기록
#[derive(Default)]
pub struct Wins {
    pub at: usize,
    pub open: Option<(u8, String, u8)>,
    pub slots: HashMap<u8, Vec<Option<Item>>>,
    pub cursor: Option<Item>,
    pub props: HashMap<(u8, i16), i16>,
    pub confirms: Vec<(u8, i16, bool)>,
    pub orbs: Vec<(i32, i16)>,
    pub closed: u32,
}

impl Wins {
    pub fn scan(&mut self, bot: &Bot) {
        while self.at < bot.log.len() {
            let p = &bot.log[self.at];
            self.at += 1;
            let mut b = Buf::new(p);
            match b.varint().unwrap() {
                0x2D => {
                    let id = b.u8().unwrap();
                    let ty = b.string(32).unwrap();
                    let _title = b.string(32767).unwrap();
                    let n = b.u8().unwrap();
                    self.open = Some((id, ty, n));
                }
                0x2E => self.closed += 1,
                0x30 => {
                    let w = b.u8().unwrap();
                    let n = b.i16().unwrap();
                    let v = (0..n).map(|_| b.slot().unwrap()).collect();
                    self.slots.insert(w, v);
                }
                0x2F => {
                    let w = b.i8().unwrap();
                    let s = b.i16().unwrap();
                    let it = b.slot().unwrap();
                    if w == -1 && s == -1 {
                        self.cursor = it;
                    } else if let Some(v) = self.slots.get_mut(&(w as u8)) {
                        if (s as usize) < v.len() {
                            v[s as usize] = it;
                        }
                    }
                }
                0x31 => {
                    let w = b.u8().unwrap();
                    let k = b.i16().unwrap();
                    let v = b.i16().unwrap();
                    self.props.insert((w, k), v);
                }
                0x32 => {
                    let w = b.u8().unwrap();
                    let a = b.i16().unwrap();
                    let ok = b.bool().unwrap();
                    self.confirms.push((w, a, ok));
                }
                0x11 => {
                    let eid = b.varint().unwrap();
                    let _ = (b.i32().unwrap(), b.i32().unwrap(), b.i32().unwrap());
                    self.orbs.push((eid, b.i16().unwrap()));
                }
                _ => {}
            }
        }
    }
    pub fn get(&self, w: u8, s: usize) -> Option<Item> {
        self.slots.get(&w).and_then(|v| v.get(s).cloned()).flatten()
    }
}

pub struct T {
    pub bot: Bot,
    pub w: Wins,
    pub action: i16,
}

impl T {
    pub fn pump(&mut self, secs: f64) {
        self.bot.pump(secs);
        self.w.scan(&self.bot);
    }
    pub fn wait(&mut self, secs: f64, mut f: impl FnMut(&Wins) -> bool) -> bool {
        let w = &mut self.w;
        self.bot.until(secs, |b| {
            w.scan(b);
            f(w)
        })
    }
    /// C0E 클릭. claimed = 정품 클라가 자기 slotClick 결과로 보낼 값. 서버 S32 수락 여부를 돌려준다.
    pub fn click(&mut self, win: u8, slot: i16, button: u8, mode: u8, claimed: Option<Item>) -> bool {
        self.action += 1;
        let a = self.action;
        let mut o = Out::id(0x0E);
        o.u8(win).i16(slot).u8(button).i16(a).u8(mode).slot(claimed.as_ref());
        self.bot.send(o);
        assert!(self.wait(3.0, |w| w.confirms.iter().any(|c| c.1 == a)), "S32 확인 없음 (창 {win} 칸 {slot})");
        // 확인 뒤 따라오는 S2F 를 마저 받는다
        self.pump(0.1);
        let ok = self.w.confirms.iter().find(|c| c.1 == a).unwrap().2;
        if !ok {
            let mut o = Out::id(0x0F);
            o.u8(win).i16(a).bool(true);
            self.bot.send(o);
            self.pump(0.1);
        }
        ok
    }
    /// 일반 클릭: claimed = 그 칸에 있던 것
    pub fn pick(&mut self, win: u8, slot: i16, button: u8) -> bool {
        let had = self.w.get(win, slot as usize);
        self.click(win, slot, button, 0, had)
    }
    /// C10 크리에이티브 칸 설정 → 서버가 창 0 S2F 로 돌려줄 때까지
    pub fn give(&mut self, slot: i16, v: Option<Item>) {
        self.bot.creative_slot(slot, v.clone());
        assert!(self.wait(3.0, |w| w.get(0, slot as usize) == v), "크리에이티브 칸 {slot}");
    }
    pub fn close(&mut self, win: u8) {
        let mut o = Out::id(0x0D);
        o.u8(win);
        self.bot.send(o);
        self.pump(0.2);
    }
    /// 블록 우클릭 → S2D
    pub fn open(&mut self, x: i32, y: i32, z: i32, ty: &str) -> (u8, u8) {
        self.w.open = None;
        self.bot.place(x, y, z, 1, None);
        let ty2 = ty.to_string();
        assert!(self.wait(3.0, |w| w.open.as_ref().is_some_and(|o| o.1 == ty2)), "{ty} 창이 안 열림: {:?} {:?}", self.w.open, self.bot.log.iter().rev().take(15).map(|p| p[0]).collect::<Vec<_>>());
        let (id, _, n) = self.w.open.clone().unwrap();
        assert!(self.wait(3.0, |w| w.slots.get(&id).is_some_and(|v| v.len() >= n as usize + 36)), "S30 없음");
        (id, n)
    }
}

pub fn join(port: u16) -> T {
    join_as(port, "host")
}

pub fn join_as(port: u16, name: &str) -> T {
    let mut bot = Bot::join(port, name);
    assert!(bot.until(10.0, |b| b.chunks.len() >= 81));
    let mut t = T { bot, w: Wins::default(), action: 0 };
    t.pump(0.2);
    t
}

pub fn it(id: i16, n: i8, d: i16) -> Option<Item> {
    Some(Item::new(id, n, d))
}

