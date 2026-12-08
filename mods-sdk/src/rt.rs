//! 런타임: wasm 용 작은 할당기, panic 핸들러, 이벤트 버퍼.
use alloc::vec::Vec;
use core::cell::UnsafeCell;

/// 호스트가 쓸 자리 몇 개. 지금 호스트는 콜백마다 `mc_alloc` 을 한 번만 부르지만, 콜백 전에 여러 번 불려도
/// 앞 자리가 덮이지 않게 콜백이 끝날 때([`event_done`])까지 자리를 따로 준다.
struct EventBuf(UnsafeCell<(Vec<Vec<u8>>, usize)>);
unsafe impl Sync for EventBuf {}
static EVENT_BUF: EventBuf = EventBuf(UnsafeCell::new((Vec::new(), 0)));
/// 콜백 없이 `mc_alloc` 만 계속 불려도 자리가 끝없이 늘지 않게.
const SLOTS: usize = 8;

/// `mc_alloc` 구현: 호스트가 이벤트 데이터를 쓸 자리. 다음 콜백이 끝날 때까지 유효(그 뒤 재사용).
pub fn event_buf(len: u32) -> u32 {
    let (slots, used) = unsafe { &mut *EVENT_BUF.0.get() };
    if *used >= SLOTS {
        *used = 0;
    }
    if *used == slots.len() {
        slots.push(Vec::new());
    }
    let v = &mut slots[*used];
    *used += 1;
    let len = (len as usize).max(1);
    if v.len() < len {
        v.resize(len, 0);
    }
    v.as_mut_ptr() as u32
}

/// `mc_event` 가 끝날 때: 자리를 처음부터 다시 쓴다.
pub fn event_done() {
    unsafe { (*EVENT_BUF.0.get()).1 = 0 }
}

// 기능 `std`: std 를 쓰는 모드(예: mods-examples/bridge_assist)는 std 의 할당기·panic 을 쓴다 — 여기 것을 빼야 겹치지 않는다
#[cfg(test)]
mod tests {
    #[test]
    fn 패닉_줄() {
        let mut b = [0u8; 64];
        let n = super::panic_line(&mut b, Some(("src/lib.rs", 42, 9)), Some("뭔가 틀림"));
        assert_eq!(core::str::from_utf8(&b[..n]).unwrap(), "panic: src/lib.rs:42:9: 뭔가 틀림");
        let mut b = [0u8; 20];
        let n = super::panic_line(&mut b, None, Some("가나다라마바사"));
        assert!(core::str::from_utf8(&b[..n]).is_ok(), "잘라도 UTF-8");
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "std")))]
mod wasm {
    use core::alloc::{GlobalAlloc, Layout};
    use core::cell::UnsafeCell;

    const PAGE: usize = 65536;
    const CLASSES: usize = 32;

    /// 2의 거듭제곱 크기별 자유 목록 + 범프. 단일 스레드 전용.
    struct Heap {
        free: [*mut u8; CLASSES],
        cur: usize,
        end: usize,
    }
    struct Alloc(UnsafeCell<Heap>);
    unsafe impl Sync for Alloc {}

    #[global_allocator]
    static A: Alloc = Alloc(UnsafeCell::new(Heap { free: [core::ptr::null_mut(); CLASSES], cur: 0, end: 0 }));

    fn class_of(l: &Layout) -> usize {
        let s = l.size().max(16).next_power_of_two();
        s.trailing_zeros() as usize
    }

    unsafe impl GlobalAlloc for Alloc {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            if l.align() > 16 {
                return core::ptr::null_mut();
            }
            let h = &mut *self.0.get();
            let c = class_of(&l);
            if c >= CLASSES {
                return core::ptr::null_mut();
            }
            let head = h.free[c];
            if !head.is_null() {
                h.free[c] = *(head as *mut *mut u8);
                return head;
            }
            let size = 1usize << c;
            if h.cur + size > h.end {
                let pages = size.div_ceil(PAGE).max(1);
                let old = core::arch::wasm32::memory_grow(0, pages);
                if old == usize::MAX {
                    return core::ptr::null_mut();
                }
                h.cur = old * PAGE;
                h.end = h.cur + pages * PAGE;
            }
            let p = h.cur as *mut u8;
            h.cur += size;
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            let h = &mut *self.0.get();
            let c = class_of(&l);
            *(p as *mut *mut u8) = h.free[c];
            h.free[c] = p;
        }
    }

    /// ---- sdkdx ---- 패닉 자리를 로그로 남기고 멈춘다: `panic: src/lib.rs:42:9: 메시지`.
    /// 게임(클라·isrv)은 이 줄을 기억했다가 모드를 끌 때 알림·로그에 같이 보인다 (옛 게임은 로그 한 줄로만 보인다).
    /// 메시지는 기본으로 고정 글만 (`panic!("…")`·`unwrap()` — 형식 코드를 안 끌어온다). 기능 `panic-message` 면 고정 버퍼(240 바이트)에
    /// 형식대로 (`expect("…")`·`panic!("{x}")` 도 나온다) — 형식 코드를 안 쓰던 모드는 약 8 KB 커진다 (예제 38개 실측 +7.9 KB 안팎).
    #[panic_handler]
    fn panic(info: &core::panic::PanicInfo) -> ! {
        let loc = info.location().map(|l| (l.file(), l.line(), l.column()));
        #[cfg(feature = "panic-message")]
        {
            let mut b = crate::rt::FixBuf { b: [0; 240], n: 0 };
            let _ = core::fmt::write(&mut b, format_args!("{}", info.message()));
            crate::rt::panic_log(loc, Some(b.as_str()));
        }
        #[cfg(not(feature = "panic-message"))]
        crate::rt::panic_log(loc, info.message().as_str());
        core::arch::wasm32::unreachable()
    }
}

/// ---- sdkdx ---- 넘치면 자르는 고정 버퍼 (UTF-8 경계는 지킨다)
#[doc(hidden)]
pub struct FixBuf<const N: usize> {
    pub b: [u8; N],
    pub n: usize,
}

impl<const N: usize> FixBuf<N> {
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl<const N: usize> core::fmt::Write for FixBuf<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.chars() {
            let l = c.len_utf8();
            if self.n + l > N {
                return Ok(());
            }
            c.encode_utf8(&mut self.b[self.n..self.n + l]);
            self.n += l;
        }
        Ok(())
    }
}

/// ---- sdkdx ---- 패닉 로그 한 줄 (`panic: 파일:줄:칸: 메시지`). 할당 없이 고정 버퍼에 쓴다 (패닉 중 할당기를 믿지 않는다)
#[doc(hidden)]
pub fn panic_log(loc: Option<(&str, u32, u32)>, msg: Option<&str>) {
    let mut buf = [0u8; 512];
    let n = panic_line(&mut buf, loc, msg);
    crate::log(core::str::from_utf8(&buf[..n]).unwrap_or("panic"));
}

/// 패닉 줄을 `buf` 에 쓴다 (넘치는 글은 자른다, UTF-8 경계는 지킨다). 쓴 바이트 수
pub fn panic_line(buf: &mut [u8], loc: Option<(&str, u32, u32)>, msg: Option<&str>) -> usize {
    struct W<'a> {
        b: &'a mut [u8],
        at: usize,
    }
    impl W<'_> {
        fn s(&mut self, s: &str) {
            for (i, c) in s.char_indices() {
                let l = c.len_utf8();
                if self.at + l > self.b.len() {
                    return;
                }
                self.b[self.at..self.at + l].copy_from_slice(&s.as_bytes()[i..i + l]);
                self.at += l;
            }
        }
        fn n(&mut self, mut v: u32) {
            let mut t = [0u8; 10];
            let mut k = 0;
            loop {
                t[k] = b'0' + (v % 10) as u8;
                k += 1;
                v /= 10;
                if v == 0 {
                    break;
                }
            }
            while k > 0 {
                k -= 1;
                if self.at < self.b.len() {
                    self.b[self.at] = t[k];
                    self.at += 1;
                }
            }
        }
    }
    let mut w = W { b: buf, at: 0 };
    w.s("panic: ");
    match loc {
        Some((f, l, c)) => {
            w.s(f);
            w.s(":");
            w.n(l);
            w.s(":");
            w.n(c);
        }
        None => w.s("(자리 모름)"),
    }
    w.s(": ");
    w.s(msg.unwrap_or("(형식 있는 메시지)"));
    w.at
}

/// v2 out 버퍼 규약: `f(ptr, len)` 은 쓴 바이트 수, 모자라면 필요한 바이트 수의 음수.
/// `cap` 으로 한 번 불러 보고 모자라면 정확한 크기로 한 번 더 부른다.
/// 처음 버퍼(cap ≥ 1)보다 작은 음수(예: -1)는 "없음" 으로 보고 `None`.
pub fn read_out(cap: usize, f: impl Fn(u32, u32) -> i32) -> Option<alloc::vec::Vec<u8>> {
    let mut buf = alloc::vec![0u8; cap.max(1)];
    let mut n = f(buf.as_mut_ptr() as u32, buf.len() as u32);
    if n < 0 {
        let need = n.unsigned_abs() as usize;
        if need <= buf.len() {
            return None;
        }
        buf.resize(need, 0);
        n = f(buf.as_mut_ptr() as u32, buf.len() as u32);
        if n < 0 {
            return None;
        }
    }
    buf.truncate((n as usize).min(buf.len()));
    Some(buf)
}
