//! P4 동기 전송. 규약은 docs/lanes/mods-p4.md.
pub mod wire;
use alloc::vec::Vec;
pub use wire::*;
#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_p4"))]
extern "C" {
    #[link_name = "p4_call"]
    fn host_call(k: u32, p: u32, n: u32, out: u32, cap: u32) -> i32;
    #[link_name = "is_server"]
    fn host_server() -> i32;
}
pub fn is_server() -> bool {
    unsafe { host_server() != 0 }
}
pub fn call(k: u32, payload: &[u8]) -> Result<Vec<u8>, i32> {
    wire::validate(k, payload).ok_or(BAD)?;
    let mut b = alloc::vec![0;MAX_DATA];
    let n = unsafe {
        host_call(
            k,
            payload.as_ptr() as u32,
            payload.len() as u32,
            b.as_mut_ptr() as u32,
            b.len() as u32,
        )
    };
    if n < 0 {
        return Err(n);
    }
    if n as usize > b.len() {
        return Err(BAD);
    }
    b.truncate(n as usize);
    Ok(b)
}
fn number(k: u32, t: Target, n: Option<(u64, bool)>) -> Result<u64, i32> {
    let mut b = t.encode();
    if let Some((n, sim)) = n {
        b.extend_from_slice(&n.to_le_bytes());
        b.push(sim as u8);
    }
    match call(k, &b) {
        Ok(b) => Ok(u64::from_le_bytes(b.try_into().map_err(|_| BAD)?)),
        Err(MISSING) => Ok(0),
        Err(e) => Err(e),
    }
}
pub mod energy {
    use super::*;
    pub fn offer(pos: Pos, side: Side, n: u64) -> Result<u64, i32> {
        offer_simulated(pos, side, n, false)
    }
    pub fn offer_simulated(pos: Pos, side: Side, n: u64, simulate: bool) -> Result<u64, i32> {
        number(
            kind::ENERGY_OFFER,
            Target { pos, side },
            Some((n, simulate)),
        )
    }
    pub fn extract(pos: Pos, side: Side, n: u64, simulate: bool) -> Result<u64, i32> {
        number(
            kind::ENERGY_EXTRACT,
            Target { pos, side },
            Some((n, simulate)),
        )
    }
    pub fn stored(pos: Pos, side: Side) -> Result<u64, i32> {
        number(kind::ENERGY_STORED, Target { pos, side }, None)
    }
    pub fn capacity(pos: Pos, side: Side) -> Result<u64, i32> {
        number(kind::ENERGY_CAPACITY, Target { pos, side }, None)
    }
}
pub mod item {
    use super::*;
    pub fn insert(pos: Pos, side: Side, stack: &P4Stack, simulate: bool) -> Result<P4Stack, i32> {
        let mut b = Target { pos, side }.encode();
        b.push(simulate as u8);
        b.extend(stack.encode().ok_or(BAD)?);
        match call(kind::ITEM_INSERT, &b) {
            Ok(r) => P4Stack::decode(&r).ok_or(BAD),
            Err(MISSING) => Ok(stack.clone()),
            Err(e) => Err(e),
        }
    }
    pub fn extract(
        pos: Pos,
        side: Side,
        slot: u32,
        max: u8,
        simulate: bool,
    ) -> Result<P4Stack, i32> {
        let mut b = Target { pos, side }.encode();
        b.extend_from_slice(&slot.to_le_bytes());
        b.push(max);
        b.push(simulate as u8);
        match call(kind::ITEM_EXTRACT, &b) {
            Ok(r) => P4Stack::decode(&r).ok_or(BAD),
            Err(MISSING) => Ok(P4Stack::default()),
            Err(e) => Err(e),
        }
    }
    pub fn slots(pos: Pos, side: Side) -> Result<u32, i32> {
        match call(kind::ITEM_SLOTS, &Target { pos, side }.encode()) {
            Ok(r) => Ok(u32::from_le_bytes(r.try_into().map_err(|_| BAD)?)),
            Err(MISSING) => Ok(0),
            Err(e) => Err(e),
        }
    }
}
/// 조회는 &self, 실제 쓰기는 set 한 곳. simulate는 set을 호출하지 않는다.
pub trait EnergyStorage {
    fn stored(&self, _: Target) -> u64 {
        0
    }
    fn capacity(&self, _: Target) -> u64 {
        0
    }
    fn set_energy(&mut self, _: Target, _: u64) -> bool {
        false
    }
    fn offer_limit(&self, _: Target) -> u64 {
        u64::MAX
    }
    fn extract_limit(&self, _: Target) -> u64 {
        u64::MAX
    }
}
/// 슬롯은 면에 노출된 논리 슬롯. set은 성공 여부를 반환하며 실패하면 상태를 보존해야 한다.
pub trait ItemSlots {
    fn slots(&self, _: Target) -> u32 {
        0
    }
    fn get(&self, _: Target, _: u32) -> P4Stack {
        P4Stack::default()
    }
    fn set_item(&mut self, _: Target, _: u32, _: P4Stack) -> bool {
        false
    }
    fn limit(&self, _: Target, _: u32, _: &P4Stack) -> u8 {
        64
    }
    fn can_extract(&self, _: Target, _: u32) -> bool {
        true
    }
}
pub fn dispatch<P: EnergyStorage + ItemSlots>(p: &mut P, k: u32, b: &[u8]) -> Option<Vec<u8>> {
    let (t, simulate) = wire::validate(k, b)?;
    match k {
        1 | 2 => {
            let q = EnergyRequest::decode(b)?;
            let stored = p.stored(t);
            let n = if k == 1 {
                q.amount
                    .min(p.capacity(t).saturating_sub(stored))
                    .min(p.offer_limit(t))
            } else {
                q.amount.min(stored).min(p.extract_limit(t))
            };
            let accepted = if simulate
                || n == 0
                || p.set_energy(t, if k == 1 { stored + n } else { stored - n })
            {
                n
            } else {
                0
            };
            Some(accepted.to_le_bytes().to_vec())
        }
        3 => Some(p.stored(t).to_le_bytes().to_vec()),
        4 => Some(p.capacity(t).to_le_bytes().to_vec()),
        7 => Some(p.slots(t).to_le_bytes().to_vec()),
        5 => {
            let mut left = P4Stack::decode(&b[14..])?;
            for slot in 0..p.slots(t).min(4096) {
                if left.count == 0 {
                    break;
                }
                let old = p.get(t, slot);
                if old.count != 0
                    && (old.id != left.id || old.damage != left.damage || old.nbt != left.nbt)
                {
                    continue;
                }
                let n = left
                    .count
                    .min(p.limit(t, slot, &left).min(127).saturating_sub(old.count));
                if n == 0 {
                    continue;
                }
                let mut next = left.clone();
                next.count = old.count + n;
                if simulate || p.set_item(t, slot, next) {
                    left.count -= n;
                }
            }
            if left.count == 0 {
                left = P4Stack::default()
            }
            left.encode()
        }
        6 => {
            let slot = u32::from_le_bytes(b[13..17].try_into().ok()?);
            if slot >= p.slots(t) || !p.can_extract(t, slot) {
                return P4Stack::default().encode();
            }
            let mut got = p.get(t, slot);
            let mut left = got.clone();
            got.count = got.count.min(b[17]);
            left.count -= got.count;
            if left.count == 0 {
                left = P4Stack::default()
            }
            if got.count == 0 || (!simulate && !p.set_item(t, slot, left)) {
                got = P4Stack::default()
            }
            got.encode()
        }
        _ => None,
    }
}
/// 제공 함수가 있는 것 자체가 규약 등록이다. factory는 호출마다 짧게 빌리는 저장소 어댑터.
#[macro_export]
macro_rules! p4_provider {
    ($factory:expr) => {
        #[no_mangle]
        pub extern "C" fn mc_p4(kind: u32, ptr: u32, len: u32) -> u64 {
            let b = unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) };
            let mut provider = $factory;
            match $crate::p4::dispatch(&mut provider, kind, b) {
                Some(reply) => {
                    let p = $crate::rt::event_buf(reply.len() as u32);
                    unsafe {
                        core::ptr::copy_nonoverlapping(reply.as_ptr(), p as *mut u8, reply.len());
                    }
                    ((reply.len() as u64) << 32) | p as u64
                }
                None => u64::MAX,
            }
        }
    };
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Boxed {
        n: u64,
        stack: P4Stack,
        writes: u32,
    }
    impl EnergyStorage for Boxed {
        fn stored(&self, _: Target) -> u64 {
            self.n
        }
        fn capacity(&self, _: Target) -> u64 {
            100
        }
        fn set_energy(&mut self, _: Target, n: u64) -> bool {
            self.n = n;
            self.writes += 1;
            true
        }
    }
    impl ItemSlots for Boxed {
        fn slots(&self, _: Target) -> u32 {
            1
        }
        fn get(&self, _: Target, _: u32) -> P4Stack {
            self.stack.clone()
        }
        fn set_item(&mut self, _: Target, _: u32, s: P4Stack) -> bool {
            self.stack = s;
            self.writes += 1;
            true
        }
    }
    #[test]
    fn simulate_and_partial_transfer() {
        let mut p = Boxed {
            n: 90,
            stack: P4Stack::default(),
            writes: 0,
        };
        let mut q = EnergyRequest {
            x: 0,
            y: 4,
            z: 0,
            side: Side::West,
            amount: 20,
            simulate: true,
        };
        assert_eq!(
            dispatch(&mut p, 1, &q.encode()),
            Some(10u64.to_le_bytes().to_vec())
        );
        assert_eq!((p.n, p.writes), (90, 0));
        q.simulate = false;
        dispatch(&mut p, 1, &q.encode()).unwrap();
        assert_eq!((p.n, p.writes), (100, 1));
        let stack = P4Stack {
            id: 1,
            count: 70,
            damage: 0,
            nbt: alloc::vec![10, 0, 0, 0],
        };
        let mut b = Target {
            pos: Pos { x: 0, y: 4, z: 0 },
            side: Side::Up,
        }
        .encode();
        b.push(1);
        b.extend(stack.encode().unwrap());
        assert_eq!(
            P4Stack::decode(&dispatch(&mut p, 5, &b).unwrap())
                .unwrap()
                .count,
            6
        );
        assert_eq!(p.writes, 1);
        b[13] = 0;
        dispatch(&mut p, 5, &b).unwrap();
        assert_eq!(p.stack.nbt, stack.nbt);
        assert_eq!(p.stack.count, 64);
    }
}
