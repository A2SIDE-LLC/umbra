//! 피해 계산에 붙는 갑옷 닳기·보호 인챈트·저항 물약 (정품 pr.b applyArmorCalculations / pr.c applyPotionDamageCalculations,
//! wm.a(float) damageArmor). tick::hurt 가 부른다.

use crate::enchant::{self, Hurt};
use crate::player::Player;

/// wm.a(float) damageArmor: 피해/4 (최소 1) 만큼 갑옷 (yj ItemArmor 만) 마다
pub fn damage_armor(p: &mut Player, amount: f32) {
    let mut f = amount / 4.0;
    if f < 1.0 {
        f = 1.0;
    }
    let creative = p.creative();
    for s in p.inv.armor.iter_mut() {
        let Some(a) = s else { continue };
        if !(298..=317).contains(&a.id) || creative {
            continue;
        }
        if enchant::with_rng(|r| enchant::damage_item(a, f as i32, true, r)) {
            *s = None;
        }
    }
}

/// pr.c(ow, float): 저항 (물약 11: (세기+1)×5 /25 깎기) 다음 보호 인챈트
pub fn after_armor(p: &mut Player, amount: f32, death_json: &str) -> f32 {
    let h = Hurt::from_death(death_json);
    if h == Hurt::Starve {
        return amount;
    }
    let mut amount = amount;
    if h != Hurt::Void {
        if let Some(amp) = crate::potion::amplifier(p.eid, 11) {
            let k = (amp + 1) * 5;
            amount = amount * (25 - k) as f32 / 25.0;
        }
    }
    if amount <= 0.0 {
        return 0.0;
    }
    enchant::with_rng(|r| enchant::apply_protection(&p.inv.armor, amount, h, r))
}

/// lf.a(wn) canAttackPlayer: 서버 pvp(lf.cr() = MinecraftServer.aj()) 가 꺼져 있으면 거짓, 아니면 wn.a(wn) —
/// 맞는 쪽(target) 팀이 없거나 때린 쪽과 다른 팀이면 참, 같은 팀이면 그 팀의 allowFriendlyFire (aul.g)
pub fn can_attack_player(srv: &crate::server::Server, target: usize, attacker: usize) -> bool {
    if !srv.props.pvp {
        return false;
    }
    let sb = &srv.scoreboard;
    let Some(mine) = sb.team_of(&srv.players[target].name) else { return true };
    if sb.team_of(&srv.players[attacker].name) != Some(mine) {
        return true;
    }
    sb.teams.iter().find(|t| t.name == mine).map(|t| t.friendly_fire).unwrap_or(true)
}

/// lf.a(ow, float) 앞부분: ox(엔티티 출처)의 j() 가 플레이어(화살이면 쏜 쪽)인데 can_attack_player 가 거짓이면 피해 없음.
/// attacker_eid 는 그 j() 의 eid (몹·없음이면 막지 않음)
pub fn pvp_blocks(srv: &crate::server::Server, target: usize, attacker_eid: Option<i32>) -> bool {
    let Some(e) = attacker_eid else { return false };
    let Some(a) = srv.players.iter().position(|p| p.eid == e) else { return false };
    !can_attack_player(srv, target, a)
}
