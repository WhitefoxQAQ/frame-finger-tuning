//! Steam Frame reports a handed role and, on older builds, a model name.
use super::{table, P};
use std::ffi::{c_char, CStr};

#[repr(C)]
struct Props {
    read: unsafe extern "C" fn(P, u64, *mut Read, u32) -> i32,
    write: usize,
    err: usize,
    container: unsafe extern "C" fn(P, u32) -> u64,
}
#[repr(C)]
struct Read {
    key: i32,
    buf: P,
    size: u32,
    tag: u32,
    needed: u32,
    err: i32,
}

fn model_role(name: &[u8]) -> i32 {
    if [b"Roy_Left".as_slice(), b"Steam_Frame_Controller_Left"]
        .iter()
        .any(|v| name.eq_ignore_ascii_case(v))
    {
        1
    } else if [b"Roy_Right".as_slice(), b"Steam_Frame_Controller_Right"]
        .iter()
        .any(|v| name.eq_ignore_ascii_case(v))
    {
        2
    } else {
        0
    }
}

#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_model_role(name: *const c_char) -> i32 {
    if name.is_null() {
        return 0;
    }
    model_role(CStr::from_ptr(name).to_bytes())
}

// One SDK batch per candidate. Check individual results because older
// Frame drivers may supply a model name but no role hint.
impl Read {
    fn new(key: i32, tag: u32, buf: &mut [u8]) -> Self {
        Self {
            key,
            tag,
            buf: buf.as_mut_ptr().cast(),
            size: buf.len() as u32,
            needed: 0,
            err: -1,
        }
    }
    fn ok(&self, tag: u32) -> bool {
        self.err == 0 && self.tag == tag && self.needed > 0 && self.needed <= self.size
    }
    fn name<'a>(&self, buf: &'a [u8]) -> Option<&'a [u8]> {
        if !self.ok(5) {
            return None;
        }
        CStr::from_bytes_with_nul(buf.get(..self.needed as usize)?)
            .ok()
            .map(CStr::to_bytes)
    }
}
unsafe fn side(props: P, c: u64) -> Option<usize> {
    if c == 0 {
        return None;
    }
    let mut kind = [0; 128];
    let mut hint = [0; 4];
    let mut model = [0; 128];
    let mut batch = [
        Read::new(7000, 5, &mut kind),
        Read::new(3007, 2, &mut hint),
        Read::new(1001, 5, &mut model),
    ];
    (table::<Props>(props).read)(props, c, batch.as_mut_ptr(), batch.len() as u32);
    if batch[0].name(&kind)? != b"frame_controller" {
        return None;
    }
    let role = if batch[1].ok(2) && batch[1].needed == 4 {
        i32::from_ne_bytes(hint)
    } else {
        0
    };
    match if role == 0 {
        model_role(batch[2].name(&model)?)
    } else {
        role
    } {
        1 => Some(0),
        2 => Some(1),
        _ => None,
    }
}
#[allow(dead_code)] // Headset only
pub(super) unsafe fn candidates(props: P, connected: u64) -> [u64; 2] {
    let mut roles = [0; 2];
    // Never ask SteamVR for containers or properties of absent devices.
    let mut pending = connected & !1;
    while pending != 0 {
        let id = pending.trailing_zeros();
        pending &= pending - 1;
        let c = (table::<Props>(props).container)(props, id);
        if let Some(hand) = side(props, c) {
            roles[hand] |= 1u64 << id;
        }
    }
    roles
}
#[allow(dead_code)] // PC companion uses property-only discovery.
pub(super) unsafe fn ids(props: P) -> [u32; 2] {
    let mut ids = [64; 2];
    for i in 1..64 {
        let c = (table::<Props>(props).container)(props, i);
        if let Some(side) = side(props, c) {
            if ids[side] == 64 {
                ids[side] = i;
            }
            if !ids.contains(&64) {
                break;
            }
        }
    }
    ids
}
#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "C" fn container(_: P, id: u32) -> u64 {
        id as u64
    }
    unsafe extern "C" fn read(_: P, c: u64, r: *mut Read, n: u32) -> i32 {
        if n != 3 {
            return 1;
        }
        for r in std::slice::from_raw_parts_mut(r, n as usize) {
            let data: &[u8] = match (c, r.key) {
                (1, 7000) => b"other\0",
                (2..=6, 7000) => b"frame_controller\0",
                (2, 1001) => b"Roy_Left\0",
                (3, 1001) => b"Steam_Frame_Controller_Right\0",
                (4, 3007) => &2i32.to_ne_bytes(),
                (4, 1001) => b"Roy_Left\0",
                (5, 3007) => &0i32.to_ne_bytes(),
                (5, 1001) => b"Steam_Frame_Controller_Left\0",
                (6, 1001) => b"unknown\0",
                _ => continue,
            };
            data.as_ptr()
                .copy_to_nonoverlapping(r.buf.cast(), data.len());
            r.needed = data.len() as u32;
            r.err = 0;
        }
        0
    }
    #[test]
    fn mixed_names_and_role_priority() {
        let methods = Props {
            read,
            write: 0,
            err: 0,
            container,
        };
        let instance = &methods as *const Props;
        let p = std::ptr::from_ref(&instance) as P;
        unsafe {
            assert_eq!(ids(p), [2, 3]);
            // The headset must also see later devices with the same role.
            assert_eq!(candidates(std::ptr::null_mut(), 1), [0, 0]);
            assert_eq!(candidates(p, (1 << 3) | (1 << 5)), [1 << 5, 1 << 3]);
            assert_eq!(
                candidates(p, u64::MAX),
                [(1 << 2) | (1 << 5), (1 << 3) | (1 << 4)]
            );
            assert_eq!(side(p, 1), None);
            assert_eq!(side(p, 4), Some(1));
            assert_eq!(side(p, 5), Some(0));
            assert_eq!(side(p, 6), None);
            assert_eq!(framecurl_model_role(c"Roy_Right".as_ptr()), 2);
        }
    }
}
