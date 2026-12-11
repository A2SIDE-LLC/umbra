//! ---- iscmd ---- 1.16.5 명령 트리 패킷 pd (ClientboundCommandsPacket, 1.16 번호 0x10) — cmd13 나무를 그대로.
//! 정품 Commands.sendCommands: 권한(requires) 이 안 되는 노드는 뺀다 · 노드 꼴 = 깃발(0 뿌리/1 글자/2 인자 | 4 실행 | 8 넘김 | 0x10 제안) ·
//! 자식 번호 · 넘김 번호 · 이름 · (인자) 파서 이름+속성 · 제안 이름. 끝에 뿌리 번호.
//! cmd13 나무에 없는 옛 명령은 s1165 가 넣던 꼴(글자 + 탐욕 문자열 `args`, ask_server) 로 붙인다.

use super::args::ArgT;
use super::tree::Kind;
use crate::proto::Out;

fn parser(o: &mut Out, t: &ArgT) {
    match t {
        ArgT::Int(lo, hi) => {
            o.string("brigadier:integer");
            let f = (*lo != i32::MIN) as u8 | (((*hi != i32::MAX) as u8) << 1);
            o.u8(f);
            if *lo != i32::MIN {
                o.i32(*lo);
            }
            if *hi != i32::MAX {
                o.i32(*hi);
            }
        }
        ArgT::Double(lo, hi) => {
            o.string("brigadier:double");
            let f = (*lo != f64::MIN) as u8 | (((*hi != f64::MAX) as u8) << 1);
            o.u8(f);
            if *lo != f64::MIN {
                o.f64(*lo);
            }
            if *hi != f64::MAX {
                o.f64(*hi);
            }
        }
        ArgT::Float(lo, hi) => {
            o.string("brigadier:float");
            let f = (*lo != f32::MIN) as u8 | (((*hi != f32::MAX) as u8) << 1);
            o.u8(f);
            if *lo != f32::MIN {
                o.f32(*lo);
            }
            if *hi != f32::MAX {
                o.f32(*hi);
            }
        }
        ArgT::Bool => {
            o.string("brigadier:bool");
        }
        ArgT::Word | ArgT::Str | ArgT::Greedy => {
            o.string("brigadier:string");
            o.varint(match t {
                ArgT::Word => 0,
                ArgT::Str => 1,
                _ => 2,
            });
        }
        ArgT::Entity(single, players) => {
            o.string("minecraft:entity");
            o.u8(*single as u8 | ((*players as u8) << 1));
        }
        ArgT::ScoreHolder(single) => {
            o.string("minecraft:score_holder");
            o.u8(!*single as u8);
        }
        other => {
            o.string(match other {
                ArgT::Vec3 => "minecraft:vec3",
                ArgT::BlockPos => "minecraft:block_pos",
                ArgT::Rotation => "minecraft:rotation",
                ArgT::Swizzle => "minecraft:swizzle",
                ArgT::Anchor => "minecraft:entity_anchor",
                ArgT::Block => "minecraft:block_state",
                ArgT::BlockPred => "minecraft:block_predicate",
                ArgT::Item => "minecraft:item_stack",
                ArgT::Compound => "minecraft:nbt_compound_tag",
                ArgT::NbtTag => "minecraft:nbt_tag",
                ArgT::NbtPath => "minecraft:nbt_path",
                ArgT::Objective => "minecraft:objective",
                ArgT::Res => "minecraft:resource_location",
                ArgT::Time => "minecraft:time",
                ArgT::Message => "minecraft:message",
                ArgT::Effect => "minecraft:mob_effect",
                ArgT::EntityType => "minecraft:entity_summon",
                ArgT::IntRange => "minecraft:int_range",
                // ---- isdpack2 ---- ev FunctionArgument · ez ItemPredicateArgument
                ArgT::Function => "minecraft:function",
                ArgT::ItemPred => "minecraft:item_predicate",
                ArgT::Operation => "minecraft:operation",
                // ---- iscmd2 ----
                ArgT::Component => "minecraft:component",
                ArgT::Color => "minecraft:color",
                ArgT::Criteria => "minecraft:objective_criteria",
                ArgT::ScoreSlot => "minecraft:scoreboard_slot",
                ArgT::Team => "minecraft:team",
                ArgT::ColumnPos => "minecraft:column_pos",
                ArgT::Vec2 => "minecraft:vec2",
                ArgT::Uuid => "minecraft:uuid",
                ArgT::Enchant => "minecraft:item_enchantment",
                ArgT::Angle => "minecraft:angle",
                ArgT::Profile => "minecraft:game_profile",
                ArgT::Particle => "minecraft:particle",
                ArgT::ItemSlot => "minecraft:item_slot",
                ArgT::Dimension => "minecraft:dimension",
                _ => unreachable!(),
            });
        }
    }
}

/// 제안 이름 (정품: entity_summon = summonable_entities, 점수 이름은 서버에 묻기). 나머지 인자는 클라가 스스로 완성
fn suggest(t: &ArgT) -> Option<&'static str> {
    match t {
        ArgT::EntityType => Some("minecraft:summonable_entities"),
        ArgT::ScoreHolder(_) => Some("minecraft:ask_server"),
        _ => None,
    }
}

/// `perm` 권한으로 보이는 나무 (0x10 본문 전체)
pub fn packet(perm: i32) -> Vec<u8> {
    let t = super::cmds::tree();
    let vis = |n: usize| -> Vec<usize> { t.nodes[n].children.iter().copied().filter(|&c| t.nodes[c].perm <= perm && !t.nodes[c].hidden).collect() };
    // ---- iscmd2 ---- 정품 sendCommands 는 실행 가능한 노드마다 `executes(c -> 0)`(같은 람다) 로 베끼고, pd.enumerateNodes 는
    // Object2IntOpenHashMap(equals) 로 번호를 매긴다 — brigadier CommandNode.equals = 자식 맵(이름→노드) 같음 + command 같음,
    // LiteralCommandNode 는 글자, ArgumentCommandNode 는 이름 + ArgumentType.equals. equals 가 있는 인자형은
    // brigadier Integer/Float/Double/Long(최솟값·최댓값) 뿐 (Bool·String·마크 인자형은 없음 → 같은 객체일 때만).
    // 넘김(redirect)·제안·권한은 equals 에 안 들어간다. 그래서 꼴이 같은 가지는 노드 하나로 합쳐진다 (정품 1090 의 까닭).
    let mut intern: std::collections::HashMap<(Vec<u8>, bool, Vec<(&str, u32)>), u32> = std::collections::HashMap::new();
    let mut canon: Vec<Option<u32>> = vec![None; t.nodes.len()];
    fn key_of<'a>(
        t: &'a super::tree::Tree,
        n: usize,
        vis: &dyn Fn(usize) -> Vec<usize>,
        intern: &mut std::collections::HashMap<(Vec<u8>, bool, Vec<(&'a str, u32)>), u32>,
        canon: &mut Vec<Option<u32>>,
    ) -> u32 {
        if let Some(k) = canon[n] {
            return k;
        }
        let node = &t.nodes[n];
        let kind: Vec<u8> = match &node.kind {
            Kind::Root => b"R".to_vec(),
            Kind::Lit(name) => [b"L".as_slice(), name.as_bytes()].concat(),
            Kind::Arg(name, a @ (ArgT::Int(..) | ArgT::Float(..) | ArgT::Double(..))) => {
                let mut o = Out(Vec::new());
                parser(&mut o, a);
                [b"A".as_slice(), name.as_bytes(), b"\0", &o.0].concat()
            }
            // 같은 객체일 때만 같다
            Kind::Arg(..) => format!("N{n}").into_bytes(),
        };
        let mut kids: Vec<(&'a str, u32)> = Vec::new();
        for c in vis(n) {
            let k = key_of(t, c, vis, intern, canon);
            let nm: &'a str = match &t.nodes[c].kind {
                Kind::Lit(s) | Kind::Arg(s, _) => s,
                Kind::Root => "",
            };
            kids.push((nm, k));
        }
        kids.sort();
        let len = intern.len() as u32;
        let k = *intern.entry((kind, node.exec.is_some(), kids)).or_insert(len);
        canon[n] = Some(k);
        k
    }
    // 정품 pd.a(RootCommandNode): 큐에서 꺼낼 때 이미 번호가 있으면 건너뛰고, 아니면 번호를 매긴 뒤 자식들·넘김 대상을 넣는다
    let mut keep: Vec<usize> = Vec::new();
    let mut num: std::collections::HashMap<u32, i32> = std::collections::HashMap::new();
    let mut q = std::collections::VecDeque::from([0usize]);
    while let Some(n) = q.pop_front() {
        let k = key_of(&t, n, &vis, &mut intern, &mut canon);
        if num.contains_key(&k) {
            continue;
        }
        num.insert(k, keep.len() as i32);
        keep.push(n);
        q.extend(vis(n));
        q.extend(t.nodes[n].redirect);
    }
    let mut idx = |n: usize| -> i32 {
        let k = key_of(&t, n, &vis, &mut intern, &mut canon);
        num[&k]
    };
    // 옛 명령 (나무에 없는 것)
    let legacy: Vec<&str> = crate::cmd::COMMANDS
        .iter()
        .map(|c| c.0)
        .filter(|n| crate::ver::SrvVer::V1_16_5.has_command(n) && t.command(n).is_none())
        // ---- iscmd2 ---- 정품 1.16.5 dc 등록표에 없는 1.12 명령(blockdata·entitydata·stats·testfor·testforblock(s)·toggledownfall·publish)은 나무에 안 싣는다
        .filter(|n| crate::datapack::command16_level(n).is_some())
        .filter(|n| perm >= 4 || crate::cmd::level_of(n) <= perm)
        .collect();
    // ---- isver ---- 서버 내장 /version·/ver·/about (plugin::builtin) — 정품 명령표에 없어도 입력창이 알게
    #[cfg(feature = "mods")]
    let mut legacy = legacy;
    #[cfg(feature = "mods")]
    for n in crate::plugin::VERSION_NAMES {
        if !legacy.contains(&n) && t.command(n).is_none() {
            legacy.push(n);
        }
    }
    let base = keep.len() as i32;
    let greedy = base + legacy.len() as i32;
    let mut o = Out::id(0x10);
    o.varint(greedy + 1);
    for &n in &keep {
        let node = &t.nodes[n];
        let mut kids: Vec<i32> = vis(n).into_iter().map(&mut idx).collect();
        if n == 0 {
            kids.extend(base..greedy);
        }
        let mut f: u8 = match node.kind {
            Kind::Root => 0,
            Kind::Lit(_) => 1,
            Kind::Arg(..) => 2,
        };
        if node.exec.is_some() {
            f |= 4;
        }
        if node.redirect.is_some() {
            f |= 8;
        }
        let sug = match &node.kind {
            // ---- isdpack2 ---- 노드에 단 .suggests(…) 가 먼저
            Kind::Arg(_, a) => node.suggest.or_else(|| suggest(a)),
            _ => None,
        };
        if sug.is_some() {
            f |= 0x10;
        }
        o.u8(f).varint(kids.len() as i32);
        for k in kids {
            o.varint(k);
        }
        if let Some(r) = node.redirect {
            o.varint(idx(r));
        }
        match &node.kind {
            Kind::Root => {}
            Kind::Lit(name) => {
                o.string(name);
            }
            Kind::Arg(name, a) => {
                o.string(name);
                parser(&mut o, a);
            }
        }
        if let Some(s) = sug {
            o.string(s);
        }
    }
    for name in &legacy {
        o.u8(1 | 4).varint(1).varint(greedy);
        o.string(name);
    }
    o.u8(2 | 4 | 0x10).varint(0).string("args").string("brigadier:string").varint(2).string("minecraft:ask_server");
    o.varint(0);
    o.0
}

#[cfg(test)]
mod tests {
    use crate::proto::Buf;

    /// 패킷을 끝까지 읽어 본다 (꼴이 맞는지 — 노드 수·뿌리·글자 이름)
    #[test]
    fn packet_parses_to_end() {
        for perm in [0, 2, 4] {
            let p = super::packet(perm);
            let mut b = Buf::new(&p);
            assert_eq!(b.varint().unwrap(), 0x10);
            let n = b.varint().unwrap();
            let mut names = Vec::new();
            for _ in 0..n {
                let f = b.u8().unwrap();
                let k = b.varint().unwrap();
                for _ in 0..k {
                    let c = b.varint().unwrap();
                    assert!(c < n);
                }
                if f & 8 != 0 {
                    assert!(b.varint().unwrap() < n);
                }
                match f & 3 {
                    1 => names.push(b.string(32767).unwrap()),
                    2 => {
                        b.string(32767).unwrap();
                        let parser = b.string(32767).unwrap();
                        match parser.as_str() {
                            "brigadier:integer" | "brigadier:float" | "brigadier:double" => {
                                let fl = b.u8().unwrap();
                                let w = if parser == "brigadier:integer" || parser == "brigadier:float" { 4 } else { 8 };
                                for bit in [1, 2] {
                                    if fl & bit != 0 {
                                        for _ in 0..w {
                                            b.u8().unwrap();
                                        }
                                    }
                                }
                            }
                            "brigadier:string" => {
                                b.varint().unwrap();
                            }
                            "minecraft:entity" | "minecraft:score_holder" => {
                                b.u8().unwrap();
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
                if f & 0x10 != 0 {
                    b.string(32767).unwrap();
                }
            }
            assert_eq!(b.varint().unwrap(), 0, "뿌리 번호");
            assert!(b.u8().is_err(), "남은 바이트 없음");
            let has = |s: &str| names.iter().any(|n| n == s);
            assert!(has("help"), "옛 명령도 글자로");
            assert_eq!(has("execute"), perm >= 2, "권한 2 명령은 op 에게만");
        }
    }

    /// ---- iscmd2 ---- 꼴이 같은 가지는 노드 하나 (정품 pd 의 equals 번호 매기기): weather clear/rain/thunder 의 <duration> 은 같은 번호,
    /// 1.12 에만 있던 옛 명령(testfor 등)은 안 실린다
    #[test]
    fn same_shape_nodes_shared() {
        let p = super::packet(4);
        let mut b = Buf::new(&p);
        b.varint().unwrap();
        let n = b.varint().unwrap() as usize;
        let mut nodes: Vec<(Vec<usize>, String)> = Vec::new();
        for _ in 0..n {
            let f = b.u8().unwrap();
            let kids: Vec<usize> = (0..b.varint().unwrap()).map(|_| b.varint().unwrap() as usize).collect();
            if f & 8 != 0 {
                b.varint().unwrap();
            }
            let mut name = String::new();
            if f & 3 != 0 {
                name = b.string(32767).unwrap();
            }
            if f & 3 == 2 {
                let parser = b.string(32767).unwrap();
                match parser.as_str() {
                    "brigadier:integer" | "brigadier:float" | "brigadier:double" => {
                        let fl = b.u8().unwrap();
                        let w = if parser == "brigadier:double" { 8 } else { 4 };
                        for _ in 0..(w * ((fl & 1) + ((fl >> 1) & 1)) as usize) {
                            b.u8().unwrap();
                        }
                    }
                    "brigadier:string" => {
                        b.varint().unwrap();
                    }
                    "minecraft:entity" | "minecraft:score_holder" => {
                        b.u8().unwrap();
                    }
                    _ => {}
                }
            }
            if f & 0x10 != 0 {
                b.string(32767).unwrap();
            }
            nodes.push((kids, name));
        }
        let root = b.varint().unwrap() as usize;
        let child = |k: usize, nm: &str| nodes[k].0.iter().copied().find(|&c| nodes[c].1 == nm);
        let w = child(root, "weather").unwrap();
        let d: Vec<usize> = ["clear", "rain", "thunder"].iter().map(|l| child(child(w, l).unwrap(), "duration").unwrap()).collect();
        assert!(d[0] == d[1] && d[1] == d[2], "weather <duration> 하나로 합쳐짐: {d:?}");
        for old in ["testfor", "blockdata", "toggledownfall", "stats"] {
            assert!(child(root, old).is_none(), "{old} 는 정품 1.16.5 에 없다");
        }
    }
}

/// ---- iscmd2 ---- PlayerList.sendPlayerPermissionLevel(aah, int) (1.16.5 acu): 엔티티 사건 pn ClientboundEntityEventPacket(24 + 단계) 를 보낸 뒤 Commands.sendCommands(aah)
/// — 접속 때(placeNewPlayer)와 op·deop 때. 단계 = getProfilePermissions (op 아니면 0). 1.16.5 서버에서만 (서버 속 S3F raw16 으로 1.16 패킷 통째).
/// 1.12.2 서버도 정품은 사건(24+단계)을 보내지만 이 레인 범위 밖 — 미확인/다음.
pub fn send_perm(srv: &crate::server::Server, i: usize) {
    if !crate::flat::on() || i >= srv.players.len() {
        return;
    }
    let lvl = crate::cmd_perm::op_level(srv, i).clamp(0, 4);
    let mut e = Out::id(0x1A);
    e.i32(srv.players[i].eid).i8(24 + lvl as i8);
    for body in [e.0, packet(lvl)] {
        let mut o = Out::id(0x3F);
        o.string(crate::flat::RAW16_CHANNEL).bytes(&body);
        srv.players[i].conn.send(o);
    }
}
