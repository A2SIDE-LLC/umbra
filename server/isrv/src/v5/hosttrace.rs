//! ---- regfix ---- 모드가 마지막으로 부른 호스트 함수 이름을 남기는 링커 확장. `l.func_wrap(m, n, f)` 대신 `l.host(m, n, f)`.
//!
//! 감싼 함수는 부를 때마다 상태의 [`HostTrace::host_enter`] 에 `모듈.이름` (&'static str) 을 넘긴다 — 포인터 하나 쓰기라 싸다.
//! 호출이 마감(epoch)에 끊겼을 때 「마지막 호스트 호출」 로 로그에 남긴다 (v5/cut.rs). 서버(SState)·클라(mods::host::State) 같이 쓴다.
//! ---- bug22 ---- 같은 입구에서 [`HostTrace::host_gate`] 를 본다: `Err` 면 본문 없이 트랩 (클라 공개 함수 안의 사람 심사 import 막기).
//! 돌려주는 꼴은 wasmtime `WasmRet::Fallible` (`R` 이 `T` 든 `Result<T>` 든 `Result<T>` 하나로) — 타입 고정 경로 그대로라 느려지지 않는다.

use std::collections::HashSet;
use std::sync::Mutex;
use wasmtime::{Caller, Linker, WasmRet, WasmTy};

pub trait HostTrace {
    fn host_enter(&mut self, tag: &'static str);
    /// ---- bug22 ---- 호스트 함수 본문 **앞** 관문. `Err` 면 본문을 돌리지 않고 그 오류(트랩)로 돌아간다.
    /// 클라는 공개 함수(public export)가 도는 동안 사람 심사 import 를 여기서 막는다 (mods::host::State). 기본은 늘 통과.
    #[inline]
    fn host_gate(&mut self, _tag: &'static str) -> wasmtime::Result<()> {
        Ok(())
    }
}

/// `모듈.이름` 을 한 번만 만들어 둔다 (링커를 여러 번 만들어도 늘지 않는다)
pub fn intern(module: &str, name: &str) -> &'static str {
    static SET: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let key = format!("{module}.{name}");
    let mut g = SET.lock().unwrap_or_else(|e| e.into_inner());
    let set = g.get_or_insert_with(HashSet::new);
    if let Some(s) = set.get(key.as_str()) {
        return s;
    }
    let s: &'static str = Box::leak(key.into_boxed_str());
    set.insert(s);
    s
}

/// 감쌀 수 있는 호스트 함수 (Caller 를 받는 꼴·안 받는 꼴, 인자 0..=12)
pub trait HostFn<T, Marker>: Send + Sync + 'static {
    fn link_into(self, l: &mut Linker<T>, module: &str, name: &str, tag: &'static str) -> wasmtime::Result<()>;
}

pub trait HostLink<T> {
    fn host<M>(&mut self, module: &str, name: &str, f: impl HostFn<T, M>) -> wasmtime::Result<&mut Self>;
}

impl<T: HostTrace + 'static> HostLink<T> for Linker<T> {
    fn host<M>(&mut self, module: &str, name: &str, f: impl HostFn<T, M>) -> wasmtime::Result<&mut Self> {
        f.link_into(self, module, name, intern(module, name))?;
        Ok(self)
    }
}

pub struct WithCaller;
pub struct NoCaller;

macro_rules! host_fn {
    ($($a:ident $v:ident),*) => {
        impl<T, F, R, $($a,)*> HostFn<T, (WithCaller, R, $($a,)*)> for F
        where
            T: HostTrace + 'static,
            F: Fn(Caller<'_, T>, $($a),*) -> R + Send + Sync + 'static,
            R: WasmRet,
            $($a: WasmTy,)*
        {
            #[allow(non_snake_case)]
            fn link_into(self, l: &mut Linker<T>, module: &str, name: &str, tag: &'static str) -> wasmtime::Result<()> {
                l.func_wrap(module, name, move |mut c: Caller<'_, T>, $($v: $a),*| -> R::Fallible {
                    c.data_mut().host_enter(tag);
                    if let Err(e) = c.data_mut().host_gate(tag) {
                        return R::fallible_from_error(e);
                    }
                    (self)(c, $($v),*).into_fallible()
                })?;
                Ok(())
            }
        }
        impl<T, F, R, $($a,)*> HostFn<T, (NoCaller, R, $($a,)*)> for F
        where
            T: HostTrace + 'static,
            F: Fn($($a),*) -> R + Send + Sync + 'static,
            R: WasmRet,
            $($a: WasmTy,)*
        {
            #[allow(non_snake_case)]
            fn link_into(self, l: &mut Linker<T>, module: &str, name: &str, tag: &'static str) -> wasmtime::Result<()> {
                l.func_wrap(module, name, move |mut c: Caller<'_, T>, $($v: $a),*| -> R::Fallible {
                    c.data_mut().host_enter(tag);
                    if let Err(e) = c.data_mut().host_gate(tag) {
                        return R::fallible_from_error(e);
                    }
                    (self)($($v),*).into_fallible()
                })?;
                Ok(())
            }
        }
    };
}

host_fn!();
host_fn!(A1 a1);
host_fn!(A1 a1, A2 a2);
host_fn!(A1 a1, A2 a2, A3 a3);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8, A9 a9);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8, A9 a9, A10 a10);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8, A9 a9, A10 a10, A11 a11);
host_fn!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8, A9 a9, A10 a10, A11 a11, A12 a12);
