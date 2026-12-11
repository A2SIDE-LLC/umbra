//! ---- sdkdx ---- SDK 판 ↔ ABI 판 표와 호환 약속 (docs/lanes/sdkdx.md 「버전 규칙」).
//!
//! - **ABI 판**(`mc_abi`)은 모드와 게임 사이 약속의 번호다. 게임은 받는 ABI 를 **지우지 않는다** — 한 번 받은 판은 계속 받는다.
//!   같은 ABI 판 안에서는 import 를 **더하기만** 한다 (이름·인수·뜻을 바꾸지 않는다). 새 import 를 쓰는 모드는 그것을 아는 게임에서만 링크된다.
//! - **SDK 판**(이 크레이트 판, semver)은 0.x 동안 minor 가 「새 ABI 판이나 깨지는 러스트 API」, patch 가 「고침·더하기」다.
//!   어떤 SDK 판으로 만든 모드든 그 SDK 가 아는 ABI 판 중 하나를 `mc_abi` 로 낸다 — 아래 [`TABLE`].
//! - 모드가 쓰는 ABI 가 게임에 없으면 게임은 그 모드를 켜지 않고 「게임을 업데이트하세요」(SDK 판과 같이)를 보인다.
//!
//! 시험: 클라 `mods::abi` 시험이 이 파일의 [`HOST_ABIS`] 줄을 읽어 게임이 받는 판과 같은지 본다 (바꾸면 둘 다 바꿀 것).

/// 이 SDK 가 낼 수 있는 ABI 판 (오름차순). 게임(클라 `mods::abi::ACCEPTED_ABIS`)과 같아야 한다.
pub const HOST_ABIS: [u32; 6] = [1, 2, 3, 4, 5, 7];

/// ABI 판 하나의 설명
#[derive(Clone, Copy, Debug)]
pub struct Abi {
    /// `mc_abi` 값
    pub abi: u32,
    /// 이 판을 처음 낸 SDK 판
    pub since_sdk: &'static str,
    /// 어떤 매크로로 내나
    pub macro_form: &'static str,
    /// 한 줄 설명
    pub what: &'static str,
}

/// SDK 판 ↔ ABI 판 표 (docs/lanes/sdkdx.md 에 같은 표). 6 은 비어 있다 (v6 은 ABI 판이 아니라 `groups` 매니페스트 칸으로 들어갔다).
pub const TABLE: [Abi; 6] = [
    Abi { abi: 1, since_sdk: "0.1.0", macro_form: "mc189_mod!(T, …)", what: "HUD·키·채팅·설정·틱" },
    Abi { abi: 2, since_sdk: "0.2.0", macro_form: "mc189_mod!(T, abi = 2, …)", what: "+ 인벤토리·엔티티·월드 그리기·모드 화면·채널" },
    Abi { abi: 3, since_sdk: "0.3.0", macro_form: "mc189_mod!(T, abi = 3, …)", what: "+ 자세·모델·카메라·콘텐츠 채널·모드끼리 부르기" },
    Abi { abi: 4, since_sdk: "0.4.0", macro_form: "mc189_mod!(T, abi = 4, …, groups = [..])", what: "+ fx·render·anim·ui2·draw3·caps, groups·depends" },
    Abi { abi: 5, since_sdk: "0.5.0", macro_form: "mc189_mod_v5!(…, common = f)", what: "클라+서버 한 wasm: 블록·아이템·몹·조합법·서버 훅" },
    Abi { abi: 7, since_sdk: "0.5.0", macro_form: "mc189_mod_v5!(abi = 7, …)", what: "v5 + 몸(mc_srv_body)·모드 소리(mc_sound)·서버 팩(mc_srv_pack)" },
];

/// `abi` 를 이 SDK 가 아나
pub const fn known(abi: u32) -> bool {
    let mut i = 0;
    while i < HOST_ABIS.len() {
        if HOST_ABIS[i] == abi {
            return true;
        }
        i += 1;
    }
    false
}

/// `abi` 의 표 줄
pub fn info(abi: u32) -> Option<&'static Abi> {
    TABLE.iter().find(|a| a.abi == abi)
}

/// semver 「a.b.c」 → (a, b, c). 뒤에 `-pre` 같은 꼬리는 버린다. 못 읽으면 None
pub fn parse_ver(s: &str) -> Option<(u32, u32, u32)> {
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    Some((a, b, c))
}

/// SDK 판 `sdk` 로 만든 모드를 SDK 판 `with` 의 소스와 바꿔 써도 되나 (cargo 의 ^ 규칙: 0.x 는 minor 가 같아야, 1 이상은 major 가 같아야)
pub fn sdk_compatible(sdk: &str, with: &str) -> bool {
    match (parse_ver(sdk), parse_ver(with)) {
        (Some((0, b1, _)), Some((0, b2, _))) => b1 == b2,
        (Some((a1, _, _)), Some((a2, _, _))) => a1 == a2 && a1 > 0,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 표와_목록이_같다() {
        let t: alloc::vec::Vec<u32> = TABLE.iter().map(|a| a.abi).collect();
        assert_eq!(t.as_slice(), HOST_ABIS.as_slice());
        for w in HOST_ABIS.windows(2) {
            assert!(w[0] < w[1], "오름차순");
        }
        for a in TABLE {
            assert!(parse_ver(a.since_sdk).is_some());
            // 표의 SDK 판은 이 SDK 판보다 새로울 수 없다
            assert!(parse_ver(a.since_sdk) <= parse_ver(crate::SDK_VERSION), "{} > {}", a.since_sdk, crate::SDK_VERSION);
        }
        assert!(known(5) && known(7) && !known(6) && !known(8));
        assert_eq!(info(4).unwrap().since_sdk, "0.4.0");
    }

    #[test]
    fn 판_규칙() {
        assert_eq!(parse_ver("0.5.0-pre"), Some((0, 5, 0)));
        assert_eq!(parse_ver("1.2"), Some((1, 2, 0)));
        assert!(parse_ver("x").is_none());
        assert!(sdk_compatible("0.5.0", "0.5.3"));
        assert!(!sdk_compatible("0.4.0", "0.5.0"));
        assert!(sdk_compatible("1.0.0", "1.4.0"));
        assert!(!sdk_compatible("1.0.0", "2.0.0"));
    }
}
