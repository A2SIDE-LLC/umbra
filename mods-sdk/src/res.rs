//! (v3) 자원 묶음 `mc189-res` — A3 mods-v3-abi.md §1 표·claude/mods-v3-model src/mods/res.rs 그대로.
//!
//! 섹션: `u32 개수 (LE)` 다음 항목마다 `u8 이름길이` · 이름 · `u32 길이 (LE)` · 바이트.
//! 이름 1..=64 바이트 `a-z 0-9 _ . / -`, `..` 없음, `/`·`.` 로 시작·끝나기 없음, `.png`·`.json`·`.ogg`(v4 `fx::sound_*`).
//! 항목 512개·섹션 8 MiB 까지. 묶음은 [`mc189_res!`](crate::mc189_res) 로 빌드 때 만들고(이름 규칙·크기는 빌드가 막는다),
//! 실행 때는 [`image`]·[`model`] 로 이름으로 연다. PNG 한 변 512·JSON 의 ModelFileV1 검사는 호스트가 올릴 때 한다.
use crate::sys;

/// ---- RTM-B ---- 64 → 512 (클라 src/mods/res.rs MAX_ENTRIES 와 같이 — RTM-A 레인도 같은 값)
pub const MAX_ENTRIES: usize = 512;
pub const MAX_TOTAL: usize = 8 << 20;
pub const MAX_NAME: usize = 64;

/// 묶음의 PNG 를 그림 핸들로 (`image_load` 와 같은 칸). 없거나 실패면 `None`.
pub fn image(name: &str) -> Option<i32> {
    let h = unsafe { sys::res_image(name.as_ptr() as u32, name.len() as u32) };
    (h >= 0).then_some(h)
}

/// 묶음의 ModelFileV1 JSON 을 모델 핸들로 (`tex` = 그림 핸들). 없거나 실패면 `None`.
pub fn model(name: &str, tex: i32) -> Option<i32> {
    let h = unsafe { sys::res_model(name.as_ptr() as u32, name.len() as u32, tex) };
    (h >= 0).then_some(h)
}

/// A3 `res::valid_name` 과 같은 규칙 + 확장자 (빌드 때 검사용 const fn).
pub const fn valid_name(name: &str) -> bool {
    let b = name.as_bytes();
    let n = b.len();
    if n == 0 || n > MAX_NAME || b[0] == b'/' || b[0] == b'.' || b[n - 1] == b'/' || b[n - 1] == b'.' {
        return false;
    }
    let mut i = 0;
    while i < n {
        let c = b[i];
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'.' || c == b'/' || c == b'-') {
            return false;
        }
        if c == b'.' && i + 1 < n && b[i + 1] == b'.' {
            return false;
        }
        i += 1;
    }
    // ---- mods v5 5단계 ---- 클라 자원 읽개(src/mods/res.rs)가 받는 .glb·.bbmodel(v4 애니 모델)도 (몹·블록 모양이 이름으로 찾는다)
    ends_with(b, b".png") || ends_with(b, b".json") || ends_with(b, b".ogg") || ends_with(b, b".glb") || ends_with(b, b".bbmodel")
}

const fn ends_with(b: &[u8], s: &[u8]) -> bool {
    if b.len() < s.len() {
        return false;
    }
    let mut i = 0;
    while i < s.len() {
        if b[b.len() - s.len() + i] != s[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// 섹션 길이. 규칙 밖이면 빌드가 멈춘다 (const panic).
pub const fn bundle_len(items: &[(&str, &[u8])]) -> usize {
    assert!(items.len() <= MAX_ENTRIES, "mc189-res: 항목 512개까지");
    let mut n = 4;
    let mut i = 0;
    while i < items.len() {
        assert!(valid_name(items[i].0), "mc189-res: 이름 규칙 밖 (a-z 0-9 _ . / -, 64바이트, .png/.json/.ogg/.glb/.bbmodel)");
        let mut j = 0;
        while j < i {
            assert!(!eq(items[i].0.as_bytes(), items[j].0.as_bytes()), "mc189-res: 같은 이름 두 번");
            j += 1;
        }
        n += 1 + items[i].0.len() + 4 + items[i].1.len();
        i += 1;
    }
    assert!(n <= MAX_TOTAL, "mc189-res: 섹션 8 MiB 까지");
    n
}

const fn eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// 섹션 본문 (`N` = [`bundle_len`]).
pub const fn bundle<const N: usize>(items: &[(&str, &[u8])]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut p = put32(&mut out, 0, items.len() as u32);
    let mut i = 0;
    while i < items.len() {
        let name = items[i].0.as_bytes();
        out[p] = name.len() as u8;
        p += 1;
        p = copy(&mut out, p, name);
        p = put32(&mut out, p, items[i].1.len() as u32);
        p = copy(&mut out, p, items[i].1);
        i += 1;
    }
    assert!(p == N);
    out
}

const fn put32<const N: usize>(out: &mut [u8; N], p: usize, v: u32) -> usize {
    let b = v.to_le_bytes();
    out[p] = b[0];
    out[p + 1] = b[1];
    out[p + 2] = b[2];
    out[p + 3] = b[3];
    p + 4
}

const fn copy<const N: usize>(out: &mut [u8; N], mut p: usize, src: &[u8]) -> usize {
    let mut i = 0;
    while i < src.len() {
        out[p] = src[i];
        p += 1;
        i += 1;
    }
    p
}

/// 자원 묶음을 wasm 커스텀 섹션 `mc189-res` 로 넣는다 (모드 하나에 한 번).
/// ```ignore
/// mc189_res!("hat.png" => include_bytes!("hat.png"), "hat.json" => include_bytes!("hat.json"));
/// ```
#[macro_export]
macro_rules! mc189_res {
    ($($name:literal => $bytes:expr),* $(,)?) => {
        const _: () = {
            const ITEMS: &[(&str, &[u8])] = &[$(($name, $bytes as &[u8])),*];
            const N: usize = $crate::res::bundle_len(ITEMS);
            // #[used] 없이: 붙이면 같은 바이트가 데이터 구역에도 한 벌 더 들어간다 (wasm32, 섹션은 그대로 남음)
            #[link_section = "mc189-res"]
            static RES: [u8; N] = $crate::res::bundle::<N>(ITEMS);
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 이름_규칙은_a3_와_같다() {
        assert!(valid_name("hat.png") && valid_name("models/kart.json") && valid_name("a-b_c.png") && valid_name("sfx/zap.ogg"));
        assert!(valid_name("mob.bbmodel") && valid_name("m/kart.glb"));
        for bad in ["", "Hat.png", "a b.png", "../x.png", "a..b.png", "/x.png", ".x.png", "x.txt", "x.png/", "가.png"] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert!(!valid_name(&alloc::format!("{}.png", "a".repeat(61))));
        assert!(valid_name(&alloc::format!("{}.png", "a".repeat(60))));
    }

    #[test]
    fn 섹션_배치() {
        const ITEMS: &[(&str, &[u8])] = &[("a.png", &[1u8, 2] as &[u8]), ("b.json", b"{}" as &[u8])];
        const N: usize = bundle_len(ITEMS);
        let b = bundle::<N>(ITEMS);
        assert_eq!(N, 4 + (1 + 5 + 4 + 2) + (1 + 6 + 4 + 2));
        assert_eq!(&b[..4], &2u32.to_le_bytes());
        assert_eq!(&b[4..10], b"\x05a.png");
        assert_eq!(&b[10..16], &[2, 0, 0, 0, 1, 2]);
        assert_eq!(&b[16..], b"\x06b.json\x02\x00\x00\x00{}");
    }
}
