//! 플레이어 행동과 세계 갱신. 기능별 하위 모듈로 나뉘어 있고, 바깥에서는 늘 `crate::tick::이름` 으로 부른다 (아래 `pub use`).
//!
//! | 모듈 | 하는 일 (정품 대응) |
//! |---|---|
//! | `sched` | 예약 틱 큐 (adm.a(cj, afh, int) scheduleUpdate · le.a(boolean) tickUpdates · adw 순서) |
//! | `update` | 블록 바꾸기와 이웃 알림 (Chunk.setBlockState · afh.c onBlockAdded · afh.a onNeighborBlockChange · agp 낙하) |
//! | `liquid` | 물·용암 흐름과 섞임 (ahv BlockDynamicLiquid · ahw BlockStaticLiquid) |
//! | `mine` | 캐기·부수기 (lm.a(ir) C07 · lg ItemInWorldManager · afh.a harvestBlock) |
//! | `use_block` | 블록에 쓰기·놓기 (lm.a(ja) C08 · afh.a onBlockActivated · yc ItemBlock) |
//! | `damage` | 때리기·피해·죽음·부활 (lm.a(in) C02 · pr.a(ow, float) · lf.a(ow) onDeath · lm C16) |
//! | `player` | 플레이어 틱·이동 결과·낙하·허기 (lf.t_ · zr FoodStats · 걸음 통계) |
//!
//! 이 파일에는 세계 틱 순서(`world_tick` — le.c)만 남는다.

use crate::block;
use crate::entity;
use crate::place;
use crate::proto::{Item, Out};
use crate::server::Server;
use std::collections::BTreeMap;
use crate::v1122::blocks as b12;

mod damage;
mod liquid;
mod mine;
mod player;
mod sched;
mod update;
mod use_block;

pub use damage::*;
pub use liquid::*;
pub use mine::*;
pub use player::*;
pub use sched::*;
pub use update::*;
pub use use_block::*;

/// le.c() 세계 틱: 날씨 → 잠 → 예약 틱 → 무작위 틱 → 비교기·감지 → 블록 이벤트
pub fn world_tick(srv: &mut Server) {
    // le.c → super.c() → adm.p 날씨가 맨 먼저 (weather.rs). 하늘 없는 차원은 안에서 건너뛴다
    crate::weather::tick(srv);
    // le.c: 모두 깊이 잠들면 다음 날로 (sleep.rs)
    crate::sleep::world_tick(srv);
    // le.a(boolean) tickUpdates: 한 틱에 많아야 1000개
    let due = SCHED.with(|s| s.borrow_mut().due(srv.tick, 1000));
    for (x, y, z, id) in due {
        if !srv.world.is_loaded(x >> 4, z >> 4) {
            continue;
        }
        match id {
            8 | 10 => liquid_tick(srv, x, y, z, id),
            12 | 13 | 122 | 145 | b12::CONCRETE_POWDER => falling_tick(srv, x, y, z),
            75 | 76 | 77 | 124 | 143 => crate::redstone::scheduled(srv, x, y, z, id),
            93 | 94 => crate::redstone_diode::repeater_tick(srv, x, y, z, id),
            149 | 150 => crate::redstone_diode::comparator_tick(srv, x, y, z, id),
            36 => crate::piston::moving_tick(srv, x, y, z),
            23 | 158 => crate::dispenser::scheduled(srv, x, y, z, id),
            70 | 72 | 131 | 132 | 147 | 148 | 151 | 178 => crate::redstone_sensor::scheduled(srv, x, y, z, id),
            28 => crate::minecart::detector_scheduled(srv, x, y, z),
            137 | 210 | 211 => crate::commandblock::run(srv, x, y, z),
            51 => crate::fire::update_tick(srv, x, y, z),
            // ---- fix12s-core ---- 1.12 서리 얼음 aqt.b
            b12::FROSTED_ICE => crate::v1122::block_tick::frosted_tick(srv, x, y, z),
            // ---- fix12s-content ---- 1.12 관찰자 asl.b
            b12::OBSERVER if b12::on() => crate::v1122::block_tick::observer_tick(srv, x, y, z),
            b12::CHORUS_FLOWER if b12::on() => crate::v1122::block_tick::chorus_flower_tick(srv, x, y, z),
            // ---- bug1165 ---- 1.16.5 모드 확장 블록 (단추·압력판·과녁 — 예약은 블록의 첫 id)
            n if n >= crate::flat::EXT_FIRST && crate::flat::on() => crate::flat::redstone::scheduled(srv, x, y, z),
            // ---- mods v5 3단계 ---- le.a(boolean): 그 칸 블록이 예약한 블록과 같을 때만 updateTick
            n if n >= crate::v5::block::BLOCK_FIRST => {
                let s = srv.world.get(x, y, z);
                if s >> 4 == n {
                    crate::v5::logic::fire(srv, crate::v5::block::hook::SCHEDULED_TICK, x, y, z, s, 0, 0);
                }
            }
            _ => {}
        }
    }
    // le.c "tickBlocks": 무작위 틱·천둥·얼음과 눈 (randtick.rs)
    crate::randtick::tick(srv);
    // 컨테이너 내용이 바뀐 자리 → 이웃 비교기 (akw.p_ markDirty → World.e)
    for p in crate::container::tiles::take_changed() {
        crate::redstone_diode::notify_comparators(srv, p);
    }
    // 압력판·철사·TNT (엔티티 충돌 콜백이 없어 틱마다)
    crate::redstone_sensor::tick(srv);
    crate::tnt::tick(srv);
    // le.ak() 블록 이벤트 (피스톤) — 정품은 le.c() 맨 끝(chunkMap 뒤)이라 S23 이 한 틱 늦게 간다(미반영)
    crate::piston::process_events(srv);
}
