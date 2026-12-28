use crate::identify::Point;

#[derive(Debug, PartialEq, Clone)]
pub struct Perspective(pub [f64; 8]);

impl Perspective {
    pub fn create(rect: &[Point; 4], w: f64, h: f64) -> Option<Self> {
        let mut c = [0.0; 8];
        let x0 = rect[0].x as f64;
        let y0 = rect[0].y as f64;
        let x1 = rect[1].x as f64;
        let y1 = rect[1].y as f64;
        let x2 = rect[2].x as f64;
        let y2 = rect[2].y as f64;
        let x3 = rect[3].x as f64;
        let y3 = rect[3].y as f64;
        let wden = w * (x2 * y3 - x3 * y2 + (x3 - x2) * y1 + x1 * (y2 - y3));
        let hden = h * (x2 * y3 + x1 * (y2 - y3) - x3 * y2 + (x3 - x2) * y1);

        if wden < f64::EPSILON || hden < f64::EPSILON {
            return None;
        }

        c[0] = (x1 * (x2 * y3 - x3 * y2)
            + x0 * (-x2 * y3 + x3 * y2 + (x2 - x3) * y1)
            + x1 * (x3 - x2) * y0)
            / wden;
        c[1] = -(x0 * (x2 * y3 + x1 * (y2 - y3) - x2 * y1) - x1 * x3 * y2
            + x2 * x3 * y1
            + (x1 * x3 - x2 * x3) * y0)
            / hden;
        c[2] = x0;
        c[3] = (y0 * (x1 * (y3 - y2) - x2 * y3 + x3 * y2)
            + y1 * (x2 * y3 - x3 * y2)
            + x0 * y1 * (y2 - y3))
            / wden;
        c[4] = (x0 * (y1 * y3 - y2 * y3) + x1 * y2 * y3 - x2 * y1 * y3
            + y0 * (x3 * y2 - x1 * y2 + (x2 - x3) * y1))
            / hden;
        c[5] = y0;
        c[6] = (x1 * (y3 - y2) + x0 * (y2 - y3) + (x2 - x3) * y1 + (x3 - x2) * y0) / wden;
        c[7] = (-x2 * y3 + x1 * y3 + x3 * y2 + x0 * (y1 - y2) - x3 * y1 + (x2 - x1) * y0) / hden;

        Some(Perspective(c))
    }

    /// Map the grid coordinates `(u, v)` to a point in the image.
    ///
    /// Integer image coordinates are pixel centres, while integer grid coordinates are module
    /// edges, so `(0.5, 0.5)` is the centre of the first module.
    ///
    /// Returns `None` if the result is not finite or does not fit in a `Point`. That happens on
    /// or next to the vanishing line of the transform, where the denominator is zero or close
    /// to it. A transform fitted to badly placed corners can have that line cross the grid.
    pub fn map(&self, u: f64, v: f64) -> Option<Point> {
        let den = self.0[6] * u + self.0[7] * v + 1.0f64;
        let x = (self.0[0] * u + self.0[1] * v + self.0[2]) / den;
        let y = (self.0[3] * u + self.0[4] * v + self.0[5]) / den;

        Some(Point {
            x: round_to_i32(x)?,
            y: round_to_i32(y)?,
        })
    }

    /// Move every mapped point by `(tx, ty)` in the image.
    pub fn translate(&self, (tx, ty): (f64, f64)) -> Self {
        let mut c = self.0;
        c[0] += tx * c[6];
        c[1] += tx * c[7];
        c[2] += tx;
        c[3] += ty * c[6];
        c[4] += ty * c[7];
        c[5] += ty;
        Perspective(c)
    }

    pub fn unmap(&self, p: &Point) -> (f64, f64) {
        let x = p.x as f64;
        let y = p.y as f64;
        let den = -self.0[0] * self.0[7] * y
            + self.0[1] * self.0[6] * y
            + (self.0[3] * self.0[7] - self.0[4] * self.0[6]) * x
            + self.0[0] * self.0[4]
            - self.0[1] * self.0[3];
        let u = -(self.0[1] * (y - self.0[5]) - self.0[2] * self.0[7] * y
            + (self.0[5] * self.0[7] - self.0[4]) * x
            + self.0[2] * self.0[4])
            / den;
        let v = (self.0[0] * (y - self.0[5]) - self.0[2] * self.0[6] * y
            + (self.0[5] * self.0[6] - self.0[3]) * x
            + self.0[2] * self.0[3])
            / den;

        (u, v)
    }
}

/// Round half away from zero, with the same result as `x.round() as i32`
///
/// `f64::round` is a library call on many targets, and `map` runs for every module of a
/// grid. A cast to an integer and back is a few instructions, and only needs `core`.
///
/// Returns `None` if the rounded value doesn't fit in an `i32`, or if `x` is NaN.
#[inline]
fn round_to_i32(x: f64) -> Option<i32> {
    if x > i32::MIN as f64 - 0.5 && x < i32::MAX as f64 + 0.5 {
        let t = x as i32;
        let frac = x - t as f64;
        Some(t + (frac >= 0.5) as i32 - (frac <= -0.5) as i32)
    } else {
        None
    }
}

pub fn line_intersect(p0: &Point, p1: &Point, q0: &Point, q1: &Point) -> Option<Point> {
    /* (a, b) is perpendicular to line p */
    let a = -(p1.y - p0.y);
    let b = p1.x - p0.x;
    /* (c, d) is perpendicular to line q */
    let c = -(q1.y - q0.y);
    let d = q1.x - q0.x;
    /* e and f are dot products of the respective vectors with p and q */
    let e = a * p1.x + b * p1.y;
    let f = c * q1.x + d * q1.y;
    /* Now we need to solve:
     *     [a b] [rx]   [e]
     *     [c d] [ry] = [f]
     *
     * We do this by inverting the matrix and applying it to (e, f):
     *       [ d -b] [e]   [rx]
     * 1/det [-c  a] [f] = [ry]
     */
    let det = a * d - b * c;
    if det == 0 {
        None
    } else {
        Some(Point {
            x: (d * e - b * f) / det,
            y: (-c * e + a * f) / det,
        })
    }
}

#[derive(Debug, Clone)]
pub struct BresenhamScan {
    x: i32,
    y: i32,
    dom_step: i32,
    non_step: i32,
    i: i32,
    d: i32,
    n: i32,
    a: i32,
    x_dom: bool,
}

impl BresenhamScan {
    pub fn new(from: &Point, to: &Point) -> Self {
        let n = to.x - from.x;
        let d = to.y - from.y;
        let x = from.x;
        let y = from.y;

        let (x_dom, n, d) = if n.abs() > d.abs() {
            (true, d, n)
        } else {
            (false, n, d)
        };

        let (n, non_step) = if n < 0 { (-n, -1) } else { (n, 1) };

        let (d, dom_step) = if d < 0 { (-d, -1) } else { (d, 1) };

        BresenhamScan {
            x,
            y,
            dom_step,
            non_step,
            i: 0,
            d,
            n,
            a: n,
            x_dom,
        }
    }
}

impl Iterator for BresenhamScan {
    type Item = Point;

    fn next(&mut self) -> Option<<Self as Iterator>::Item> {
        if self.i > self.d {
            return None;
        }

        let ret = Point {
            x: self.x,
            y: self.y,
        };

        self.a += self.n;
        let (dom, non) = match (self.x_dom, &mut self.x, &mut self.y) {
            (true, x, y) => (x, y),
            (false, x, y) => (y, x),
        };

        *dom += self.dom_step;
        if self.a >= self.d {
            *non += self.non_step;
            self.a -= self.d;
        }
        self.i += 1;
        Some(ret)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    fn assert_same_as_round(x: f64) {
        assert_eq!(
            round_to_i32(x),
            Some(x.round() as i32),
            "{x:e} ({:#x})",
            x.to_bits()
        );
    }

    /// The closest values below and above a value other than 0
    fn neighbors(x: f64) -> [f64; 2] {
        [x.to_bits() - 1, x.to_bits() + 1].map(f64::from_bits)
    }

    #[test]
    fn test_round_to_i32_edge_values() {
        for x in [0.0, 0.3, 0.5, 0.7, 1.0, 1.5, 2.5, 1e-300, f64::MIN_POSITIVE] {
            assert_same_as_round(x);
            assert_same_as_round(-x);
        }
        for x in [0.5, 1.5, 2.5, i32::MAX as f64 - 0.5, i32::MAX as f64] {
            for x in neighbors(x) {
                assert_same_as_round(x);
                assert_same_as_round(-x);
            }
        }
        // The last values that still round to the largest and smallest integer
        let [last, _] = neighbors(i32::MAX as f64 + 0.5);
        assert_eq!(round_to_i32(last), Some(i32::MAX));
        let [last, _] = neighbors(i32::MIN as f64 - 0.5);
        assert_eq!(round_to_i32(last), Some(i32::MIN));
    }

    #[test]
    fn test_round_to_i32_random_values() {
        // splitmix64 with a fixed seed, so a failure reproduces
        let mut state: u64 = 0x5eed_2026_1205_0001;
        let mut next = move || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        for _ in 0..200_000 {
            let bits = next();
            // Halves and their neighbors, over the whole range
            let half = (bits >> 33) as f64 + 0.5;
            let [below, above] = neighbors(half);
            for x in [half, below, above] {
                if x < i32::MAX as f64 + 0.5 {
                    assert_same_as_round(x);
                    assert_same_as_round(-x);
                }
            }
            // Values in the range of image coordinates
            assert_same_as_round(((bits >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 20_000.0);
        }
    }

    #[test]
    fn test_round_to_i32_out_of_range() {
        let values = [
            i32::MAX as f64 + 0.5,
            i32::MIN as f64 - 0.5,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        for x in values {
            assert_eq!(round_to_i32(x), None, "{x}");
        }
    }

    #[test]
    fn test_bresenham_straight() {
        let middle = Point { x: 100, y: 100 };

        let up = Point { x: 100, y: 200 };

        let right = Point { x: 300, y: 100 };

        let scan_up = BresenhamScan::new(&middle, &up);
        for (i, p) in scan_up.enumerate() {
            assert_eq!(100 + i as i32, p.y);
            assert_eq!(100, p.x);
        }

        let scan_down = BresenhamScan::new(&up, &middle);
        for (i, p) in scan_down.enumerate() {
            assert_eq!(200 - i as i32, p.y);
            assert_eq!(100, p.x);
        }

        let scan_right = BresenhamScan::new(&middle, &right);
        for (i, p) in scan_right.enumerate() {
            assert_eq!(100, p.y);
            assert_eq!(100 + i as i32, p.x);
        }

        let scan_right = BresenhamScan::new(&right, &middle);
        for (i, p) in scan_right.enumerate() {
            assert_eq!(100, p.y);
            assert_eq!(300 - i as i32, p.x);
        }
    }

    #[test]
    fn test_bresenham_zero() {
        let start = Point { x: 37, y: 45 };

        let mut scan = BresenhamScan::new(&start, &start);
        assert_eq!(scan.next(), Some(Point { x: 37, y: 45 }));
        assert_eq!(scan.next(), None)
    }

    #[test]
    fn test_bresenham_major_x() {
        // Taken from https://en.wikipedia.org/wiki/Bresenham%27s_line_algorithm

        let start = Point { x: 1, y: 1 };
        let end = Point { x: 11, y: 5 };

        let mut scan = BresenhamScan::new(&start, &end);

        assert_eq!(scan.next(), Some(Point { x: 1, y: 1 }));
        assert_eq!(scan.next(), Some(Point { x: 2, y: 1 }));
        assert_eq!(scan.next(), Some(Point { x: 3, y: 2 }));
        assert_eq!(scan.next(), Some(Point { x: 4, y: 2 }));
        assert_eq!(scan.next(), Some(Point { x: 5, y: 3 }));
        assert_eq!(scan.next(), Some(Point { x: 6, y: 3 }));
        assert_eq!(scan.next(), Some(Point { x: 7, y: 3 }));
        assert_eq!(scan.next(), Some(Point { x: 8, y: 4 }));
        assert_eq!(scan.next(), Some(Point { x: 9, y: 4 }));
        assert_eq!(scan.next(), Some(Point { x: 10, y: 5 }));
        assert_eq!(scan.next(), Some(Point { x: 11, y: 5 }));
        assert_eq!(scan.next(), None);
    }

    #[test]
    fn test_bresenham_major_y() {
        // Taken from https://en.wikipedia.org/wiki/Bresenham%27s_line_algorithm

        let start = Point { x: 5, y: 11 };
        let end = Point { x: 1, y: 1 };

        let mut scan = BresenhamScan::new(&start, &end);

        assert_eq!(scan.next(), Some(Point { x: 5, y: 11 }));
        assert_eq!(scan.next(), Some(Point { x: 5, y: 10 }));
        assert_eq!(scan.next(), Some(Point { x: 4, y: 9 }));
        assert_eq!(scan.next(), Some(Point { x: 4, y: 8 }));
        assert_eq!(scan.next(), Some(Point { x: 3, y: 7 }));
        assert_eq!(scan.next(), Some(Point { x: 3, y: 6 }));
        assert_eq!(scan.next(), Some(Point { x: 3, y: 5 }));
        assert_eq!(scan.next(), Some(Point { x: 2, y: 4 }));
        assert_eq!(scan.next(), Some(Point { x: 2, y: 3 }));
        assert_eq!(scan.next(), Some(Point { x: 1, y: 2 }));
        assert_eq!(scan.next(), Some(Point { x: 1, y: 1 }));
        assert_eq!(scan.next(), None);
    }

    #[test]
    fn test_line_intersect_parallel() {
        let p0 = Point { x: 0, y: 0 };

        let p1 = Point { x: 0, y: 10 };

        let q0 = Point { x: 1, y: 1 };

        let q1 = Point { x: 1, y: -9 };

        assert_eq!(line_intersect(&p0, &p1, &q0, &q1), None)
    }

    #[test]
    fn test_line_intersect_values() {
        let p0 = Point { x: 0, y: 0 };

        let p1 = Point { x: 0, y: 10 };

        let q0 = Point { x: 1, y: 1 };

        let q1 = Point { x: 10, y: -9 };

        // Check that all permutations produce same result
        assert_eq!(
            line_intersect(&p0, &p1, &q0, &q1),
            Some(Point { x: 0, y: 2 })
        );
        assert_eq!(
            line_intersect(&p0, &p1, &q1, &q0),
            Some(Point { x: 0, y: 2 })
        );
        assert_eq!(
            line_intersect(&p1, &p0, &q0, &q1),
            Some(Point { x: 0, y: 2 })
        );
        assert_eq!(
            line_intersect(&p1, &p0, &q1, &q0),
            Some(Point { x: 0, y: 2 })
        );
    }

    #[test]
    fn test_map_rejects_coordinates_outside_i32() {
        let identity = Perspective([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        let max = i32::MAX as f64;
        let min = i32::MIN as f64;
        let extremes = Some(Point {
            x: i32::MAX,
            y: i32::MIN,
        });

        assert_eq!(identity.map(max, min), extremes);
        assert_eq!(identity.map(max + 0.4, min - 0.4), extremes);
        assert_eq!(identity.map(max + 0.5, 0.0), None);
        assert_eq!(identity.map(0.0, min - 0.5), None);
        assert_eq!(identity.map(f64::INFINITY, 0.0), None);
        assert_eq!(identity.map(0.0, f64::NEG_INFINITY), None);
        assert_eq!(identity.map(f64::NAN, 0.0), None);
    }

    #[test]
    fn test_map_on_vanishing_line() {
        // The denominator is 1 - u / 8: one half at u = 4, zero at u = 8.
        let perspective = Perspective([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -0.125, 0.0]);
        let zero_numerator = Perspective([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -0.125, 0.0]);

        assert_eq!(perspective.map(4.0, 1.0), Some(Point { x: 8, y: 2 }));
        assert_eq!(perspective.map(8.0, 1.0), None);
        assert_eq!(zero_numerator.map(8.0, 0.0), None);
    }
}
