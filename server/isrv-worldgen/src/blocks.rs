//! 블록 번호·재질 분류. 상태 = id<<4 | meta.

pub use crate::blocks_table::{FULL, FULLBLOCK, NORMAL, OPACITY, OPAQUE};

pub const AIR: u16 = 0;
pub const STONE: u16 = 1;
pub const GRASS: u16 = 2;
pub const DIRT: u16 = 3;
pub const COBBLESTONE: u16 = 4;
pub const PLANKS: u16 = 5;
pub const SAPLING: u16 = 6;
pub const BEDROCK: u16 = 7;
pub const FLOWING_WATER: u16 = 8;
pub const WATER: u16 = 9;
pub const FLOWING_LAVA: u16 = 10;
pub const LAVA: u16 = 11;
pub const SAND: u16 = 12;
pub const GRAVEL: u16 = 13;
pub const GOLD_ORE: u16 = 14;
pub const IRON_ORE: u16 = 15;
pub const COAL_ORE: u16 = 16;
pub const LOG: u16 = 17;
pub const LEAVES: u16 = 18;
pub const LAPIS_ORE: u16 = 21;
pub const SANDSTONE: u16 = 24;
pub const WEB: u16 = 30;
pub const TALLGRASS: u16 = 31;
pub const DEADBUSH: u16 = 32;
pub const YELLOW_FLOWER: u16 = 37;
pub const RED_FLOWER: u16 = 38;
pub const BROWN_MUSHROOM: u16 = 39;
pub const RED_MUSHROOM: u16 = 40;
pub const STONE_SLAB: u16 = 44;
pub const MOSSY_COBBLESTONE: u16 = 48;
pub const OBSIDIAN: u16 = 49;
pub const TORCH: u16 = 50;
pub const MOB_SPAWNER: u16 = 52;
pub const CHEST: u16 = 54;
pub const DIAMOND_ORE: u16 = 56;
pub const REDSTONE_ORE: u16 = 73;
pub const SNOW_LAYER: u16 = 78;
pub const ICE: u16 = 79;
pub const SNOW: u16 = 80;
pub const CACTUS: u16 = 81;
pub const CLAY: u16 = 82;
pub const REEDS: u16 = 83;
pub const PUMPKIN: u16 = 86;
pub const NETHERRACK: u16 = 87;
pub const SOUL_SAND: u16 = 88;
pub const GLOWSTONE: u16 = 89;
pub const MONSTER_EGG: u16 = 97;
pub const BROWN_MUSHROOM_BLOCK: u16 = 99;
pub const RED_MUSHROOM_BLOCK: u16 = 100;
pub const MELON_BLOCK: u16 = 103;
pub const VINE: u16 = 106;
pub const MYCELIUM: u16 = 110;
pub const WATERLILY: u16 = 111;
pub const NETHER_BRICK: u16 = 112;
pub const END_STONE: u16 = 121;
pub const COCOA: u16 = 127;
pub const EMERALD_ORE: u16 = 129;
pub const QUARTZ_ORE: u16 = 153;
pub const STAINED_HARDENED_CLAY: u16 = 159;
pub const LEAVES2: u16 = 161;
pub const LOG2: u16 = 162;
pub const HARDENED_CLAY: u16 = 172;
pub const PACKED_ICE: u16 = 174;
pub const DOUBLE_PLANT: u16 = 175;
pub const RED_SANDSTONE: u16 = 179;
pub const STONE_SLAB2: u16 = 182;

#[inline]
pub const fn st(id: u16, meta: u16) -> u16 {
    id << 4 | meta
}
#[inline]
pub const fn id_of(s: u16) -> u16 {
    s >> 4
}
#[inline]
pub const fn meta_of(s: u16) -> u16 {
    s & 15
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mat {
    Air,
    Water,
    Lava,
    Leaves,
    Plants,
    Vine,
    Snow,
    CraftedSnow,
    Ice,
    PackedIce,
    Sand,
    Ground,
    Grass,
    Rock,
    Wood,
    Cactus,
    Gourd,
    Clay,
    Web,
    Circuits,
    Fire,
    Portal,
    Carpet,
    Other,
}

pub fn material(id: u16) -> Mat {
    match id {
        0 => Mat::Air,
        8 | 9 => Mat::Water,
        10 | 11 => Mat::Lava,
        18 | 161 => Mat::Leaves,
        6 | 37 | 38 | 39 | 40 | 59 | 83 | 104 | 105 | 111 | 115 | 127 | 141 | 142 => Mat::Plants,
        31 | 32 | 106 | 175 => Mat::Vine,
        78 => Mat::Snow,
        80 => Mat::CraftedSnow,
        79 => Mat::Ice,
        174 => Mat::PackedIce,
        12 | 13 | 88 => Mat::Sand,
        3 | 60 => Mat::Ground,
        2 | 110 => Mat::Grass,
        5 | 17 | 162 | 47 | 53 | 54 | 58 | 63 | 64 | 68 | 72 | 85 | 96 | 107 | 125 | 126 | 134 | 135 | 136 | 143 | 146 | 151 | 163 | 164 | 178 | 183..=197 | 99 | 100 | 25 | 84 => Mat::Wood,
        81 => Mat::Cactus,
        86 | 91 | 103 => Mat::Gourd,
        82 => Mat::Clay,
        30 => Mat::Web,
        27 | 28 | 50 | 55 | 66 | 69 | 75 | 76 | 77 | 93 | 94 | 131 | 132 | 149 | 150 | 157 => Mat::Circuits,
        171 => Mat::Carpet,
        51 => Mat::Fire,
        90 | 119 => Mat::Portal,
        _ => Mat::Rock,
    }
}

impl Mat {
    #[inline]
    pub fn blocks_movement(self) -> bool {
        !matches!(self, Mat::Air | Mat::Water | Mat::Lava | Mat::Plants | Mat::Vine | Mat::Snow | Mat::Circuits | Mat::Fire | Mat::Portal | Mat::Web | Mat::Carpet)
    }
    #[inline]
    pub fn is_solid(self) -> bool {
        !matches!(self, Mat::Air | Mat::Water | Mat::Lava | Mat::Plants | Mat::Vine | Mat::Snow | Mat::Circuits | Mat::Fire | Mat::Portal | Mat::Carpet)
    }
    #[inline]
    pub fn is_liquid(self) -> bool {
        matches!(self, Mat::Water | Mat::Lava)
    }
    #[inline]
    pub fn is_replaceable(self) -> bool {
        matches!(self, Mat::Air | Mat::Water | Mat::Lava | Mat::Vine | Mat::Snow | Mat::Fire)
    }
}

#[inline]
pub fn mat_of(s: u16) -> Mat {
    material(id_of(s))
}

/// 블록 하나의 빛 불투명도 (높이표 계산용)
#[inline]
pub fn opacity(s: u16) -> u8 {
    OPACITY[(id_of(s) & 255) as usize]
}
#[inline]
pub fn is_opaque_cube(s: u16) -> bool {
    OPAQUE[(id_of(s) & 255) as usize]
}
#[inline]
pub fn is_full_cube(s: u16) -> bool {
    FULL[(id_of(s) & 255) as usize]
}
#[inline]
pub fn is_normal_cube(s: u16) -> bool {
    NORMAL[(id_of(s) & 255) as usize]
}
/// afh.o() — fullBlock (나무 잎 덮어쓰기·버섯 받침 판정)
#[inline]
pub fn is_full_block(s: u16) -> bool {
    FULLBLOCK[(id_of(s) & 255) as usize]
}
