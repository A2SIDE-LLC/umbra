//! ---- blk1165 ---- 1.16.5 모드: 옛 블록(1.8/1.12 번호)도 정품 1.16 캐기 값 (data/dig1165.json — 클라 ver::v1165::dig 와 같은 표, tools/gen_dig1165.py).
//! 전에는 옛 블록이 1.8 도구 표(dig_table)를 써서 네더라이트 도구(1.16 새 아이템)가 맨손 취급 → 돌·광석을 네더라이트 곡괭이로 캐도 드롭이 없었고,
//! 1.9~1.12 블록(콘크리트·유약 테라코타·관찰자·뼈 블록·마그마·셜커 상자·퍼퍼 …)은 표에 도구가 아예 없었다.
//! 정품 (1.16.5 난독 → 공식): ceg$a.h getDestroySpeed · ceg$a.q requiresCorrectToolForDrops · bmb.a(ceh) ItemStack.getDestroySpeed · bmb.b(ceh) isCorrectToolForDrops.

use std::collections::HashMap;
use std::sync::OnceLock;

pub struct Row {
    pub hardness: f32,
    pub need_tool: bool,
    tool: u16,
    pub sound: String,
}

struct Table {
    tools: Vec<(HashMap<String, f32>, Vec<String>)>,
    blocks: HashMap<String, Row>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../../data/dig1165.json")).expect("dig1165.json");
        let tools = v["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| {
                (
                    t["speed"].as_object().map(|m| m.iter().map(|(k, x)| (k.clone(), x.as_f64().unwrap_or(1.0) as f32)).collect()).unwrap_or_default(),
                    t["ok"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
                )
            })
            .collect();
        let blocks = v["blocks"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(k, r)| (k.clone(), Row { hardness: r[0].as_f64().unwrap_or(0.0) as f32, need_tool: r[1].as_i64() == Some(1), tool: r[2].as_u64().unwrap_or(0) as u16, sound: r[3].as_str().unwrap_or("").to_string() }))
                    .collect()
            })
            .unwrap_or_default();
        Table { tools, blocks }
    })
}

/// 서버 블록 id(메타 0 상태)의 정품 1.16 값 — 1.16.5 모드만
pub fn row(id: u16) -> Option<&'static Row> {
    if !super::on() {
        return None;
    }
    let s16 = super::state16(id << 4);
    let (name, _) = super::props_of(s16)?;
    table().blocks.get(name.trim_start_matches("minecraft:"))
}

/// (힘, 캘 수 있나 = !requiresCorrectToolForDrops || isCorrectToolForDrops) — flat::tool 과 같은 꼴
pub fn tool(r: &Row, held: Option<&crate::proto::Item>) -> (f32, bool) {
    let (speed, ok) = &table().tools[r.tool as usize];
    let name = held.and_then(|h| super::held_name16(h.id, h.damage));
    let s = name.as_deref().and_then(|n| speed.get(n)).copied().unwrap_or(1.0);
    let o = !r.need_tool || name.as_deref().is_some_and(|n| ok.iter().any(|x| x == n));
    (s, o)
}

#[cfg(test)]
mod tests {
    #[test]
    fn 옛_블록도_정품_1165_도구() {
        crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
        // 돌(1) + 네더라이트 곡괭이 → 9, 캘 수 있음 / 맨손 → 못 캠
        let pick = crate::flat::item_named("netherite_pickaxe").expect("네더라이트 곡괭이");
        let held = crate::proto::Item::new(pick.id as i16, 1, 0);
        assert_eq!(crate::dig::tool(Some(&held), 1), (9.0, true));
        assert!(crate::dig::can_harvest(Some(&held), 1));
        assert!(!crate::dig::can_harvest(None, 1));
        // 콘크리트(251) + 다이아 곡괭이(278) → 8
        assert_eq!(crate::dig::tool(Some(&crate::proto::Item::new(278, 1, 0)), 251), (8.0, true));
        // 흙(3) 맨손 → 캘 수 있음
        assert!(crate::dig::can_harvest(None, 3));
        // 1.16 단단함 (콘크리트 1.8)
        assert_eq!(super::row(251).map(|r| r.hardness), Some(1.8));
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        assert!(super::row(1).is_none(), "1.8.9 서버는 옛 표");
    }

    /// int1/dig2 대조: 정품 1.16.5 서버는 네더라이트 곡괭이로 돌·콘크리트·관찰자를 캐면 드롭, 우리는 1.8 곡괭이 등급표 탓에 없었다
    #[test]
    fn 네더라이트_곡괭이로_옛_블록_드롭() {
        crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
        let pick = crate::flat::item_named("netherite_pickaxe").expect("네더라이트 곡괭이");
        let held = crate::proto::Item::new(pick.id as i16, 1, 0);
        let ids = |v: Vec<crate::proto::Item>| v.iter().map(|i| i.id).collect::<Vec<_>>();
        assert_eq!(ids(crate::drops::drops(1 << 4, Some(&held), 7)), vec![4], "돌 → 조약돌");
        assert_eq!(ids(crate::drops::drops(251 << 4, Some(&held), 7)), vec![251], "콘크리트");
        assert!(crate::drops::drops(1 << 4, None, 7).is_empty(), "맨손 돌은 없음");
        assert!(crate::drops::drops(251 << 4, Some(&crate::proto::Item::new(277, 1, 0)), 7).is_empty(), "삽으로 콘크리트는 없음");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }
}
