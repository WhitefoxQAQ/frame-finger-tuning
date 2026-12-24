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
