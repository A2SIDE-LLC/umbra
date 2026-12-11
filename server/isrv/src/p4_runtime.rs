//! P4 동기 중개 공통 실행부. 주소는 한 호스트 콜백 범위 안에서만 유효하다.
use crate::p4_wire as w;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use wasmtime::{Caller, Linker, Memory, Store, TypedFunc};

#[derive(Default)]
pub struct State {
    pub bus: Option<Arc<Bus>>,
    pub id: String,
}
pub trait Context: Send + 'static {
    fn p4(&self) -> &State;
    fn p4_mut(&mut self) -> &mut State;
    fn world(&self) -> usize {
        0
    }
    fn set_world(&mut self, _: usize) {}
}
#[derive(Clone)]
struct Endpoint {
    store: usize,
    alloc: TypedFunc<u32, u32>,
    call: TypedFunc<(u32, u32, u32), u64>,
    memory: Memory,
}
struct Inner {
    endpoints: HashMap<String, Endpoint>,
    chain: Vec<String>,
    calls: usize,
    started: Option<Instant>,
}
pub struct Bus {
    inner: Mutex<Inner>,
}
pub struct Scope(Arc<Bus>);
impl Drop for Scope {
    fn drop(&mut self) {
        self.0.inner.lock().unwrap().endpoints.clear();
    }
}
impl Scope {
    /// 안전: 모든 store는 Scope를 버릴 때까지 이동/삭제하지 않는다. 호출 중에는 현재
    /// 모드 외의 store를 빌리지 않는다. 같은 store 재진입은 chain에서 먼저 차단한다.
    pub unsafe fn new<T: Context>(
        stores: Vec<(
            &mut Store<T>,
            Option<TypedFunc<(u32, u32, u32), u64>>,
            Option<TypedFunc<u32, u32>>,
            Option<Memory>,
        )>,
    ) -> Self {
        let bus = Arc::new(Bus {
            inner: Mutex::new(Inner {
                endpoints: HashMap::new(),
                chain: Vec::new(),
                calls: 0,
                started: None,
            }),
        });
        for (store, call, alloc, memory) in stores {
            store.data_mut().p4_mut().bus = Some(bus.clone());
            if let (Some(call), Some(alloc), Some(memory)) = (call, alloc, memory) {
                let id = store.data().p4().id.clone();
                bus.inner.lock().unwrap().endpoints.insert(
                    id,
                    Endpoint {
                        store: store as *mut Store<T> as usize,
                        call,
                        alloc,
                        memory,
                    },
                );
            }
        }
        Self(bus)
    }
}
struct Chain(Arc<Bus>, bool);
impl Drop for Chain {
    fn drop(&mut self) {
        let mut b = self.0.inner.lock().unwrap();
        b.chain.pop();
        if self.1 {
            b.chain.clear();
        }
    }
}
fn invoke<T: Context>(
    bus: Arc<Bus>,
    source: &str,
    target: &str,
    world: usize,
    k: u32,
    data: &[u8],
) -> Result<Vec<u8>, i32> {
    let (ep, root) = {
        let mut b = bus.inner.lock().unwrap();
        if b.chain.iter().any(|s| s == target) || source == target {
            return Err(w::CYCLE);
        }
        let root = b.chain.is_empty();
        if b.chain.len().max(1) >= w::MAX_DEPTH {
            return Err(w::DEPTH);
        }
        if b.calls >= 64
            || b.started
                .is_some_and(|t| t.elapsed() > Duration::from_millis(20))
        {
            return Err(w::BUDGET);
        }
        let ep = b.endpoints.get(target).cloned().ok_or(w::MISSING)?;
        if root {
            b.chain.push(source.to_owned());
        }
        b.chain.push(target.to_owned());
        b.calls += 1;
        b.started.get_or_insert_with(Instant::now);
        (ep, root)
    };
    let _chain = Chain(bus, root);
    // 안전: Scope 계약과 chain 검사로 이 store를 빌린 바깥 호출/동일 모드가 없다.
    let store = unsafe { &mut *(ep.store as *mut Store<T>) };
    let old = store.data().world();
    store.data_mut().set_world(world);
    store.set_epoch_deadline(6);
    let result = (|| -> wasmtime::Result<Vec<u8>> {
        let p = ep.alloc.call(&mut *store, data.len() as u32)?;
        ep.memory.write(&mut *store, p as usize, data)?;
        let packed = ep.call.call(&mut *store, (k, p, data.len() as u32))?;
        let n = (packed >> 32) as usize;
        let ptr = packed as u32 as usize;
        if n > w::MAX_DATA {
            wasmtime::bail!("P4 답 길이 초과")
        }
        let mut out = vec![0; n];
        ep.memory.read(&*store, ptr, &mut out)?;
        Ok(out)
    })();
    store.data_mut().set_world(old);
    result.map_err(|_| w::FAILED)
}
/// 두 호스트의 import 시그니처와 경계 검사를 한 곳에 둔다.
/// ---- bug22 ---- `l.host` 로 넣어 다른 호스트 함수와 같은 입구(HostTrace: 마지막 호출 기록·`host_gate`)를 지난다.
/// (클라 공개 함수 안에서 content 그룹 `mc_p4` 도 막히게 — docs/lanes/bug22.md)
pub fn link<T: Context + crate::v5::hosttrace::HostTrace>(l: &mut Linker<T>, owner: fn(&T, w::Pos) -> Option<String>, server: bool) {
    use crate::v5::hosttrace::HostLink;
    l.host("mc_p4", "is_server", move || -> i32 { server as i32 })
        .unwrap();
    l.host(
        "mc_p4",
        "p4_call",
        move |mut c: Caller<'_, T>, k: u32, p: u32, n: u32, out: u32, cap: u32| -> i32 {
            let Some(m) = c.get_export("memory").and_then(|e| e.into_memory()) else {
                return w::BAD;
            };
            if n as usize > w::MAX_DATA || (cap as usize) < w::MAX_DATA {
                return w::BAD;
            }
            // 커밋 뒤 답을 못 쓰는 경우를 막기 위해 출력 영역을 먼저 검사한다.
            if (out as usize)
                .checked_add(cap as usize)
                .is_none_or(|end| end > m.data_size(&c))
            {
                return w::BAD;
            }
            let mut data = vec![0; n as usize];
            if m.read(&c, p as usize, &mut data).is_err() {
                return w::BAD;
            }
            let Some((t, read)) = w::validate(k, &data) else {
                return w::BAD;
            };
            if !server && !read {
                return w::READ_ONLY;
            }
            let Some(target) = owner(c.data(), t.pos) else {
                return w::MISSING;
            };
            let Some(bus) = c.data().p4().bus.clone() else {
                return w::MISSING;
            };
            let source = c.data().p4().id.clone();
            let world = c.data().world();
            match invoke::<T>(bus, &source, &target, world, k, &data) {
                Ok(b) => {
                    if m.write(&mut c, out as usize, &b).is_err() {
                        return w::BAD;
                    }
                    b.len() as i32
                }
                Err(e) => e,
            }
        },
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    struct TestState {
        p4: State,
    }
    impl crate::v5::hosttrace::HostTrace for TestState {
        fn host_enter(&mut self, _: &'static str) {}
    }
    impl Context for TestState {
        fn p4(&self) -> &State {
            &self.p4
        }
        fn p4_mut(&mut self) -> &mut State {
            &mut self.p4
        }
    }
    fn owner(_: &TestState, p: w::Pos) -> Option<String> {
        (p.x >= 0).then(|| p.x.to_string())
    }
    fn instance(
        engine: &wasmtime::Engine,
        id: &str,
        step: i32,
    ) -> (Store<TestState>, wasmtime::Instance) {
        let mut l = Linker::new(engine);
        link(&mut l, owner, true);
        let module=wasmtime::Module::new(engine,wat::parse_str(format!(r#"(module
            (import "mc_p4" "p4_call" (func $call (param i32 i32 i32 i32 i32)(result i32)))
            (memory (export "memory") 1)
            (func (export "mc_alloc") (param i32)(result i32) i32.const 1024)
            (func (export "mc_p4") (param $k i32)(param $p i32)(param i32)(result i64)(local $n i32)
                (i32.store (local.get $p) (i32.add (i32.load (local.get $p)) (i32.const {step})))
                (local.set $n (call $call (i32.const 3)(local.get $p)(i32.const 13)(i32.const 16384)(i32.const 16384)))
                (if (i32.lt_s (local.get $n)(i32.const 0))
                    (then (i64.store (i32.const 512)(i64.extend_i32_s (local.get $n))))
                    (else (i64.store (i32.const 512)(i64.load (i32.const 16384)))))
                i64.const 34359738880)
            (func (export "probe") (param $out i32)(param $cap i32)(result i32)
                (call $call (i32.const 3)(i32.const 0)(i32.const 13)(local.get $out)(local.get $cap)))
        )"#)).unwrap()).unwrap();
        let mut s = Store::new(
            engine,
            TestState {
                p4: State {
                    id: id.to_owned(),
                    ..Default::default()
                },
            },
        );
        s.set_epoch_deadline(1000);
        let i = l.instantiate(&mut s, &module).unwrap();
        (s, i)
    }
    #[test]
    fn depth_cycle_missing_and_scope_cleanup() {
        let mut c = wasmtime::Config::new();
        c.epoch_interruption(true);
        let e = wasmtime::Engine::new(&c).unwrap();
        let mut peers: Vec<_> = (0..9).map(|n| instance(&e, &n.to_string(), 1)).collect();
        let entries = peers
            .iter_mut()
            .map(|(s, i)| {
                let f = i.get_typed_func(s.as_context_mut(), "mc_p4").unwrap();
                let a = i.get_typed_func(s.as_context_mut(), "mc_alloc").unwrap();
                let m = i.get_memory(s.as_context_mut(), "memory");
                (s, Some(f), Some(a), m)
            })
            .collect();
        let scope = unsafe { Scope::new(entries) };
        let t = w::Target {
            pos: w::Pos { x: 0, y: 4, z: 0 },
            side: w::Side::Down,
        }
        .encode();
        let bus = peers[0].0.data().p4.bus.clone().unwrap();
        let b = invoke::<TestState>(bus.clone(), "root", "0", 0, 3, &t).unwrap();
        assert_eq!(i64::from_le_bytes(b.try_into().unwrap()), w::DEPTH as i64);
        assert!(bus.inner.lock().unwrap().chain.is_empty());
        assert_eq!(
            invoke::<TestState>(bus.clone(), "0", "0", 0, 3, &t),
            Err(w::CYCLE)
        );
        assert_eq!(
            invoke::<TestState>(bus.clone(), "root", "absent", 0, 3, &t),
            Err(w::MISSING)
        );
        drop(scope);
        assert_eq!(
            invoke::<TestState>(bus, "root", "0", 0, 3, &t),
            Err(w::MISSING)
        );
    }
    #[test]
    fn invalid_output_is_rejected_before_provider() {
        let e = wasmtime::Engine::default();
        let (mut s, i) = instance(&e, "root", 1);
        let f = i
            .get_typed_func::<(i32, i32), i32>(&mut s, "probe")
            .unwrap();
        assert_eq!(f.call(&mut s, (0, 1)).unwrap(), w::BAD);
        assert_eq!(f.call(&mut s, (65535, w::MAX_DATA as i32)).unwrap(), w::BAD);
    }
    use wasmtime::AsContextMut;
}
