//! Steam Frame. In-process OpenVR add-on, loaded by vrpathreg.
mod channels;
mod controller;
mod diagnostics;
mod filter;
mod native;
mod poses;
#[cfg(target_os = "linux")]
mod relay;
mod routing;
mod separation;
mod smoothing;
mod thumb;
static REF: OnceLock<[Hand; 4]> = OnceLock::new();
static MODE: AtomicU32 = AtomicU32::new(0);
static SESSION: AtomicU64 = AtomicU64::new(0);
static CLOCK: OnceLock<Instant> = OnceLock::new();
fn ms() -> u64 {
    CLOCK.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_live(active: bool) {
    if active {
        SESSION.store(ms() + 650, Release);
    } else if SESSION.swap(0, AcqRel) != 0 {
        thumb::clear(0);
        thumb::clear(1);
        channels::reset();
        for i in 0..2 {
            METER_TIME[i].store(0, Release);
            if let Ok(mut cache) = CACHE[i].try_lock() {
                *cache = None;
            }
        }
    }
}
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_refs_ready() -> bool {
    REF.get().is_some()
}

fn get_refs() -> Option<[Hand; 4]> {
    let b = fs::read(home().join("reference.bin")).ok()?;
    if b.len() != std::mem::size_of::<[Hand; 4]>() {
        return None;
    }
    let h = unsafe { b.as_ptr().cast::<[Hand; 4]>().read_unaligned() };
    (h.iter().all(valid) && (0..2).all(|s| filter::angle(h[s * 2][8], h[s * 2 + 1][8]) > 65.))
        .then_some(h)
}
use filter::{valid, Bone, Hand};
use std::{
    ffi::{c_char, c_void, CStr},
    fs,
    path::PathBuf,
    ptr,
    sync::{
        atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*},
        Mutex, OnceLock,
    },
    time::Instant,
};
type P = *mut c_void;
type S = *const c_char;
type Update = unsafe extern "C" fn(P, u64, i32, *const Bone, u32) -> i32;
#[repr(C)]
struct Input005 {
    boolean: usize,
    update_bool: usize,
    scalar: usize,
    update_scalar: usize,
    haptic: usize,
    create_skeleton: usize,
    update_skeleton: AtomicUsize,
}
#[repr(C)]
struct Context {
    get: unsafe extern "C" fn(P, S, *mut i32) -> P,
}
const SERVER: &str = "/opt/steamvr/bin/linuxarm64/vrserver";
extern "C" {
    fn getpagesize() -> i32;
    fn mprotect(addr: P, len: usize, prot: i32) -> i32;
}
fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(".local/share/frame-finger-release/state/settings-ui")
}
fn report(s: &str) {
    let p = home();
    if fs::write(
        p.join("curl-status.tmp"),
        format!("pid={} {s}\n", std::process::id()),
    )
    .is_ok()
    {
        let _ = fs::rename(p.join("curl-status.tmp"), p.join("curl-status.txt"));
    }
}
static ORIG: OnceLock<Update> = OnceLock::new();
static API: AtomicUsize = AtomicUsize::new(0);
static PROPS: AtomicUsize = AtomicUsize::new(0);
use routing::{Pair, NONE};
static SELECTED: Pair = Pair::empty();
static BOUND: Pair = Pair::empty();
static SEEN: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
// Keep the public skeleton path independent from scalar observation.
static SKELETON_DEVICES: AtomicU64 = AtomicU64::new(0);
static SKELETON_UNTIL: AtomicU64 = AtomicU64::new(0);
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_skeleton_devices(devices: u64) {
    SKELETON_DEVICES.store(devices, Release);
    SKELETON_UNTIL.store(if devices == 0 { 0 } else { ms() + 650 }, Release);
}
fn route_masks(ids: [u32; 2], mode: u32, scalar: u32, devices: u64) -> (u32, u32) {
    let mut hands = 0;
    for (side, id) in ids.into_iter().enumerate() {
        if (1..64).contains(&id) && devices & (1u64 << id) != 0 {
            hands |= 1 << side;
        }
    }
    let caps = hands & scalar;
    (
        if mode & 7 != 0 {
            hands
        } else if mode & 8 != 0 {
            caps
        } else {
            0
        },
        caps,
    )
}
fn connected(t: u64) -> u64 {
    if SKELETON_UNTIL.load(Acquire) > t {
        SKELETON_DEVICES.load(Acquire)
    } else {
        0
    }
}
fn bindings(t: u64) -> [u32; 2] {
    if SESSION.load(Acquire) > t {
        BOUND.get()
    } else {
        [NONE; 2]
    }
}
fn routes(ids: [u32; 2], mode: u32) -> (u32, u32) {
    let t = ms();
    route_masks(ids, mode, routing::matching(ids, bindings(t)), connected(t))
}
#[test]
fn independent_bone_route_requires_identity_and_connection() {
    let ids = [4, 3];
    assert_eq!(route_masks(ids, 13, 0, 24), (3, 0));
    assert_eq!(route_masks(ids, 13, 1, 24), (3, 1));
    assert_eq!(route_masks(ids, 13, 3, 16), (1, 1));
    assert_eq!(route_masks(ids, 13, 3, 0), (0, 0));
    assert_eq!(route_masks([64, 0], 13, 3, u64::MAX), (0, 0));
    assert_eq!(route_masks(ids, 8, 0, 24), (0, 0));
    assert_eq!(route_masks(ids, 0, 0, 24), (0, 0));
}
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_hands(left: u32, right: u32) {
    let new = [left, right];
    let old = BOUND.replace(new);
    for (side, id) in old.into_iter().enumerate() {
        if id != NONE && id != new[side] {
            // The census may already have registered the new role's channels.
            if !new.contains(&id) {
                channels::clear_device(id);
            }
            reset_side(side);
        }
    }
}
fn reset_side(side: usize) {
    METER_TIME[side].store(0, Release);
    thumb::clear(side);
    if let Ok(mut cache) = CACHE[side].try_lock() {
        *cache = None;
    }
}
static SPREAD_MODE: AtomicU32 = AtomicU32::new(0);
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_spread_mode(mode: u32) {
    SPREAD_MODE.store(if mode <= 2 { mode } else { 0 }, Release);
}
static SPREAD: AtomicU32 = AtomicU32::new(50);
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_spread(percent: u32) {
    if percent <= 100 {
        SPREAD.store(percent, Release);
    }
}
static SMOOTHING: AtomicU32 = AtomicU32::new(smoothing::DEFAULT);
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_smoothing(percent: u32) {
    if percent <= smoothing::MAX {
        SMOOTHING.store(percent, Release);
    }
}
static NATIVE_MASK: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static METER_INDEX_PADS: [[AtomicU32; 2]; 2] =
    [const { [const { AtomicU32::new(u32::MAX) }; 2] }; 2];
static METER_JOINTS: [[AtomicU32; 2]; 2] = [const { [const { AtomicU32::new(u32::MAX) }; 2] }; 2];
fn joints(side: usize) -> [i32; 2] {
    let stamp = METER_TIME[side].load(Acquire);
    if stamp == 0
        || ms().saturating_sub(stamp) > 120
        || METER_MODE[side].load(Acquire) != MODE.load(Acquire)
    {
        return [-1; 2];
    }
    METER_JOINTS[side].each_ref().map(|v| {
        let x = f32::from_bits(v.load(Relaxed));
        if x.is_finite() {
            (x * 1000.).round() as i32
        } else {
            -1
        }
    })
}
static METER_PAD: [AtomicU64; 2] = [const { AtomicU64::new(u64::MAX) }; 2];
static METER_MODE: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static METER_VALUES: [[AtomicU32; 5]; 2] = [const { [const { AtomicU32::new(u32::MAX) }; 5] }; 2];
static METER_TIME: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static CALLS: AtomicU64 = AtomicU64::new(0);
// Only successful submissions for the matching live controller advance this counter.
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_observations(id: u32) -> u64 {
    if id == 0 || id >= 64 || SESSION.load(Acquire) <= ms() {
        return 0;
    }
    let [left, right] = SELECTED.get();
    let bound = BOUND.get();
    if id == left && id == bound[0] {
        COUNTS[0].load(Acquire)
    } else if id == right && id == bound[1] {
        COUNTS[1].load(Acquire)
    } else {
        0
    }
}
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
static LARGEST: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
struct History {
    reading: diagnostics::Reading,
    when: Instant,
    handle: u64,
    hand: Hand,
    raw: Hand,
    tracking: smoothing::Tracking,
    press_lock: smoothing::PressLock,
    mode: u32,
}
static CACHE: [Mutex<Option<History>>; 2] = [const { Mutex::new(None) }; 2];
fn pad_settings(txt: &str, bumper: bool) -> Option<[(f32, f32); 2]> {
    let mut it = txt.split_whitespace();
    if it.next()?
        != if bumper {
            "FRAME_BUMPER_1"
        } else {
            "FRAME_THUMB_1"
        }
    {
        return None;
    }
    let mut pair = [(0., 1.); 2];
    for v in &mut pair {
        let enabled = it.next()?.parse::<u32>().ok()?;
        if bumper && it.next()?.parse::<u32>().ok()? > 1 {
            return None;
        }
        let low = it.next()?.parse::<u32>().ok()?;
        let high = it.next()?.parse::<u32>().ok()?;
        if enabled > 1 || low > 900 || !(250..=1000).contains(&high) || high < low + 50 {
            return None;
        }
        if enabled == 1 {
            *v = (low as f32 / 1000., high as f32 / 1000.);
        }
    }
    it.next().is_none().then_some(pair)
}
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_levels(out: *mut i32, len: u32) {
    if out.is_null() || len != 82 {
        return;
    }
    let dest = std::slice::from_raw_parts_mut(out, 82);
    dest.fill(-1);
    if REF.get().is_none() {
        return;
    }
    let mode = MODE.load(Acquire);
    let ids = SELECTED.get();
    let (hands, caps) = routes(ids, mode);
    for (side, id) in ids.into_iter().enumerate() {
        if hands & (1 << side) == 0 {
            continue;
        }
        let level = channels::levels(
            if caps & (1 << side) != 0 {
                id as usize
            } else {
                0
            },
            mode,
        );
        let off = 62 + side * 5;
        dest[72 + side] = level.pads[3].map_or(-1, |v| (v * 1000.).round() as i32);
        for (dst, v) in dest[off..off + 3].iter_mut().zip(level.pads) {
            *dst = v.map_or(-1, |x| (x * 1000.).round() as i32);
        }
        dest[off + 3..off + 5].copy_from_slice(&joints(side));
        for j in 0..2 {
            dest[44 + side * 2 + j] = level.before[j]
                .map(|v| (v * 1000.).round() as i32)
                .unwrap_or(-1);
        }
        dest[48 + side * 4..52 + side * 4].copy_from_slice(&level.windows);
        dest[56 + side] = level.policy;
        dest[58 + 2 * side..60 + 2 * side].copy_from_slice(&level.thresholds);
        dest[side * 16] = level.source as i32;
        for j in 0..3 {
            dest[32 + 4 * side + j] = (level.zones[j] * 1000.).round() as i32;
        }
        let last = METER_TIME[side].load(Acquire);
        let fresh =
            last > 0 && ms().saturating_sub(last) < 120 && METER_MODE[side].load(Acquire) == mode;
        if fresh && caps & (1 << side) != 0 {
            for j in 0..2 {
                let out = f32::from_bits(METER_INDEX_PADS[side][j].load(Relaxed));
                if out.is_finite() {
                    dest[74 + 2 * side + j] = (out * 1000.).round() as i32;
                }
                dest[78 + 2 * side + j] = (level.press[j] * 1000.).round() as i32;
            }
        }
        if level.target[0].is_some() {
            if let Some(mut p) = thumb::location(side, level.signal, level.contact, false) {
                let packed = METER_PAD[side].load(Relaxed);
                if fresh && packed != u64::MAX {
                    p.lateral = f32::from_bits((packed >> 32) as u32);
                    p.forward = f32::from_bits(packed as u32);
                }
                dest[35 + side * 4] = 500 + (p.lateral * 10.).round() as i32;
                dest[40 + side] = 500 + (p.forward * 10.).round() as i32;
                dest[42 + side] = (p.contact * 1000.).round() as i32;
            }
        }
        for j in 0..5 {
            let current = f32::from_bits(METER_VALUES[side][j].load(Relaxed));
            let shown = if fresh && current.is_finite() {
                Some(current)
            } else {
                level.target[j].or(level.mapped[j])
            };
            // Blue is always capacitance. Calibration needs the selected unfiltered input.
            for (k, v) in [level.raw[j], shown, level.input[j]]
                .into_iter()
                .enumerate()
            {
                dest[side * 16 + 1 + j * 3 + k] =
                    v.map(|x| (x * 1000.).round() as i32).unwrap_or(-1);
            }
        }
    }
}
#[cfg(test)]
mod calibration_tests {
    #[test]
    fn thumb_settings_roundtrip() {
        use super::pad_settings;
        let thumb_settings = |s: &str| pad_settings(s, false);
        assert_eq!(
            pad_settings("FRAME_BUMPER_1 1 0 260 860 0 1 100 660", true),
            Some([(0.26, 0.86), (0., 1.)])
        );
        assert_eq!(
            pad_settings("FRAME_BUMPER_1 1 0 900 905 1 1 100 900", true),
            None
        );
        assert_eq!(
            thumb_settings("FRAME_THUMB_1 1 100 800 0 250 900"),
            Some([(0.1, 0.8), (0., 1.)])
        );
        for bad in [
            "",
            "FRAME_THUMB_1 1 400 430 0 0 1000",
            "FRAME_THUMB_1 1 0 1000 3 0 1000",
            "FRAME_THUMB_1 0 0 1000 1 0 900 junk",
        ] {
            assert!(thumb_settings(bad).is_none());
        }
    }
}
fn apply_pad_settings(ids: [u32; 2]) {
    separation::update(ids);
    thumb::update(
        fs::read_to_string(home().join("thumb-space.txt"))
            .ok()
            .as_deref(),
    );
    let cfg = fs::read_to_string(home().join("thumb-calibration.txt"))
        .ok()
        .and_then(|v| pad_settings(&v, false))
        .unwrap_or([(0., 1.); 2]);
    let bumper = fs::read_to_string(home().join("bumper-calibration.txt"))
        .ok()
        .and_then(|v| pad_settings(&v, true))
        .unwrap_or([(0.2, 1.); 2]);
    for (side, id) in ids.iter().enumerate() {
        channels::framecurl_window(*id, channels::BUMPER as u32, bumper[side].0, bumper[side].1);
        channels::framecurl_window(*id, 0, cfg[side].0, cfg[side].1);
    }
}
// A single latest-value mailbox. Never pass OpenVR pointers to the worker.
type RouteSnapshot = (Instant, u64, [u64; 2], bool);
static ROUTE_SNAPSHOT: Mutex<Option<RouteSnapshot>> = Mutex::new(None);
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
unsafe fn table<'a, T>(p: P) -> &'a T {
    &**p.cast::<*const T>()
}
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_frame() {
    let now = Instant::now();
    {
        let Ok(mut next) = NEXT.try_lock() else {
            return;
        };
        if next.is_some_and(|n| now < n) {
            return;
        }
        *next = Some(now + std::time::Duration::from_millis(500));
    }
    let p = PROPS.load(Acquire) as P;
    if p.is_null() {
        return;
    }
    let devices = connected(ms());
    let roles = controller::candidates(p, devices);
    let active = API.load(Acquire) as *const Input005;
    let linked = !active.is_null()
        && (*active).update_skeleton.load(Acquire) == smooth as *const () as usize;
    if let Ok(mut slot) = ROUTE_SNAPSHOT.try_lock() {
        *slot = Some((now, devices, roles, linked));
    }
}

// Only called by the provider's joined I/O thread. The SteamVR callback
// continues to expire device/consent leases independently of this worker.
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_maintenance() {
    if PROPS.load(Acquire) == 0 {
        return;
    }
    let snapshot = ROUTE_SNAPSHOT
        .try_lock()
        .ok()
        .and_then(|mut slot| slot.take());
    let Some((observed, devices, roles, linked)) = snapshot else {
        if REF.get().is_some() {
            apply_pad_settings(SELECTED.get());
        }
        return;
    };
    if observed.elapsed().as_millis() > 650 {
        return;
    }
    #[cfg(target_os = "linux")]
    relay::refresh();
    let t = ms();
    let devices = devices & connected(t);
    let bound = bindings(t);
    let previous = SELECTED.get();
    let samples = SEEN.each_ref().map(|n| n.swap(0, Relaxed));
    let mut recent = 0u64;
    for (id, count) in samples.iter().enumerate() {
        if *count != 0 {
            recent |= 1u64 << id;
        }
    }
    let chosen = [0, 1].map(|i| routing::choose(roles[i], devices, bound[i], recent, previous[i]));
    let ids = chosen.map(|(id, _)| id);
    for side in 0..2 {
        if previous[side] != ids[side] {
            reset_side(side);
        }
    }
    apply_pad_settings(ids);
    SELECTED.replace(ids);
    let mode = fs::read_to_string(home().join("curl-mode.txt"))
        .unwrap_or_default()
        .trim()
        .parse::<u32>()
        .unwrap_or(0);
    let mode = if mode <= 30 && mode & 3 != 3 {
        native::effective(mode)
    } else {
        0
    };
    if REF.get().is_none() {
        if let Some(poses) = get_refs() {
            let _ = REF.set(poses);
        }
    }
    let smoothing = SMOOTHING.load(Acquire);
    if mode & 8 == 0 {
        thumb::clear(0);
        thumb::clear(1);
    }
    MODE.store(mode, Release);
    let cnt = COUNTS.each_ref().map(|v| v.load(Relaxed));
    let peak = LARGEST.each_ref().map(|v| v.load(Relaxed));
    let (hands, scalar_hands) = routes(ids, mode);
    let live = hands != 0;
    let caps = ids.map(channels::status);
    let thumb = ids.map(|i| {
        if i < 64 {
            channels::levels(i as usize, 8).raw[0].unwrap_or(-1.)
        } else {
            -1.
        }
    });
    let to_pct = |v: f32| {
        if v < 0. {
            -1
        } else {
            (100. * v).round() as i32
        }
    };
    let ready = linked && live && REF.get().is_some();
    let s = home();
    let _ = fs::write(
        s.join("thumb.tmp"),
        format!(
            "{} {} {} {}\n",
            ready as i32,
            to_pct(thumb[0]),
            to_pct(thumb[1]),
            native::effective(mode)
        ),
    );
    let _ = fs::rename(s.join("thumb.tmp"), s.join("thumb.txt"));
    let [lf, rf] = [0, 1].map(|side| {
        let t = METER_TIME[side].load(Acquire);
        if live && t != 0 && ms().saturating_sub(t) < 120 && METER_MODE[side].load(Acquire) == mode
        {
            NATIVE_MASK[side].load(Relaxed) as i32
        } else {
            -1
        }
    });
    let strength = SPREAD.load(Acquire);
    let [lip, lspread] = joints(0);
    let [rip, rspread] = joints(1);
    // Sample counters here, never format or write from the input callback.
    static LAST_SUBMITTED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let [left_route, right_route] = [0, 1].map(|i| {
        let incoming = samples.get(ids[i] as usize).copied().unwrap_or(0);
        let last = LAST_SUBMITTED[i].swap(cnt[i], Relaxed);
        let submitted = cnt[i].saturating_sub(last);
        let (incoming, submitted) = if previous[i] == ids[i] {
            (incoming, submitted)
        } else {
            (0, 0)
        };
        format!(
            "{},{},{},{:x},{:x},{incoming},{submitted}",
            ids[i],
            bound[i],
            chosen[i].1,
            roles[i],
            roles[i] & devices
        )
    });
    let [changes_left, changes_right] = diagnostics::HANDS.each_ref().map(|s| s.summary(t));
    let correction = channels::compensation_enabled() as u8;
    report(&format!("mode={mode} correction={correction} changes_left={changes_left} changes_right={changes_right} route_left={left_route} route_right={right_route} connected={devices:x} recent_bones={recent:x} relay=direct strength={strength} ip_L_R={lip},{rip} spread_L_R={lspread},{rspread} auto_native_L_R={lf},{rf} scalar_hands={scalar_hands} hands={hands} refs_ready={} live={live} left_caps=[{}] right_caps=[{}] linked={linked} smoothing={smoothing} left={} right={} calls={} frames_L_R={} {} adjusted_LI_LM_RI_RM={} {} {} {} peak_tenths_raw_out_L_R={} {} {} {}",REF.get().is_some(),caps[0],caps[1],ids[0],ids[1],CALLS.load(Relaxed),cnt[0],cnt[1],cnt[2],cnt[3],cnt[4],cnt[5],peak[0],peak[1],peak[2],peak[3]));
}
unsafe extern "C" fn smooth(this: P, h: u64, range: i32, bones: *const Bone, n: u32) -> i32 {
    let Some(&orig) = ORIG.get() else { return 1 };
    CALLS.fetch_add(1, Relaxed);
    let pass = || orig(this, h, range, bones, n);
    let id = (h >> 32) as u32;
    let mode = MODE.load(Acquire);
    if range != 1
        || n != 31
        || id == 0
        || id >= 64
        || mode == 0
        || bones.is_null()
        || !bones.is_aligned()
    {
        return pass();
    }
    SEEN[id as usize].fetch_add(1, Relaxed);
    let ids = SELECTED.get();
    let Some(side) = ids.iter().position(|v| *v == id) else {
        return pass();
    };
    let (hands, caps) = routes(ids, mode);
    if hands & (1 << side) == 0 {
        return pass();
    }
    let Ok(mut slot) = CACHE[side].try_lock() else {
        return pass();
    };
    let raw = &*bones.cast::<Hand>();
    if !valid(raw) {
        *slot = None;
        drop(slot);
        return pass();
    }
    let now = Instant::now();
    let mut output = *raw;
    let Some(reference) = REF.get() else {
        drop(slot);
        return pass();
    };
    // BANK[0] cannot be registered. Discard stale sensor values when
    // replying to a native skeleton without an active scalar route.
    let level = channels::levels(
        if caps & (1 << side) != 0 {
            id as usize
        } else {
            0
        },
        mode,
    );
    let mut target = level.target;
    // Only project Valve joints when required for fallback or grip strength.
    let mut incoming = None;
    let mut estimate = || {
        *incoming.get_or_insert_with(|| {
            native::curls(raw, &reference[side * 2], &reference[side * 2 + 1])
        })
    };
    let native_mask = native::fill_missing(&mut target, mode, &mut estimate);
    // Hybrid mode still mixes mechanical travel once, regardless of the source.
    if mode & 3 == 2 {
        for i in 0..2 {
            if native_mask & (1 << i) != 0 {
                target[i + 1] = target[i + 1].map(|v| poses::value(v, level.press[i], true));
            }
        }
    }
    let previous = slot.as_ref().filter(|s| s.handle == h && s.mode == mode);
    let dt = previous.map_or(0., |s| now.saturating_duration_since(s.when).as_secs_f32());
    let mut press_lock = previous
        .filter(|_| dt < 0.09)
        .map(|s| s.press_lock)
        .unwrap_or_default();
    let mut index_pads = level.index_pads;
    if mode & 3 != 0 {
        press_lock.apply(level.press, &mut target, &mut index_pads);
    }
    let mut extra = level.extra;
    // Keep the direct raw meter and three-zone thumb input unchanged.
    if target[0].is_none() && extra[0].is_some_and(|v| v > 0.) {
        target[0] = Some(0.);
    }
    if target[0].is_none() {
        extra[0] = None;
    }
    if target[1].is_none() {
        extra[1] = None;
    }
    if target[0].is_none()
        || !slot.as_ref().is_some_and(|s| {
            s.handle == h && now.saturating_duration_since(s.when).as_secs_f32() < 1.
        })
    {
        thumb::clear(side);
    }
    if target.iter().all(Option::is_none) {
        *slot = None;
        drop(slot);
        return pass();
    }
    let mut point = if target[0].is_some() {
        thumb::location(side, level.signal, level.contact, true)
    } else {
        None
    };
    let mut tracking = previous.map(|s| s.tracking).unwrap_or_default();
    let smoothing = SMOOTHING.load(Acquire);
    // Unmapped fingers may still be curled in Valve's input. Use those
    // estimates only for grip strength and never overwrite their poses.
    let mut filtered = target;
    if extra[1].is_some() && mode & 4 == 0 {
        filtered[3..5].copy_from_slice(&estimate()[2..4]);
    }
    tracking.apply(&mut filtered, &mut point, dt, smoothing);
    tracking.index_pads(&mut index_pads, dt, smoothing);
    for (v, f) in target.iter_mut().zip(filtered) {
        if v.is_some() {
            *v = f;
        }
    }
    tracking.joints(&mut extra, dt, smoothing);
    extra[1] = extra[1].map(|x| thumb::scaled_spread(x, SPREAD.load(Acquire), &filtered));
    poses::pose(
        &mut output,
        &reference[side * 2],
        &reference[side * 2 + 1],
        target,
    );
    if let Some(p) = point {
        thumb::apply(&mut output, p);
    }
    thumb::articulate(
        &mut output,
        &reference[side * 2],
        &reference[side * 2 + 1],
        target,
        extra,
        thumb::SpreadMode::decode(SPREAD_MODE.load(Acquire)),
    );
    if let Some(old) = previous {
        for j in 0..2 {
            if target[j + 1].is_some() {
                COUNTS[2 + side * 2 + j].fetch_add(1, Relaxed);
            }
        }
        if dt < 0.03 {
            for i in [7, 8, 9, 12, 13, 14] {
                LARGEST[side * 2]
                    .fetch_max((filter::angle(old.raw[i], raw[i]) * 10.) as u32, Relaxed);
                LARGEST[side * 2 + 1].fetch_max(
                    (filter::angle(old.hand[i], output[i]) * 10.) as u32,
                    Relaxed,
                );
            }
        }
    }
    let reading = diagnostics::Reading {
        raw: level.raw,
        output: target,
        native: native_mask,
    };
    if let Some(old) = previous {
        diagnostics::HANDS[side].observe(&old.reading, &reading, dt);
    }
    *slot = Some(History {
        reading,
        when: now,
        handle: h,
        hand: output,
        raw: *raw,
        tracking,
        press_lock,
        mode,
    });
    drop(slot);
    let rc = orig(this, h, range, output.as_ptr(), n);
    if rc == 0 {
        #[cfg(target_os = "linux")]
        relay::publish(side, native::effective(mode) as u8, &output);
        for (dest, v) in METER_INDEX_PADS[side].iter().zip(index_pads) {
            dest.store(v.map(f32::to_bits).unwrap_or(u32::MAX), Relaxed);
        }
        for (dest, v) in METER_JOINTS[side].iter().zip(extra) {
            dest.store(v.map(f32::to_bits).unwrap_or(u32::MAX), Relaxed);
        }
        for (dest, v) in METER_VALUES[side].iter().zip(target) {
            dest.store(v.map(f32::to_bits).unwrap_or(u32::MAX), Relaxed);
        }
        NATIVE_MASK[side].store(native_mask, Relaxed);
        METER_PAD[side].store(
            point.map_or(u64::MAX, |p| {
                ((p.lateral.to_bits() as u64) << 32) | p.forward.to_bits() as u64
            }),
            Relaxed,
        );
        METER_MODE[side].store(mode, Release);
        METER_TIME[side].store(ms(), Release);
        COUNTS[side].fetch_add(1, Relaxed);
    }
    rc
}
// Only the data entry for the SDK's UpdateSkeletonComponent.
// Reject executable or shared data pages, other drivers' callbacks and changed owners.
fn owned(maps: &str, p: usize, perms: &str) -> bool {
    maps.lines().any(|l| {
        let mut parts = l.split_whitespace();
        let Some((a, b)) = parts.next().and_then(|s| s.split_once('-')) else {
            return false;
        };
        parts.next() == Some(perms)
            && parts.last() == Some(SERVER)
            && usize::from_str_radix(a, 16).is_ok_and(|v| p >= v)
            && usize::from_str_radix(b, 16).is_ok_and(|v| p < v)
    })
}
unsafe fn bind_skeleton(api: &Input005, install: bool) -> bool {
    let entry = &api.update_skeleton;
    let addr = ptr::from_ref(entry) as usize;
    let size = getpagesize() as usize;
    let Ok(maps) = fs::read_to_string("/proc/self/maps") else {
        return false;
    };
    if !size.is_power_of_two()
        || !owned(&maps, addr, "r--p")
        || !owned(&maps, api.create_skeleton, "r-xp")
    {
        return false;
    }
    let ours = smooth as *const () as usize;
    let current = entry.load(Acquire);
    let (expected, next) = if install {
        if !owned(&maps, current, "r-xp")
            || ORIG
                .set(std::mem::transmute::<usize, Update>(current))
                .is_err()
        {
            return false;
        }
        (current, ours)
    } else {
        let Some(&old) = ORIG.get() else { return false };
        (ours, old as usize)
    };
    let page = (addr & !(size - 1)) as P;
    if current != expected || mprotect(page, size, 3) != 0 {
        return false;
    }
    let changed = entry
        .compare_exchange(expected, next, AcqRel, Acquire)
        .is_ok();
    if mprotect(page, size, 1) != 0 {
        if changed {
            let _ = entry.compare_exchange(next, expected, AcqRel, Acquire);
        }
        let _ = mprotect(page, size, 1);
        return false;
    }
    changed
}
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_init(ctx: P) -> i32 {
    if ctx.is_null()
        || fs::read_link("/proc/self/exe").ok().as_deref() != Some(std::path::Path::new(SERVER))
    {
        report("inactive wrong-process");
        return 0;
    }
    let get = |s: &CStr| {
        let mut e = 0;
        let p = (table::<Context>(ctx).get)(ctx, s.as_ptr(), &mut e);
        if e == 0 {
            p
        } else {
            ptr::null_mut()
        }
    };
    let p = get(c"IVRProperties_001");
    let driver = get(c"IVRDriverInput_005");
    if p.is_null() || driver.is_null() {
        report("inactive missing-api");
        return 0;
    }
    let api = table::<Input005>(driver);
    if !bind_skeleton(api, true) {
        report("inactive incompatible-interface");
        return 0;
    }
    API.store(ptr::from_ref(api) as usize, Release);
    PROPS.store(p as usize, Release);
    report("waiting for controllers");
    0
}
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_cleanup() {
    if let Ok(mut slot) = ROUTE_SNAPSHOT.try_lock() {
        *slot = None;
    }
    MODE.store(0, Release);
    PROPS.store(0, Release);
    SELECTED.replace([NONE; 2]);
    BOUND.replace([NONE; 2]);
    let p = API.swap(0, AcqRel) as *const Input005;
    if !p.is_null() {
        let _ = bind_skeleton(&*p, false);
    }
    report("stopped");
}

#[test]
fn native_skeleton_without_scalar_session_has_green_output_but_no_calibration_sample() {
    unsafe extern "C" fn accept(_: P, _: u64, _: i32, _: *const Bone, _: u32) -> i32 {
        0
    }
    let open = [Bone {
        pos: [0., 0., 0., 1.],
        q: [1., 0., 0., 0.],
    }; 31];
    let mut closed = open;
    for i in 0..4 {
        for j in 0..3 {
            closed[7 + 5 * i + j].q = [0.8, 0., 0., 0.6];
        }
    }
    let mut hand = open;
    poses::pose(
        &mut hand,
        &open,
        &closed,
        [None, Some(0.6), Some(0.4), Some(0.2), Some(0.8)],
    );
    assert!(ORIG.set(accept).is_ok());
    assert!(REF.set([open, closed, open, closed]).is_ok());
    MODE.store(13, Release);
    SELECTED.replace([53, NONE]);
    BOUND.replace([NONE; 2]);
    SESSION.store(0, Release);
    framecurl_skeleton_devices(1u64 << 53);
    let submit = || unsafe { smooth(ptr::null_mut(), 53u64 << 32 | 1, 1, hand.as_ptr(), 31) };
    assert_eq!(submit(), 0);
    assert_eq!(NATIVE_MASK[0].load(Acquire), 15);
    assert_eq!(COUNTS[0].load(Acquire), 1);
    for (i, expected) in [0.6, 0.4, 0.2, 0.8].into_iter().enumerate() {
        let v = f32::from_bits(METER_VALUES[0][i + 1].load(Acquire));
        assert!((v - expected).abs() < 1e-5);
    }
    assert!(!f32::from_bits(METER_VALUES[0][0].load(Acquire)).is_finite());
    let empty = channels::levels(0, 13);
    assert_eq!(empty.raw, [None; 5]);
    assert_eq!(empty.input, [None; 5]);
    assert_eq!(empty.extra, [None; 2]);
    framecurl_skeleton_devices(0);
    assert_eq!(submit(), 0);
    assert_eq!(COUNTS[0].load(Acquire), 1);
    MODE.store(0, Release);
    SELECTED.replace([NONE; 2]);
}
