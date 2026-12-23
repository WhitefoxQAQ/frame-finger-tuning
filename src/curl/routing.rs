//! Select only a connected controller with the expected hand role. Prefer
//! the live census, then active native skeletons, retaining a stable tie.
use std::sync::atomic::{AtomicU32, Ordering::*};
pub const NONE: u32 = 64;
// Publish both hands together, including when roles swap.
pub struct Pair(AtomicU32);
impl Pair {
    pub const fn empty() -> Self {
        Self(AtomicU32::new(NONE | NONE << 8))
    }
    fn unpack(n: u32) -> [u32; 2] {
        [n & 255, n >> 8]
    }
    pub fn get(&self) -> [u32; 2] {
        Self::unpack(self.0.load(Acquire))
    }
    pub fn replace(&self, ids: [u32; 2]) -> [u32; 2] {
        Self::unpack(self.0.swap(ids[0] | ids[1] << 8, AcqRel))
    }
}
fn contains(mask: u64, id: u32) -> bool {
    (1..NONE).contains(&id) && mask & (1 << id) != 0
}
pub fn matching(ids: [u32; 2], bound: [u32; 2]) -> u32 {
    let mut mask = 0;
    for i in 0..2 {
        if ids[i] < NONE && ids[i] == bound[i] {
            mask |= 1 << i;
        }
    }
    mask
}
pub fn choose(roles: u64, devices: u64, bound: u32, recent: u64, old: u32) -> (u32, &'static str) {
    let connected = roles & devices & !1;
    if connected == 0 {
        return (NONE, "waiting");
    }
    if contains(connected, bound) {
        return (bound, "scalar");
    }
    let active = connected & recent;
    let pool = if active != 0 { active } else { connected };
    let id = if contains(pool, old) {
        old
    } else {
        pool.trailing_zeros()
    };
    (id, if active != 0 { "native" } else { "connected" })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_pair_does_not_block_raw_calibration_or_native_fallback() {
        let roles = [(1 << 6) | (1 << 8), (1 << 7) | (1 << 9)];
        let active = (1 << 8) | (1 << 9);
        let bound = [8, 9];
        let ids = [0, 1].map(|i| choose(roles[i], active, bound[i], 0, [6, 7][i]).0);
        assert_eq!(ids, bound);
        let mask = matching(ids, bound);
        assert_eq!(crate::route_masks(ids, 13, mask, active), (3, 3));
        assert_eq!(
            crate::route_masks(ids, 13, matching(ids, [6, 7]), active),
            (3, 0)
        );
        assert_eq!(crate::route_masks(ids, 8, mask, 1 << 9), (2, 2));
        assert_eq!(crate::route_masks(ids, 0, mask, active).0, 0);
        for id in ids {
            let h = (id as u64) << 32 | 5;
            unsafe {
                crate::channels::framecurl_register(id, h, c"/input/capsense/thumbrest".as_ptr())
            };
            for value in [0., 0.55, 1.] {
                crate::channels::framecurl_sample(h, value);
                assert_eq!(crate::channels::levels(id as usize, 13).raw[0], Some(value));
            }
            crate::channels::clear_device(id);
        }
    }
    #[test]
    fn duplicates_disconnect_reconnect_and_swapped_roles() {
        let left = (1 << 6) | (1 << 8);
        let right = (1 << 7) | (1 << 9);
        let live = (1 << 8) | (1 << 9);
        assert_eq!(choose(left, live, 8, 0, 6), (8, "scalar"));
        assert_eq!(choose(right, live, 9, 0, 7), (9, "scalar"));
        assert_eq!(choose(left, left, 8, 1 << 6, 6), (8, "scalar"));
        assert_eq!(choose(left, left, NONE, 1 << 8, 6), (8, "native"));
        assert_eq!(choose(left, left, NONE, left, 8), (8, "native"));
        assert_eq!(choose(left, 1 << 9, 8, left, 8), (NONE, "waiting"));
        assert_eq!(choose(left, 1 << 6, 8, 0, 8), (6, "connected"));
        assert_eq!(choose(right, live, 8, 1 << 9, 8), (9, "native"));
        assert_eq!(matching([8, 9], [6, 9]), 2);
        assert_eq!(matching([NONE, 9], [NONE, 8]), 0);
        assert_eq!(choose(1 << 63, u64::MAX, NONE, 0, NONE), (63, "connected"));
        let pair = Pair::empty();
        assert_eq!(pair.replace([8, 9]), [NONE; 2]);
        assert_eq!(pair.replace([9, 8]), [8, 9]);
        assert_eq!(pair.get(), [9, 8]);
    }
}
