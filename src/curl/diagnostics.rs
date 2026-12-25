//! Aggregate changes, never store a gesture trace or feed the counters back
//! into calibration. A rapid movement is not necessarily sensor noise.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

#[derive(Clone, Copy, Default)]
pub struct Reading {
    pub raw: [Option<f32>; 5],
    pub output: [Option<f32>; 5],
    pub native: u32,
}
type Counts = [[u32; 3]; 5];
pub struct Stats {
    totals: [[AtomicU32; 3]; 5],
    history: Mutex<VecDeque<(u64, Counts)>>,
}
impl Stats {
    const fn new() -> Self {
        Self {
            totals: [const { [const { AtomicU32::new(0) }; 3] }; 5],
            history: Mutex::new(VecDeque::new()),
        }
    }
    pub fn observe(&self, old: &Reading, new: &Reading, dt: f32) {
        if !(0.0..=0.030).contains(&dt) {
            return;
        }
        let jump =
            |a: Option<f32>, b: Option<f32>| matches!((a,b),(Some(a),Some(b)) if (a-b).abs()>=0.20);
        for i in 0..5 {
            let changed = i > 0 && (old.native ^ new.native) & (1 << (i - 1)) != 0;
            for (count, flag) in self.totals[i].iter().zip([
                jump(old.raw[i], new.raw[i]),
                jump(old.output[i], new.output[i]),
                changed,
            ]) {
                if flag {
                    count.fetch_add(1, Relaxed);
                }
            }
        }
    }
    // Called by the file worker. One snapshot per 500 ms maintenance tick.
    fn recent(&self, now: u64) -> Counts {
        let cur = self
            .totals
            .each_ref()
            .map(|row| row.each_ref().map(|v| v.load(Relaxed)));
        let Ok(mut history) = self.history.try_lock() else {
            return [[0; 3]; 5];
        };
        if history.is_empty() {
            history.push_back((now, [[0; 3]; 5]));
        }
        history.push_back((now, cur));
        while history.len() > 130
            || history
                .get(1)
                .is_some_and(|(t, _)| now.saturating_sub(*t) >= 60000)
        {
            history.pop_front();
        }
        let start = history[0].1;
        std::array::from_fn(|i| std::array::from_fn(|j| cur[i][j].wrapping_sub(start[i][j])))
    }
    pub fn summary(&self, now: u64) -> String {
        self.recent(now)
            .map(|[a, b, c]| format!("{a},{b},{c}"))
            .join(";")
    }
}
pub static HANDS: [Stats; 2] = [const { Stats::new() }; 2];
#[test]
fn changes_are_independent_and_expire() {
    let s = Stats::new();
    s.recent(0);
    let mut before = Reading::default();
    before.raw[0] = Some(0.0);
    before.output[4] = Some(0.8);
    let mut after = before;
    after.raw[0] = Some(0.4);
    after.raw[2] = Some(0.8); // first sample is not a jump
    after.output[4] = Some(0.1);
    after.native = 8;
    s.observe(&before, &after, 0.010);
    s.observe(&after, &before, 0.040);
    assert_eq!(s.summary(500), "1,0,0;0,0,0;0,0,0;0,0,0;0,1,1");
    assert_eq!(s.recent(60501), [[0; 3]; 5]);
}
