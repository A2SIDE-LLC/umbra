//! 음 블록 (25, aii BlockNote + alm TileEntityNote).
//!
//! - 전원이 들어오면 악기 소리 + 음 입자. 악기는 **아래 블록의 재질**로 정한다 (aii.a(adm,cj,alz,int,int)).
//! - 우클릭하면 음 높이 +1 (0..24) 하고 소리 (aii.a(adm,cj,alz,wn,cq,...)).
//! - 타일 NBT: id="Music", note(byte). 우리는 powered 도 같이 넣어 이전 상태를 기억한다.
//! - 클라 0x24 처리: `src/tile/mod.rs` block_action 25 = 악기 index(id) + 음(param).

use crate::nbt::{Compound, Tag};
use crate::proto::Out;
use crate::redstone_power as rp;
use crate::server::Server;

pub const NOTE: u16 = 25;

pub fn default_tile(x: i32, y: i32, z: i32) -> Compound {
    let mut c = Compound::new();
    c.set("id", Tag::Str("Music".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    c.set("note", Tag::Byte(0));
    c.set("powered", Tag::Byte(0));
    c
}

fn tile(srv: &Server, x: i32, y: i32, z: i32) -> Compound {
    match crate::tile::get_nbt(srv, x, y, z) {
        Some(c) if c.str("id") == "Music" => c,
        _ => default_tile(x, y, z),
    }
}

/// 아래 블록 재질 → 악기 (aii.a(adm,cj,alz,int,int) 의 getInstrument)
pub fn instrument(srv: &Server, x: i32, y: i32, z: i32) -> (u8, &'static str) {
    let id = srv.world.get(x, y - 1, z) >> 4;
    match id {
        // 돌 계열 (Material.rock)
        1 | 4 | 7 | 16 | 15 | 14 | 21 | 22 | 23 | 24 | 41 | 42 | 43 | 44 | 45 | 48 | 49 | 52 | 56 | 57 | 61 | 62 | 67 | 73 | 74 | 87 | 89 | 97 | 98 | 101 | 108 | 109 | 110 | 112 | 113 | 114 | 116 | 117 | 118 | 120 | 121 | 123 | 124 | 128 | 129 | 133 | 137 | 139 | 145 | 152 | 153 | 155 | 156 | 158 | 168 | 169 | 172 | 173 | 179 => (1, "bd"),
        12 => (2, "snare"),
        20 | 95 | 102 | 160 => (3, "hat"),
        5 | 17 | 25 | 47 | 53 | 54 | 58 | 63 | 64 | 65 | 68 | 72 | 84 | 85 | 96 | 107 | 126 | 134 | 135 | 136 | 143 | 146 | 154 | 163 | 164 | 183 | 184 | 185 | 186 | 187 | 193 | 194 | 195 | 196 | 197 => (4, "bassattack"),
        _ => (0, "harp"),
    }
}

fn play(srv: &Server, x: i32, y: i32, z: i32, note: u8) {
    // alm.a(adm, cj) triggerNote: 위 칸 재질이 공기일 때만
    if crate::randtick::mat(srv.world.get(x, y + 1, z)) != b'a' {
        return;
    }
    let (inst, name) = instrument(srv, x, y, z);
    // S24 Block Action: 첫 바이트 = 악기 번호(0 harp 1 bd 2 snare 3 hat 4 bassattack), 둘째 = 음
    let mut o = Out::id(0x24);
    o.pos(x, y, z).u8(inst).u8(note).varint(NOTE as i32);
    srv.broadcast(o);
    // 서버도 소리 (aii.a(adm,cj,alz,int,int) World.playSoundEffect)
    let pitch = 2f32.powf((note as f32 - 12.0) / 12.0);
    let mut s = Out::id(0x29);
    s.string(&format!("note.{name}")).i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(3.0).u8((pitch * 63.0) as u8);
    srv.broadcast(s);
}

/// aii.a(adm,cj,alz,afh): 전원이 바뀌면 울린다
pub fn neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    if srv.world.get(x, y, z) >> 4 != NOTE {
        return;
    }
    let powered = rp::is_block_powered(srv, x, y, z);
    let mut c = tile(srv, x, y, z);
    let prev = c.boolean("powered");
    if prev != powered {
        if powered {
            play(srv, x, y, z, c.int("note").clamp(0, 24) as u8);
        }
        c.set("powered", Tag::Byte(powered as i8));
        crate::tile::put_nbt(srv, x, y, z, c);
    }
}

/// 우클릭: 음 +1, 소리 (aii.a(adm,cj,alz,wn,...))
pub fn activate(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    if srv.world.get(x, y, z) >> 4 != NOTE {
        return false;
    }
    let mut c = tile(srv, x, y, z);
    let note = ((c.int("note") as i32 + 1) % 25) as i8;
    c.set("note", Tag::Byte(note));
    crate::tile::put_nbt(srv, x, y, z, c);
    play(srv, x, y, z, note as u8);
    true
}

/// aii.a(adm, cj, wn) onBlockClicked (왼클릭): 지금 음을 울리고 stat.noteblockPlayed
pub fn clicked(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) {
    if srv.world.get(x, y, z) >> 4 != NOTE {
        return;
    }
    let c = tile(srv, x, y, z);
    play(srv, x, y, z, c.int("note").clamp(0, 24) as u8);
    srv.add_stat(i, "stat.noteblockPlayed", 1);
}
