//! 정품 순서(VanillaWorld)로 스폰 둘레를 만들고 장식이 낸 블록 엔티티(상자 전리품·몹 생성기)를 한 줄씩 찍는다.
//! tools/worldgen/compare_tiles.py 가 정품 region 의 TileEntities 와 비교한다.
//! 사용: tiles <seed> [default|largeBiomes|amplified]  (STRUCTURES=1 이면 구조물 켬)
use isrv_worldgen::structure::Tile;
use isrv_worldgen::{Generator, WorldType};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: i64 = a[1].parse().unwrap();
    let kind = match a.get(2).map(|s| s.as_str()).unwrap_or("default") {
        "largeBiomes" => WorldType::LargeBiomes,
        "amplified" => WorldType::Amplified,
        _ => WorldType::Default,
    };
    let mut g = Generator::new(seed, kind);
    g.map_features = std::env::var("STRUCTURES").is_ok_and(|v| v == "1");
    let mut v = isrv_worldgen::vanilla::VanillaWorld::new(g);
    let sp = v.find_spawn();
    v.load_spawn_area(sp.0, sp.2);
    // SPAWN2=x,z: 스폰을 옮겨 다시 켠 둘째 적재 (dump 와 같음)
    if let Ok(s2) = std::env::var("SPAWN2") {
        let p: Vec<i32> = s2.split(',').map(|x| x.parse().unwrap()).collect();
        v.restart();
        v.load_spawn_area(p[0], p[1]);
    }
    let mut keys: Vec<_> = v.world.tiles.keys().copied().collect();
    keys.sort();
    for k in keys {
        match &v.world.tiles[&k] {
            Tile::Chest(items) | Tile::Dispenser(items) => {
                let kind = if matches!(v.world.tiles[&k], Tile::Chest(_)) { "Chest" } else { "Trap" };
                let s: Vec<String> = items.iter().map(|i| format!("{}:{}:{}:{}:{:?}", i.slot, i.item, i.count, i.damage, i.stored)).collect();
                println!("{} {} {} {} {}", kind, k.0, k.1, k.2, s.join(" "));
            }
            Tile::Spawner(m) => println!("MobSpawner {} {} {} {}", k.0, k.1, k.2, m),
            Tile::EndGateway { exit, exact, .. } => println!("EndGateway {} {} {} {:?} {}", k.0, k.1, k.2, exit, exact),
            Tile::Nbt(n) => println!("Nbt {} {} {} {:?}", k.0, k.1, k.2, n.get("id").and_then(|i| i.str())),
        }
    }
}
