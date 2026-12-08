//! isrv 블록 소유권을 P4 공통 동기 중개기에 연결한다.
use super::run::SState;
impl crate::p4_runtime::Context for SState {
    fn p4(&self) -> &crate::p4_runtime::State {
        &self.p4
    }
    fn p4_mut(&mut self) -> &mut crate::p4_runtime::State {
        &mut self.p4
    }
    fn world(&self) -> usize {
        self.srv
    }
    fn set_world(&mut self, p: usize) {
        self.srv = p;
    }
}
fn owner(st: &SState, p: crate::p4_wire::Pos) -> Option<String> {
    if st.srv == 0 || !(0..256).contains(&p.y) {
        return None;
    }
    // 실행기는 서버에서 떼어져 있다. 이 조회가 끝난 뒤에만 대상 wasm을 부른다.
    let srv = unsafe { &*(st.srv as *const crate::server::Server) };
    if !srv.world.is_loaded(p.x >> 4, p.z >> 4) {
        return None;
    }
    let num = srv.world.get(p.x, p.y, p.z) >> 4;
    srv.v5.as_ref()?.owner.get(&num)?;
    let def = super::block::def(num)?;
    if def.missing {
        return None;
    }
    Some(def.name.split_once(':')?.0.to_owned())
}
pub fn link(l: &mut wasmtime::Linker<SState>) {
    crate::p4_runtime::link(l, owner, true);
}
