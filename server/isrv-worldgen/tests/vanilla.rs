//! 정품 1.8.9 서버로 만든 월드(level.dat)와 맞춘 값들. 정품 데이터는 저장소에 없고, 숫자만 옮겨 둔다.
use isrv_worldgen::vanilla::VanillaWorld;
use isrv_worldgen::{Generator, WorldType};

#[test]
fn spawn_matches_vanilla() {
    // (시드, 정품 level.dat SpawnX/Y/Z) — 2026-10-25 정품 server.jar 로 확인
    for (seed, want) in [(12345, (-243, 64, 130)), (86, (-64, 64, 91)), (59, (189, 64, 89)), (183, (-70, 64, 228)), (19, (156, 64, 244))] {
        let mut v = VanillaWorld::new(Generator::new(seed, WorldType::Default));
        assert_eq!(v.find_spawn(), want, "시드 {seed}");
    }
}

#[test]
fn spawn_area_populates_like_vanilla() {
    let mut v = VanillaWorld::new(Generator::new(12345, WorldType::Default));
    let (x, _, z) = v.find_spawn();
    v.load_spawn_area(x, z);
    // 정품도 625 청크 적재 / 576 청크 장식 (TerrainPopulated)
    assert_eq!(v.world.chunks.len(), 625);
    assert_eq!(v.populated.len(), 576);
    // 같은 순서로 두 번 만들면 블록까지 같아야 한다
    let mut v2 = VanillaWorld::new(Generator::new(12345, WorldType::Default));
    v2.find_spawn();
    v2.load_spawn_area(x, z);
    for (k, c) in &v.world.chunks {
        assert!(c.blocks[..] == v2.world.chunks[k].blocks[..], "청크 {k:?} 결정적이지 않음");
    }
}

#[test]
fn generator_is_send() {
    // 서버 본체의 ChunkGen: Send 에 넣을 수 있어야 한다
    fn s<T: Send>() {}
    s::<Generator>();
    s::<VanillaWorld>();
}
