//! ---- fix12s-core ---- 1.12 oq 생성자의 스폰 흩뿌리기 (게임 규칙 spawnRadius, audit712 #32)
//! 정품 oq.<init>: 하늘 있는 차원(s.m())이고 세계 기본 모드가 모험이 아니면 r = max(0, MinecraftServer.a(oo) = 규칙 spawnRadius),
//! 경계까지 거리 floor 가 r 보다 작으면 그것, 1 이하면 1 → 스폰 + (nextInt(2r+1) − r, 0, nextInt(2r+1) − r) 의 맨 위 칸(q(et)).
//! 1.8.9 lf 의 max(5, 스폰 보호 − 6) 흩뿌리기는 isrv 가 원래 안 했고 이 레인도 안 바꾼다(1.8.9 동작 그대로).
//! 미확인: 난수는 엔티티 Random 대신 서버 난수, 맨 위 칸은 q(et) getTopSolidOrLiquidBlock 대신 높이 지도(top_y).
use crate::server::Server;

/// 새 플레이어·침대 없는 리스폰 자리 (블록 가운데 x+0.5, z+0.5)
pub fn spawn_pos(srv: &mut Server) -> (f64, f64, f64) {
    let (sx, sy, sz) = srv.level.spawn();
    if crate::ver::current().v19() && srv.world.dim == 0 && srv.level.game_type() != 2 {
        let mut r = srv.level.rule("spawnRadius").trim().parse::<i32>().unwrap_or(0).max(0);
        let d = srv.border.distance(sx as f64, sz as f64).floor() as i32;
        if d < r {
            r = d;
        }
        if d <= 1 {
            r = 1;
        }
        let n = (r * 2 + 1) as u64;
        let dx = (srv.rand() % n) as i32 - r;
        let dz = (srv.rand() % n) as i32 - r;
        let (x, z) = (sx + dx, sz + dz);
        let y = srv.world.top_y(x, z);
        return (x as f64 + 0.5, y as f64, z as f64 + 0.5);
    }
    let y = srv.world.top_y(sx, sz).max(sy);
    (sx as f64 + 0.5, y as f64, sz as f64 + 0.5)
}

#[cfg(test)]
mod tests {
    #[test]
    fn spawn_radius_rule() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut s = crate::randtick::tests::overworld("v12-spawnr");
        s.props.ver = crate::ver::SrvVer::V1_12_2;
        let (sx, _, sz) = s.level.spawn();
        s.level.set_rule("spawnRadius", "0");
        for _ in 0..20 {
            let (x, _, z) = super::spawn_pos(&mut s);
            assert_eq!((x, z), (sx as f64 + 0.5, sz as f64 + 0.5), "반지름 0 이면 스폰 그 칸");
        }
        s.level.set_rule("spawnRadius", "3");
        let mut seen = std::collections::HashSet::new();
        for _ in 0..400 {
            let (x, y, z) = super::spawn_pos(&mut s);
            let (dx, dz) = (x.floor() as i32 - sx, z.floor() as i32 - sz);
            assert!(dx.abs() <= 3 && dz.abs() <= 3, "{dx} {dz}");
            assert_eq!(y, 4.0, "평지 위");
            seen.insert((dx, dz));
        }
        assert!(seen.len() > 30, "7×7 = 49 칸에 흩어짐 ({})", seen.len());
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        let (x, _, z) = super::spawn_pos(&mut s);
        assert_eq!((x, z), (sx as f64 + 0.5, sz as f64 + 0.5), "1.8.9 는 그대로");
    }
}
