use crate::{
    prepare::{ImageBuffer, PreparedImage},
    CapStone,
};
use alloc::vec::Vec;

/// The number of pairs returned for a single capstone
///
/// On a page with hundreds of QR codes there are around 10000 pairs for each
/// capstone.
const MAX_PAIRS: usize = 65_536;

#[derive(Debug, Clone)]
pub struct CapStoneGroup(pub CapStone, pub CapStone, pub CapStone);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Neighbor {
    index: usize,
    distance: f64,
}

/// Symmetry score below which a neighbor pair is tried on the first pass.
pub const VIABILITY_THRESHOLD: f64 = 0.25;

/// Symmetry score below which a neighbor pair is tried on the second pass.
///
/// Scores are normalized to `[0, 1)`, so this admits every pair whose two
/// neighbor distances are within a factor of four of each other.
pub const RELAXED_VIABILITY_THRESHOLD: f64 = 0.75;

/// Return each pair Capstone indexes that are likely to be from a QR code
/// whose symmetry score is under `max_score`, ordered from most symmetric to
/// least symmetric.
///
/// Only the `MAX_PAIRS` most symmetric pairs are returned. If testing all pairs is
/// more work than allowed for the image, no pair is returned.
pub fn find_and_rank_possible_neighbors<S>(
    img: &mut PreparedImage<S>,
    capstones: &[CapStone],
    idx: usize,
    max_score: f64,
) -> Vec<(usize, usize)>
where
    S: ImageBuffer,
{
    // Testing and sorting a pair takes about as long as looking at 16 pixels
    const WORK_PER_PAIR: u64 = 16;

    let (hlist, vlist) = find_possible_neighbors(capstones, idx);
    img.add_work(capstones.len() as u64);
    img.add_work((hlist.len() as u64 * vlist.len() as u64).saturating_mul(WORK_PER_PAIR));
    if img.is_exhausted() {
        return Vec::new();
    }

    struct NeighborSet {
        score: f64,
        h_index: usize,
        v_index: usize,
    }
    let by_score = |a: &NeighborSet, b: &NeighborSet| {
        (a.score)
            .partial_cmp(&(b.score))
            .expect("Neighbor distance should never cause a div by 0")
    };
    let mut res = Vec::new();
    /* Test each possible grouping */
    for hn in hlist {
        for vn in vlist.iter() {
            let score = {
                if hn.distance < vn.distance {
                    (1.0f64 - hn.distance / vn.distance).abs()
                } else {
                    (1.0f64 - vn.distance / hn.distance).abs()
                }
            };
            if score < max_score {
                /* Drop the worse half before the list grows any further */
                if res.len() == 2 * MAX_PAIRS {
                    res.select_nth_unstable_by(MAX_PAIRS, by_score);
                    res.truncate(MAX_PAIRS);
                }
                res.push(NeighborSet {
                    score,
                    h_index: hn.index,
                    v_index: vn.index,
                });
            }
        }
    }

    res.sort_unstable_by(by_score);
    res.truncate(MAX_PAIRS);
    res.iter().map(|n| (n.h_index, n.v_index)).collect()
}

fn find_possible_neighbors(capstones: &[CapStone], idx: usize) -> (Vec<Neighbor>, Vec<Neighbor>) {
    let cap = &capstones[idx];
    let mut hlist = Vec::new();
    let mut vlist = Vec::new();

    /* Look for potential neighbours by examining the relative gradients
     * from this capstone to others.
     */
    #[allow(clippy::needless_range_loop)]
    for others_idx in 0..capstones.len() {
        if others_idx == idx {
            continue;
        }

        let cmp_cap = &capstones[others_idx];

        let (mut u, mut v) = cap.c.unmap(&cmp_cap.center);
        u = (u - 3.5f64).abs();
        v = (v - 3.5f64).abs();

        if u < 0.2f64 * v {
            hlist.push(Neighbor {
                index: others_idx,
                distance: v,
            });
        }

        if v < 0.2f64 * u {
            vlist.push(Neighbor {
                index: others_idx,
                distance: u,
            });
        }
    }

    (hlist, vlist)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::Perspective, Point};
    use alloc::vec;

    fn capstone_at(x: i32, y: i32) -> CapStone {
        let corners = [(0, 0), (7, 0), (7, 7), (0, 7)].map(|(dx, dy)| Point {
            x: x + dx,
            y: y + dy,
        });
        let c = Perspective::create(&corners, 7.0, 7.0).unwrap();
        let center = c.map(3.5, 3.5).unwrap();
        CapStone { corners, center, c }
    }

    #[test]
    fn test_keep_most_symmetric_pairs() {
        // Every pair of these is viable for the capstone at the origin
        const PER_SIDE: usize = 400;
        let mut capstones = vec![capstone_at(0, 0)];
        capstones.extend((0..PER_SIDE).map(|i| capstone_at(0, 9_000 + i as i32)));
        capstones.extend((0..PER_SIDE).map(|i| capstone_at(9_000 + i as i32, 0)));

        let score = |h: usize, v: usize| {
            let h = capstones[h].center.y as f64 - 3.5;
            let v = capstones[v].center.x as f64 - 3.5;
            1.0 - h.min(v) / h.max(v)
        };
        let mut expected: Vec<_> = (1..=PER_SIDE)
            .flat_map(|h| (1..=PER_SIDE).map(move |v| (h, v + PER_SIDE)))
            .map(|(h, v)| score(h, v))
            .collect();
        expected.sort_unstable_by(f64::total_cmp);
        assert!(expected.len() > 2 * MAX_PAIRS);

        let mut img = PreparedImage::prepare_from_bitmap(200, 200, |_, _| false);
        let pairs = find_and_rank_possible_neighbors(&mut img, &capstones, 0, VIABILITY_THRESHOLD);
        assert_eq!(pairs.len(), MAX_PAIRS);
        for ((h, v), expected) in pairs.into_iter().zip(expected) {
            assert!((score(h, v) - expected).abs() < 1e-9);
        }
    }
}
