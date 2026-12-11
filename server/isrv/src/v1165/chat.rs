//! ---- s1165b ---- 채팅 패킷(1.12 ij → 1.16 pb ClientboundChatPacket: 글 JSON · byte 종류 · UUID 보낸이) 정품 1.16.5 맞춤.
//!
//! isrv 게임 코드는 1.8 본문이라 채팅 위치를 거의 늘 0 으로 쓴다. 정품 1.16.5 는 종류(no ChatType)를 이렇게 고른다:
//! - CHAT(0) + 보낸이 UUID: 플레이어 채팅 `chat.type.text` (ServerGamePacketListenerImpl.handleChat → PlayerList.a(nr, no.a, uuid)),
//!   `/say` `chat.type.announcement` (vb SayCommand), `/me` `chat.type.emote` (wq EmoteCommands), 
//! - SYSTEM(1) + 보낸이 UUID: 팀 `chat.type.team.text/sent` (yp — iscmd2 정품 대조로 고침)
//! - SYSTEM(1) + 빈 UUID: 명령 피드백(db.a/b sendSuccess·sendFailure → aah.a(nr, uuid) → SYSTEM), tellraw, 들어옴·나감·죽음·발전 과제 알림
//! - SYSTEM(1) + 보낸이 UUID: `/msg` 받는 쪽 `commands.message.display.incoming` (wv MsgCommand)
//! - GAME_INFO(2): 그대로 (액션바)
//! 글은 1.16 nr.a.a(nr) 직렬화 꼴로: 성분 자리의 맨 글자("…")는 `{"text":"…"}` 객체 (1.8 은 꾸밈 없는 글 성분을 맨 글자로 줄임),
//! `with` 인자 안의 맨 글자는 그대로 (1.16 도 인자를 String 으로 들고 있으면 맨 글자). 1.8 꼴 hoverEvent `show_entity`
//! `value` (`{name:"…",id:"…",type:"…"}` 글)는 1.16 `contents` `{type, id, name}` 으로 (1.16 클라는 type 이 없으면 돼지로 읽음).

use serde_json::{json, Value};

fn is_chat_key(k: &str) -> bool {
    // ---- iscmd2 ---- 팀 말(yp TeamMsgCommand)은 aah.a(nr, uuid) = sendMessage → SYSTEM(1) + 보낸이 — 정품 1.16.5 서버 대조 (봇 위치 1)
    matches!(k, "chat.type.text" | "chat.type.announcement" | "chat.type.emote")
}

/// 1.8 꼴 show_entity value 글 `{name:"bot",id:"…",type:"Zombie"}` (isrv cmd_tr 이 만드는 꼴) → (name, id, type)
fn legacy_entity(s: &str) -> Option<(String, String, Option<String>)> {
    let t = s.trim().strip_prefix('{')?.strip_suffix('}')?;
    let (mut name, mut id, mut ty) = (None, None, None);
    let mut rest = t;
    while !rest.is_empty() {
        let (k, r) = rest.split_once(':')?;
        let r = r.trim_start();
        let (v, r) = if let Some(q) = r.strip_prefix('"') {
            // 따옴표 글 (\" 이스케이프)
            let mut out = String::new();
            let mut it = q.char_indices();
            let mut end = None;
            while let Some((i, c)) = it.next() {
                match c {
                    '\\' => {
                        if let Some((_, n)) = it.next() {
                            out.push(n);
                        }
                    }
                    '"' => {
                        end = Some(i + 1);
                        break;
                    }
                    _ => out.push(c),
                }
            }
            (out, &q[end?..])
        } else {
            let e = r.find(',').unwrap_or(r.len());
            (r[..e].trim().to_string(), &r[e..])
        };
        match k.trim() {
            "name" => name = Some(v),
            "id" => id = Some(v),
            "type" => ty = Some(v),
            _ => {}
        }
        rest = r.trim_start().strip_prefix(',').unwrap_or(r).trim_start();
    }
    Some((name?, id?, ty))
}

/// 1.8 엔티티 문자열 이름(EntityList) → 1.16 레지스트리 이름
pub fn ent_name16(n: &str) -> String {
    let low = match n {
        "PigZombie" => "zombified_piglin".to_string(),
        "LavaSlime" => "magma_cube".to_string(),
        "EntityHorse" => "horse".to_string(),
        "Ozelot" => "ocelot".to_string(),
        "VillagerGolem" => "iron_golem".to_string(),
        "SnowMan" => "snow_golem".to_string(),
        "MushroomCow" => "mooshroom".to_string(),
        "CaveSpider" => "cave_spider".to_string(),
        "WitherBoss" => "wither".to_string(),
        "EnderDragon" => "ender_dragon".to_string(),
        "ArmorStand" => "armor_stand".to_string(),
        "PrimedTnt" => "tnt".to_string(),
        "FallingSand" => "falling_block".to_string(),
        "MinecartRideable" => "minecart".to_string(),
        "XPOrb" => "experience_orb".to_string(),
        "ItemFrame" => "item_frame".to_string(),
        "ThrownPotion" => "potion".to_string(),
        "ThrownExpBottle" => "experience_bottle".to_string(),
        "ThrownEnderpearl" => "ender_pearl".to_string(),
        "EyeOfEnderSignal" => "eye_of_ender".to_string(),
        "FireworksRocketEntity" => "firework_rocket".to_string(),
        "SmallFireball" => "small_fireball".to_string(),
        "WitherSkull" => "wither_skull".to_string(),
        "LeashKnot" => "leash_knot".to_string(),
        "Snowball" => "snowball".to_string(),
        "Fireball" => "fireball".to_string(),
        "EnderCrystal" => "end_crystal".to_string(),
        "Endermite" => "endermite".to_string(),
        "Guardian" => "guardian".to_string(),
        _ if n.contains(':') => return n.to_string(),
        _ => n.to_ascii_lowercase(),
    };
    format!("minecraft:{low}")
}

/// 성분 하나를 1.16 꼴로 (제자리). top = 성분 자리(맨 글자 → 객체)
fn fix(v: &mut Value, top: bool) -> bool {
    let mut changed = false;
    match v {
        Value::String(s) if top => {
            *v = json!({ "text": std::mem::take(s) });
            changed = true;
        }
        Value::Array(a) => {
            for x in a.iter_mut() {
                changed |= fix(x, true);
            }
        }
        Value::Object(o) => {
            if let Some(Value::Array(ex)) = o.get_mut("extra") {
                for x in ex.iter_mut() {
                    changed |= fix(x, true);
                }
            }
            if let Some(Value::Array(w)) = o.get_mut("with") {
                for x in w.iter_mut() {
                    // 인자: 객체·배열만 안으로 (맨 글자는 1.16 도 맨 글자)
                    if !x.is_string() {
                        changed |= fix(x, true);
                    }
                }
            }
            if let Some(Value::Object(h)) = o.get_mut("hoverEvent") {
                let act = h.get("action").and_then(|a| a.as_str()).unwrap_or("").to_string();
                if !h.contains_key("contents") {
                    if let Some(val) = h.remove("value") {
                        let txt = match &val {
                            Value::String(s) => s.clone(),
                            Value::Object(t) => t.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            _ => String::new(),
                        };
                        let c = match act.as_str() {
                            "show_entity" => legacy_entity(&txt).map(|(name, id, ty)| {
                                json!({ "type": ty.as_deref().map(ent_name16).unwrap_or_else(|| "minecraft:player".into()), "id": id, "name": { "text": name } })
                            }),
                            "show_text" => {
                                let mut t = val.clone();
                                fix(&mut t, true);
                                Some(t)
                            }
                            _ => None,
                        };
                        match c {
                            Some(c) => {
                                h.insert("contents".into(), c);
                            }
                            // show_item 등은 1.16 도 옛 value 를 읽는다 (HoverEvent.a(JsonObject) legacy)
                            None => {
                                h.insert("value".into(), val);
                            }
                        }
                        changed = true;
                    }
                } else if act == "show_text" {
                    if let Some(c) = h.get_mut("contents") {
                        changed |= fix(c, true);
                    }
                }
            }
        }
        _ => {}
    }
    changed
}

/// ---- s1165b ---- 성분(JSON 값) 하나를 1.16 직렬화 꼴 글로 (발전 과제 제목·설명 등)
pub fn component16(v: &Value) -> String {
    let mut v = v.clone();
    fix(&mut v, true);
    v.to_string()
}

fn uuid_of(s: &str) -> Option<u128> {
    let h = s.replace('-', "");
    (h.len() == 32).then(|| u128::from_str_radix(&h, 16).ok()).flatten()
}

/// with[0] 의 hover show_entity id (1.16 꼴로 고친 뒤)
fn first_arg_uuid(v: &Value) -> Option<u128> {
    nth_arg_uuid(v, 0)
}

fn nth_arg_uuid(v: &Value, n: usize) -> Option<u128> {
    let a = v.get("with")?.as_array()?.get(n)?;
    let c = a.get("hoverEvent")?.get("contents")?;
    uuid_of(c.get("id")?.as_str()?)
}

/// 1.12 채팅 (글 JSON, 위치) → 1.16 (글 JSON, 종류, 보낸이 UUID)
pub fn chat16(j: &str, pos: i8) -> (String, i8, u128) {
    let Ok(mut v) = serde_json::from_str::<Value>(j) else { return (j.to_string(), if pos == 2 { 2 } else { 1 }, 0) };
    let changed = fix(&mut v, true);
    let key = v.get("translate").and_then(|k| k.as_str()).unwrap_or("");
    let (kind, who) = if pos == 2 {
        (2, 0)
    } else if is_chat_key(key) {
        (0, first_arg_uuid(&v).unwrap_or(0))
    } else if key == "commands.message.display.incoming" {
        (1, first_arg_uuid(&v).unwrap_or(0))
    } else if key == "chat.type.team.text" || key == "chat.type.team.sent" {
        // with = [팀, 보낸이, 말]
        (1, nth_arg_uuid(&v, 1).unwrap_or(0))
    } else {
        (1, 0)
    };
    (if changed { v.to_string() } else { j.to_string() }, kind, who)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_text() {
        // tellraw {"text":"tr"} 를 1.8 이 맨 글자로 줄인 것 → 정품 1.16 {"text":"tr"}, SYSTEM
        assert_eq!(chat16("\"tr\"", 0), ("{\"text\":\"tr\"}".to_string(), 1, 0));
        // 명령 피드백 → SYSTEM
        let (_, k, u) = chat16(r#"{"translate":"commands.gamemode.success.self","with":[{"translate":"gameMode.survival"}]}"#, 0);
        assert_eq!((k, u), (1, 0));
        // /say → CHAT + 보낸이 (1.8 hover value → 1.16 contents)
        let say = r#"{"translate":"chat.type.announcement","with":[{"clickEvent":{"action":"suggest_command","value":"/msg bot "},"hoverEvent":{"action":"show_entity","value":{"text":"{name:\"bot\",id:\"67128b5b-2e6b-3ad1-baa0-1b937b03e5c5\"}"}},"insertion":"bot","text":"bot"},"hi"]}"#;
        let (t, k, u) = chat16(say, 0);
        assert_eq!((k, u), (0, 0x67128b5b2e6b3ad1baa01b937b03e5c5));
        let v: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(v["with"][0]["hoverEvent"]["contents"], json!({"type": "minecraft:player", "id": "67128b5b-2e6b-3ad1-baa0-1b937b03e5c5", "name": {"text": "bot"}}));
        assert_eq!(v["with"][1], json!("hi"), "인자 맨 글자는 그대로");
        // 액션바는 2
        assert_eq!(chat16("{\"text\":\"a\"}", 2).1, 2);
        // extra 안 맨 글자 → 객체
        let (t, _, _) = chat16(r#"{"text":"","extra":["a",{"text":"b"}]}"#, 0);
        assert_eq!(serde_json::from_str::<Value>(&t).unwrap()["extra"][0], json!({"text": "a"}));
        // 몹 이름 (1.8 type) → 1.16 이름
        let (t, _, _) = chat16(r#"{"translate":"death.attack.mob","with":["bot",{"text":"Zombie","hoverEvent":{"action":"show_entity","value":{"text":"{name:\"Zombie\",id:\"0000-1\",type:\"PigZombie\"}"}}}]}"#, 0);
        assert_eq!(serde_json::from_str::<Value>(&t).unwrap()["with"][1]["hoverEvent"]["contents"]["type"], json!("minecraft:zombified_piglin"));
    }
}
