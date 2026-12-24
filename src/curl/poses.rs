use crate::filter::{blend, Hand};
pub fn value(c: f32, press: f32, hybrid: bool) -> f32 {
    let c = c.clamp(0., 1.);
    if hybrid {
        0.60 * c + 0.40 * press.clamp(0., 1.)
    } else {
        c
    }
}
/// Apply only the selected curl values. Leave wrist and all button inputs alone.
pub fn pose(out: &mut Hand, open: &Hand, fist: &Hand, values: [Option<f32>; 5]) {
    for (i, c) in values.into_iter().enumerate() {
        let Some(v) = c.filter(|v| (0.0..=1.0).contains(v)) else {
            continue;
        };
        let (start, end) = if i == 0 {
            (2, 6)
        } else {
            (1 + i * 5, 6 + i * 5)
        };
        for j in (start..end).chain(std::iter::once(26 + i)) {
            out[j] = blend(open[j], fist[j], v);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::{angle, valid, Bone};
    #[test]
    fn continuous() {
        let a = [Bone {
            pos: [0., 0., 0., 1.],
            q: [1., 0., 0., 0.],
        }; 31];
        let mut b = a;
        b.fill(Bone {
            pos: [0.1, 0., 0., 1.],
            q: [0.70710677, 0., 0., 0.70710677],
        });
        let mut last = -1.;
        for n in 0..=100 {
            let mut h = a;
            let t = value(n as f32 / 100., 1., false);
            pose(&mut h, &a, &b, [None, Some(t), Some(t), None, None]);
            assert!(valid(&h));
            let v = angle(a[8], h[8]);
            assert!(v > last && v - last < 1.2);
            last = v;
            assert_eq!(h[13], h[8]);
            assert_eq!(h[3], a[3]);
            assert_eq!(h[18], a[18]);
            assert_eq!(h[1], a[1]);
            if n == 50 {
                assert!((v - 45.).abs() < 0.01)
            }
        }
        assert_eq!(value(1., 0., true), 0.6);
        assert_eq!(value(1., 1., true), 1.);
    }
}
