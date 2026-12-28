use core::{cmp, mem, ops::Range};

use crate::{
    geometry,
    identify::match_capstones::CapStoneGroup,
    prepare::PreparedImage,
    prepare::{AreaFiller, ColoredRegion, ImageBuffer, PixelColor, Row},
    version_db::VERSION_DATA_BASE,
    BitGrid, CapStone, Point,
};

/// Location of a skewed square in an image
///
/// A skewed square formed by 3 [CapStones](struct.CapStone.html) and possibly
/// an alignment pattern located in the 4th corner. This can be converted into a
/// normal [Grid](trait.Grid.html) that can be decoded.
#[derive(Debug, Clone)]
pub struct SkewedGridLocation {
    pub grid_size: usize,
    pub c: geometry::Perspective,
}

impl SkewedGridLocation {
    /// Create a SkewedGridLocation from corners
    ///
    /// Given 3 corners of a grid, this tries to match the expected features of
    /// a QR code such that the SkewedGridLocation maps onto those features.
    ///
    /// For all grids this includes searching for timing patterns between
    /// capstones to determine the grid size.
    ///
    /// For bigger grids this includes searching for an alignment pattern in the
    /// 4 corner.
    ///
    /// If no sufficient match could be produces, return `None` instead.
    ///
    /// If `claim` is not set, this only tests if there is a grid: The location is a
    /// first estimate, and the alignment pattern can still be used by other groups.
    pub fn from_group<S>(
        img: &mut PreparedImage<S>,
        mut group: CapStoneGroup,
        claim: bool,
    ) -> Option<Self>
    where
        S: ImageBuffer,
    {
        // Setting up the capstones takes about as long as looking at 128 pixels
        const WORK_PER_GROUP: u64 = 128;

        if img.is_exhausted() {
            return None;
        }
        img.add_work(WORK_PER_GROUP);

        /* Construct the hypotenuse line from A to C. B should be to
         * the left of this line.
         */
        let h0 = group.0.center;
        let mut hd = Point {
            x: group.2.center.x - group.0.center.x,
            y: group.2.center.y - group.0.center.y,
        };

        /* Make sure A-B-C is clockwise */
        if (group.1.center.x - h0.x) * -hd.y + (group.1.center.y - h0.y) * hd.x > 0 {
            mem::swap(&mut group.0, &mut group.2);
            hd.x = -hd.x;
            hd.y = -hd.y
        }

        /* Rotate each capstone so that corner 0 is top-left with respect
         * to the grid.
         */
        rotate_capstone(&mut group.0, &h0, &hd)?;
        rotate_capstone(&mut group.1, &h0, &hd)?;
        rotate_capstone(&mut group.2, &h0, &hd)?;

        /* Check the timing pattern. This doesn't require a perspective
         * transform.
         */
        let grid_size = measure_timing_pattern(img, &group)?;

        /* Make an estimate based for the alignment pattern based on extending
         * lines from capstones A and C.
         */

        let mut align = geometry::line_intersect(
            &group.0.corners[0],
            &group.0.corners[1],
            &group.2.corners[0],
            &group.2.corners[3],
        )?;

        /* On V2+ grids, we should use the alignment pattern. */
        if grid_size > 21 {
            /* Try to find the actual location of the alignment pattern. */
            align = find_alignment_pattern(img, align, &group.0, &group.2)?;
            let score = -hd.y * align.x + hd.x * align.y;
            let finder = LeftMostFinder {
                line_p: hd,
                best: align,
                score,
            };
            let pos = (align.x as usize, align.y as usize);
            let color = img.get_pixel_at(pos.0, pos.1);
            let found = img.repaint_and_apply(pos, PixelColor::Alignment, finder);
            align = found.best;
            if !claim {
                let _ = img.repaint_and_apply(pos, color, |_| ());
            }
        }

        if version_from_grid_size(grid_size) >= VERSION_DATA_BASE.len() {
            return None;
        }

        let c = setup_perspective(&group, align, grid_size)?;
        let mut location = SkewedGridLocation { grid_size, c };
        // A grid without image points for its corners is dropped later, when no other group
        // can use its capstones any more. Reject it here instead.
        location.bounds()?;

        if claim {
            // This looks at around 7000 points per row of the grid. Count less than that,
            // so there is enough for a page of the smallest possible QR codes.
            img.add_work(3_000 * grid_size as u64);
            let c = jiggle_perspective(img, location.c.clone(), grid_size);
            let fitted = SkewedGridLocation { grid_size, c };
            if fitted.bounds().is_some() {
                location = fitted;
            }
        }

        Some(location)
    }

    /// Convert into a grid referencing the underlying image as source
    pub fn into_grid_image<'a, S>(self, img: &'a PreparedImage<S>) -> RefGridImage<'a, S> {
        RefGridImage { grid: self, img }
    }

    /// Image points of the corners of the grid, one module outside the symbol.
    ///
    /// The points are listed in the order of [`Grid::bounds`](crate::Grid::bounds). Returns
    /// `None` if the perspective has no image point for one of them.
    pub(crate) fn bounds(&self) -> Option<[Point; 4]> {
        let far = self.grid_size as f64 + 1.0;
        Some([
            self.c.map(0.0, 0.0)?,
            self.c.map(far, 0.0)?,
            self.c.map(far, far)?,
            self.c.map(0.0, far)?,
        ])
    }
}

/// Get the version for a given grid size.
///
/// The returned version can be used to fetch the VersionInfo for the given grid
/// size.
fn version_from_grid_size(grid_size: usize) -> usize {
    (grid_size - 17) / 4
}

/// A Grid that references a bigger image
///
/// Given a grid location and an image, implement the [Grid
/// trait](trait.Grid.html) so that it may be decoded by
/// [decode](fn.decode.html)
pub struct RefGridImage<'a, S> {
    grid: SkewedGridLocation,
    img: &'a PreparedImage<S>,
}

impl<S> BitGrid for RefGridImage<'_, S>
where
    S: ImageBuffer,
{
    fn size(&self) -> usize {
        self.grid.grid_size
    }

    fn bit(&self, y: usize, x: usize) -> bool {
        match self.grid.c.map(x as f64 + 0.5, y as f64 + 0.5) {
            Some(p) => PixelColor::White != self.img.get_pixel_at_point(p),
            // The module has no image point, so there is nothing dark to read.
            None => false,
        }
    }
}

fn setup_perspective(
    caps: &CapStoneGroup,
    align: Point,
    grid_size: usize,
) -> Option<geometry::Perspective> {
    let initial = geometry::Perspective::create(
        &[
            caps.1.corners[0],
            caps.2.corners[0],
            align,
            caps.0.corners[0],
        ],
        (grid_size - 7) as f64,
        (grid_size - 7) as f64,
    )?;

    Some(initial.translate(half_pixel_outwards(&caps.1)))
}

/// Offset from the centre of the pixel at corner 0 to the outer edge of that pixel.
fn half_pixel_outwards(cap: &CapStone) -> (f64, f64) {
    let dx = f64::from(cap.corners[0].x - cap.center.x);
    let dy = f64::from(cap.corners[0].y - cap.center.y);
    let longest = dx.abs().max(dy.abs()).max(1.0);
    (0.5 * dx / longest, 0.5 * dy / longest)
}

fn rotate_capstone(cap: &mut CapStone, h0: &Point, hd: &Point) -> Option<()> {
    let (best_idx, _) = cap
        .corners
        .iter()
        .enumerate()
        .min_by_key(|(_, a)| (a.x - h0.x) * (-hd.y) + (a.y - h0.y) * hd.x)
        .expect("corners cannot be empty");

    /* Rotate the capstone. Perspective::create only checks the triangle of
     * the last three corners, so corners that repeat a point or lie on a
     * line can pass before the rotation and fail after it.
     */
    cap.corners.rotate_left(best_idx);
    cap.c = geometry::Perspective::create(&cap.corners, 7.0, 7.0)?;
    Some(())
}

//* Try the measure the timing pattern for a given QR code. This does
// * not require the global perspective to have been set up, but it
// * does require that the capstone corners have been set to their
// * canonical rotation.
// *
// * For each capstone, we find a point in the middle of the ring band
// * which is nearest the centre of the code. Using these points, we do
// * a horizontal and a vertical timing scan.
// */
fn measure_timing_pattern<S>(img: &mut PreparedImage<S>, caps: &CapStoneGroup) -> Option<usize>
where
    S: ImageBuffer,
{
    const US: [f64; 3] = [6.5f64, 6.5f64, 0.5f64];
    const VS: [f64; 3] = [0.5f64, 6.5f64, 6.5f64];
    let tpet0 = caps.0.c.map(US[0], VS[0])?;
    let tpet1 = caps.1.c.map(US[1], VS[1])?;
    let tpet2 = caps.2.c.map(US[2], VS[2])?;

    let hscan = timing_scan(img, &tpet1, &tpet2)?;
    let vscan = timing_scan(img, &tpet1, &tpet0)?;

    let scan = cmp::max(hscan, vscan);

    /* Neither scan crossed a single edge, so there is no timing pattern */
    if scan == 0 {
        return None;
    }

    /* Choose the nearest allowable grid size */
    let size = scan + 13;
    let ver = size.saturating_sub(15) / 4;
    Some(ver * 4 + 17)
}

fn timing_scan<S>(img: &mut PreparedImage<S>, p0: &Point, p1: &Point) -> Option<usize>
where
    S: ImageBuffer,
{
    // Many groups share one side, so this may already be known
    let ends = (p0.x, p0.y, p1.x, p1.y);
    if let Some(count) = img.timing_scans.get(&ends) {
        return Some(*count);
    }
    let length = cmp::max(p0.x.abs_diff(p1.x), p0.y.abs_diff(p1.y));
    img.add_work(length as u64);
    if img.is_exhausted() {
        return None;
    }

    let mut count = 0;
    let mut previous = None;
    for p in geometry::BresenhamScan::new(p0, p1) {
        // Black regions may be painted in different colors by now
        let pixel = PixelColor::White != img.get_pixel_at_point(p);
        if let Some(previous) = previous {
            if previous != pixel {
                count += 1;
            }
        }
        previous = Some(pixel);
    }
    img.timing_scans.insert(ends, count);

    Some(count)
}

fn find_alignment_pattern<S>(
    img: &mut PreparedImage<S>,
    align_seed: Point,
    c0: &CapStone,
    c2: &CapStone,
) -> Option<Point>
where
    S: ImageBuffer,
{
    /* Guess another two corners of the alignment pattern so that we
     * can estimate its size.
     */
    let (u, v) = c0.c.unmap(&align_seed);
    let a = c0.c.map(u, v + 1.0)?;
    let (u, v) = c2.c.unmap(&align_seed);
    let c = c2.c.map(u + 1.0, v)?;

    /* Near the vanishing line of a capstone, these corners can be far away
     * from the seed, so compute the area in i64.
     */
    let delta = |p: Point| {
        (
            i64::from(p.x) - i64::from(align_seed.x),
            i64::from(p.y) - i64::from(align_seed.y),
        )
    };
    let (ax, ay) = delta(a);
    let (cx, cy) = delta(c);
    let size_estimate = ax
        .saturating_mul(-cy)
        .saturating_add(ay.saturating_mul(cx))
        .unsigned_abs();

    /* No region is larger than the image. If even that is less than half the
     * estimate, the search below cannot succeed, so do not spiral over an
     * area larger than the image to find that out.
     */
    let image_area = (img.width() as u64).saturating_mul(img.height() as u64);
    if size_estimate / 2 > image_area {
        return None;
    }
    let size_estimate = usize::try_from(size_estimate).ok()?;

    /* Spiral outwards from the estimate point until we find something
     * roughly the right size. Don't look too far from the estimate
     * point.
     */
    let mut x = align_seed.x as i64;
    let mut y = align_seed.y as i64;
    let mut dir = 0;
    let mut step_size = 1;

    while step_size * step_size < size_estimate * 100 && !img.is_exhausted() {
        const DX_MAP: [i64; 4] = [1, 0, -1, 0];
        const DY_MAP: [i64; 4] = [0, -1, 0, 1];
        let (dx, dy) = (DX_MAP[dir], DY_MAP[dir]);
        let steps = step_size as i64;

        // There is nothing to find outside of the image, so skip these steps
        let in_x = steps_inside(x, dx, img.width());
        let in_y = steps_inside(y, dy, img.height());
        let first = cmp::max(in_x.start, in_y.start);
        let last = cmp::min(cmp::min(in_x.end, in_y.end), steps);
        img.add_work(1);
        for pass in first..last {
            let x = (x + pass * dx) as usize;
            let y = (y + pass * dy) as usize;
            img.add_work(1);

            // Alignment pattern should not be white
            if PixelColor::White != img.get_pixel_at(x, y) {
                let region = img.get_region((x, y));
                let count = match region {
                    ColoredRegion::Unclaimed { pixel_count, .. } => pixel_count,
                    // The search never gets past something that is already used
                    _ => return None,
                };

                // Matches expected size of alignment pattern
                if count >= size_estimate / 2 && count <= size_estimate * 2 {
                    return Some(Point {
                        x: x as i32,
                        y: y as i32,
                    });
                }
            }
        }

        x += steps * dx;
        y += steps * dy;

        // Cycle directions
        dir = (dir + 1) % 4;
        if dir & 1 == 0 {
            step_size += 1
        }
    }
    None
}

/// Return which steps of a walk along one axis are in `0..size`
///
/// The walk begins at `start` and moves by `delta`, either -1, 0 or 1, each step.
fn steps_inside(start: i64, delta: i64, size: usize) -> Range<i64> {
    let size = size as i64;
    match delta {
        1 => cmp::max(0, -start)..size - start,
        -1 => cmp::max(0, start - size + 1)..start + 1,
        _ if start >= 0 && start < size => 0..i64::MAX,
        _ => 0..0,
    }
}

struct LeftMostFinder {
    line_p: Point,
    best: Point,
    score: i32,
}

impl AreaFiller for LeftMostFinder {
    fn update(&mut self, row: Row) {
        let left_d = -self.line_p.y * (row.left as i32) + self.line_p.x * row.y as i32;
        let right_d = -self.line_p.y * (row.right as i32) + self.line_p.x * row.y as i32;

        if left_d < self.score {
            self.score = left_d;
            self.best.x = row.left as i32;
            self.best.y = row.y as i32;
        }

        if right_d < self.score {
            self.score = right_d;
            self.best.x = row.right as i32;
            self.best.y = row.y as i32;
        }
    }
}

fn jiggle_perspective<S>(
    img: &PreparedImage<S>,
    mut perspective: geometry::Perspective,
    grid_size: usize,
) -> geometry::Perspective
where
    S: ImageBuffer,
{
    let mut best = fitness_all(img, &perspective, grid_size);
    let mut adjustments: [f64; 8] = [
        perspective.0[0] * 0.02f64,
        perspective.0[1] * 0.02f64,
        perspective.0[2] * 0.02f64,
        perspective.0[3] * 0.02f64,
        perspective.0[4] * 0.02f64,
        perspective.0[5] * 0.02f64,
        perspective.0[6] * 0.02f64,
        perspective.0[7] * 0.02f64,
    ];

    for _pass in 0..5 {
        for i in 0..16 {
            let j = i >> 1;
            let old = perspective.0[j];
            let step = adjustments[j];

            let new = if i & 1 != 0 { old + step } else { old - step };

            perspective.0[j] = new;
            let test = fitness_all(img, &perspective, grid_size);
            if test > best {
                best = test
            } else {
                perspective.0[j] = old
            }
        }

        #[allow(clippy::needless_range_loop)]
        for i in 0..8 {
            adjustments[i] *= 0.5f64;
        }
    }
    perspective
}
/* Compute a fitness score for the currently configured perspective
 * transform, using the features we expect to find by scanning the
 * grid.
 */
fn fitness_all<S>(
    img: &PreparedImage<S>,
    perspective: &geometry::Perspective,
    grid_size: usize,
) -> i32
where
    S: ImageBuffer,
{
    let version = version_from_grid_size(grid_size);
    let info = &VERSION_DATA_BASE[version];
    let mut score = 0;

    /* Check the timing pattern */
    for i in 0..(grid_size as i32 - 14) {
        let expect = if 0 != i & 1 { 1 } else { -1 };
        score += fitness_cell(img, perspective, i + 7, 6) * expect;
        score += fitness_cell(img, perspective, 6, i + 7) * expect;
    }

    /* Check capstones */
    score += fitness_capstone(img, perspective, 0, 0);
    score += fitness_capstone(img, perspective, grid_size as i32 - 7, 0);
    score += fitness_capstone(img, perspective, 0, grid_size as i32 - 7);

    /* Check alignment patterns */
    let mut ap_count = 0;
    while ap_count < 7 && info.apat[ap_count] != 0 {
        ap_count += 1
    }
    for &apat in info.apat.iter().take(ap_count.saturating_sub(1)).skip(1) {
        score += fitness_apat(img, perspective, 6, apat as i32);
        score += fitness_apat(img, perspective, apat as i32, 6);
    }
    for i in 1..ap_count {
        for j in 1..ap_count {
            score += fitness_apat(img, perspective, info.apat[i] as i32, info.apat[j] as i32);
        }
    }
    score
}

fn fitness_apat<S>(
    img: &PreparedImage<S>,
    perspective: &geometry::Perspective,
    cx: i32,
    cy: i32,
) -> i32
where
    S: ImageBuffer,
{
    fitness_cell(img, perspective, cx, cy) - fitness_ring(img, perspective, cx, cy, 1)
        + fitness_ring(img, perspective, cx, cy, 2)
}

fn fitness_ring<S>(
    img: &PreparedImage<S>,
    perspective: &geometry::Perspective,
    cx: i32,
    cy: i32,
    radius: i32,
) -> i32
where
    S: ImageBuffer,
{
    let mut score = 0;
    for i in 0..(radius * 2) {
        score += fitness_cell(img, perspective, cx - radius + i, cy - radius);
        score += fitness_cell(img, perspective, cx - radius, cy + radius - i);
        score += fitness_cell(img, perspective, cx + radius, cy - radius + i);
        score += fitness_cell(img, perspective, cx + radius - i, cy + radius);
    }
    score
}

fn fitness_cell<S>(
    img: &PreparedImage<S>,
    perspective: &geometry::Perspective,
    x: i32,
    y: i32,
) -> i32
where
    S: ImageBuffer,
{
    const OFFSETS: [f64; 3] = [0.3f64, 0.5f64, 0.7f64];
    let mut score = 0;
    #[allow(clippy::needless_range_loop)]
    for v in 0..3 {
        for u in 0..3 {
            let p = match perspective.map(x as f64 + OFFSETS[u], y as f64 + OFFSETS[v]) {
                Some(p) => p,
                // No image point for this sample: score it like one outside the image.
                None => continue,
            };
            if !(p.y < 0 || p.y as usize >= img.height() || p.x < 0 || p.x as usize >= img.width())
            {
                if PixelColor::White != img.get_pixel_at_point(p) {
                    score += 1
                } else {
                    score -= 1
                }
            }
        }
    }
    score
}

fn fitness_capstone<S>(
    img: &PreparedImage<S>,
    perspective: &geometry::Perspective,
    x: i32,
    y: i32,
) -> i32
where
    S: ImageBuffer,
{
    fitness_cell(img, perspective, x + 3, y + 3) + fitness_ring(img, perspective, x + 3, y + 3, 1)
        - fitness_ring(img, perspective, x + 3, y + 3, 2)
        + fitness_ring(img, perspective, x + 3, y + 3, 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prepare::BasicImageBuffer;
    use alloc::{vec, vec::Vec};

    fn point(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    fn capstone(corners: [(i32, i32); 4], (x, y): (i32, i32)) -> CapStone {
        let corners = corners.map(|(x, y)| point(x, y));
        CapStone {
            corners,
            center: point(x, y),
            c: geometry::Perspective::create(&corners, 7.0, 7.0)
                .expect("test capstone corners are a valid quadrilateral"),
        }
    }

    fn blank_image(w: usize, h: usize, black: bool) -> PreparedImage<BasicImageBuffer> {
        PreparedImage::prepare_from_bitmap(w, h, |_, _| black)
    }

    /// The capstone group, after rotation, that the image of issue #54 produces in
    /// `detect_grids`, with its alignment estimate.
    ///
    /// The estimate (261, 250) lies almost on the line through corner 0 of capstones 0 and 1.
    /// The grid transform is fitted to the square from (0, 0) to (14, 14), and its denominator
    /// is zero on a line from (15.3, 0) through (19.3, 2.7): beyond that square, but inside
    /// the top-right capstone, which the fitness pass samples.
    fn degenerate_group() -> (CapStoneGroup, Point) {
        let group = CapStoneGroup(
            capstone([(252, 232), (263, 252), (209, 260), (208, 253)], (220, 253)),
            capstone([(241, 206), (258, 218), (246, 234), (230, 223)], (244, 221)),
            capstone([(275, 231), (292, 242), (281, 258), (264, 247)], (278, 245)),
        );
        (group, point(261, 250))
    }

    fn degenerate_grid_perspective() -> geometry::Perspective {
        let (group, align) = degenerate_group();
        geometry::Perspective::create(
            &[
                group.1.corners[0],
                group.2.corners[0],
                align,
                group.0.corners[0],
            ],
            14.0,
            14.0,
        )
        .expect("the quadrilateral itself is convex")
    }

    #[test]
    fn test_degenerate_grid_perspective_maps_corners_but_not_the_vanishing_line() {
        let perspective = degenerate_grid_perspective();

        assert_eq!(perspective.map(0.0, 0.0), Some(point(241, 206)));
        assert_eq!(perspective.map(14.0, 0.0), Some(point(275, 231)));
        assert_eq!(perspective.map(14.0, 14.0), Some(point(261, 250)));
        assert_eq!(perspective.map(0.0, 14.0), Some(point(252, 232)));
        // The sample of cell (19, 2) that the fitness pass reached.
        assert_eq!(perspective.map(19.0 + 0.3, 2.0 + 0.7), None);
    }

    #[test]
    fn test_fitness_cell_skips_sample_without_image_point() {
        // The sample at (19.3, 2.7) divides by 1.1e-16. Of the other eight samples of this
        // cell, only the one at (19.7, 2.3) lands in the image, at (113, 5), and reads white.
        let img = blank_image(500, 500, false);
        let perspective = degenerate_grid_perspective();

        assert_eq!(fitness_cell(&img, &perspective, 19, 2), -1);
    }

    #[test]
    fn test_setup_perspective_keeps_degenerate_group_for_later_checks() {
        let img = blank_image(500, 500, false);
        let (group, align) = degenerate_group();

        let perspective = setup_perspective(&group, align, 21).unwrap();
        let offset = half_pixel_outwards(&group.1);
        assert_eq!(perspective, degenerate_grid_perspective().translate(offset));
        let jiggled = jiggle_perspective(&img, perspective, 21);
        assert!(jiggled.0.iter().all(|c| c.is_finite()));
    }

    #[test]
    fn test_from_group_rejects_capstone_with_repeated_corner() {
        // The first capstone has two equal corners. Its own transform is valid, but the
        // rotation below starts it at corner 2, and the rotated corners give no transform.
        let group = CapStoneGroup(
            capstone([(20, 20), (20, 20), (27, 27), (20, 27)], (22, 24)),
            capstone([(49, 21), (56, 21), (56, 28), (49, 28)], (52, 24)),
            capstone([(19, 51), (26, 51), (26, 58), (19, 58)], (22, 54)),
        );
        let mut img = blank_image(64, 64, false);

        assert!(SkewedGridLocation::from_group(&mut img, group, true).is_none());
    }

    #[test]
    fn test_from_group_rejects_group_without_timing_transitions() {
        // One finder pattern, used for all three capstones of the group: both timing scans run
        // along its outer ring and see no transition.
        let mut img = PreparedImage::prepare_from_bitmap(40, 40, |x, y| {
            let (x, y) = (x as i32 - 10, y as i32 - 10);
            let ring = (0..7).contains(&x.max(y)) && x.min(y) >= 0 && (x % 6 == 0 || y % 6 == 0);
            let stone = (2..5).contains(&x) && (2..5).contains(&y);
            ring || stone
        });
        let stone = || capstone([(10, 10), (16, 10), (16, 16), (10, 16)], (13, 13));
        let group = CapStoneGroup(stone(), stone(), stone());

        assert!(SkewedGridLocation::from_group(&mut img, group, true).is_none());
    }

    #[test]
    fn test_from_group_rejects_grid_without_image_corners() {
        // The timing scans read 21 modules in this pattern, but the vanishing line of the
        // transform runs through a corner of the grid. The group is rejected in both modes, so
        // its capstones stay free for another group.
        let group = CapStoneGroup(
            capstone([(0, 63), (1, 9), (63, 0), (2, 63)], (2, 61)),
            capstone([(9, 2), (9, 63), (0, 20), (0, 5)], (2, 16)),
            capstone([(63, 1), (9, 63), (1, 20), (63, 0)], (62, 1)),
        );
        let mut img = PreparedImage::prepare_from_bitmap(64, 64, |x, y| (x + y) % 2 == 0);

        for claim in [false, true] {
            assert!(SkewedGridLocation::from_group(&mut img, group.clone(), claim).is_none());
        }
    }

    #[test]
    fn test_find_alignment_pattern_rejects_estimate_without_image_point() {
        // The estimate lies on the vanishing line of the capstone transform, so unmapping it
        // gives NaN and an infinite coordinate.
        let vanishing = CapStone {
            corners: [Point::default(); 4],
            center: Point::default(),
            c: geometry::Perspective([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -0.125]),
        };
        let mut img = blank_image(64, 64, true);

        assert_eq!(
            find_alignment_pattern(&mut img, point(0, -8), &vanishing, &vanishing),
            None
        );
    }

    #[test]
    fn test_find_alignment_pattern_rejects_estimate_larger_than_image() {
        // A transform that scales one module to 10^9 pixels: the two estimated corners are
        // 10^9 pixels away from the seed, and their cross product does not fit in an i32.
        let huge = CapStone {
            corners: [Point::default(); 4],
            center: Point::default(),
            c: geometry::Perspective([1e9, 0.0, 0.0, 0.0, 1e9, 0.0, 0.0, 0.0]),
        };
        let mut img = blank_image(64, 64, true);

        assert_eq!(
            find_alignment_pattern(&mut img, point(10, 10), &huge, &huge),
            None
        );
    }

    #[test]
    fn test_rotate_capstone() {
        let h0 = point(22, 24);
        let hd = point(0, 30);
        let mut square = capstone([(49, 21), (56, 21), (56, 28), (49, 28)], (52, 24));
        let mut repeated = capstone([(20, 20), (20, 20), (27, 27), (20, 27)], (22, 24));

        assert_eq!(rotate_capstone(&mut square, &h0, &hd), Some(()));
        assert_eq!(
            square.corners,
            [point(56, 21), point(56, 28), point(49, 28), point(49, 21)]
        );
        assert_eq!(rotate_capstone(&mut repeated, &h0, &hd), None);
    }

    #[test]
    fn test_bounds() {
        let identity = SkewedGridLocation {
            grid_size: 21,
            c: geometry::Perspective([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]),
        };
        // The denominator is zero, or within rounding of zero, at u = 22.
        let vanishing = SkewedGridLocation {
            grid_size: 21,
            c: geometry::Perspective([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0 / 22.0, 0.0]),
        };

        assert_eq!(
            identity.bounds(),
            Some([point(0, 0), point(22, 0), point(22, 22), point(0, 22)])
        );
        assert_eq!(vanishing.bounds(), None);
    }

    #[test]
    fn test_grid_bit_without_image_point_reads_light() {
        // The denominator is zero at the centre of module (0, 0) and -2 at module (1, 1).
        let img = blank_image(8, 8, true);
        let location = SkewedGridLocation {
            grid_size: 21,
            c: geometry::Perspective([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, -1.0]),
        };
        let grid = location.into_grid_image(&img);

        assert!(!grid.bit(0, 0));
        assert!(grid.bit(1, 1));
    }

    /// Xorshift64, so that the loop below needs no dependency and sees the same input on every
    /// run.
    struct XorShift(u64);

    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            items[self.index(items.len())]
        }

        fn index(&mut self, len: usize) -> usize {
            (self.next() % len as u64) as usize
        }

        fn quad(&mut self, coords: &[i32]) -> [Point; 4] {
            [(); 4].map(|_| point(self.pick(coords), self.pick(coords)))
        }
    }

    /// Whether the corners never turn the wrong way. Repeated corners and corners on a line
    /// pass; this is what the corner finder of create_capstone can produce, as its corners are
    /// the extreme points of a region in four directions a quarter turn apart.
    fn never_turns_back(quad: &[Point; 4]) -> bool {
        (0..4).all(|i| {
            let (a, b, c) = (quad[i], quad[(i + 1) % 4], quad[(i + 2) % 4]);
            (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y) >= 0
        })
    }

    #[test]
    fn test_degenerate_quadrilaterals_do_not_panic() {
        // So few distinct coordinates make repeated and collinear corners common; the far ones
        // give huge coefficients and vanishing lines that cross the grid.
        const COORDS: [i32; 10] = [0, 1, 2, 3, 4, 8, 31, 63, -100_000, 2_000_000_000];
        // 8 is not a width the detector uses, but with it the coefficients of quadrilaterals
        // like the first two below are exact, and their denominator reaches exactly zero, with
        // a zero numerator: 0 / 0.
        const WIDTHS: [f64; 3] = [7.0, 8.0, 14.0];

        let mut rng = XorShift(0x9e37_79b9_7f4a_7c15);
        let mut quads = vec![
            [point(0, 0), point(0, 0), point(8, 8), point(0, 8)],
            [point(0, 0), point(4, 4), point(8, 8), point(0, 8)],
            [point(0, 0), point(8, 0), point(8, 8), point(8, 8)],
        ];
        for _ in 0..600 {
            quads.push(rng.quad(&COORDS));
        }

        // The transform alone, for any corners.
        let mut zero_denominators = 0;
        let mut unmappable = 0;
        for quad in &quads {
            for w in WIDTHS {
                let Some(perspective) = geometry::Perspective::create(quad, w, w) else {
                    continue;
                };
                assert_eq!(perspective.map(0.0, 0.0), Some(quad[0]), "{quad:?}");

                for i in -2..=2 * (w as i32 + 8) {
                    for j in -2..=2 * (w as i32 + 8) {
                        let (u, v) = (f64::from(i) / 2.0, f64::from(j) / 2.0);
                        let den = perspective.0[6] * u + perspective.0[7] * v + 1.0;
                        let mapped = perspective.map(u, v);
                        if den == 0.0 {
                            zero_denominators += 1;
                            assert_eq!(mapped, None, "{quad:?} at ({u}, {v})");
                        }
                        if mapped.is_none() {
                            unmappable += 1;
                        }
                    }
                }
            }
        }
        assert!(zero_denominators > 0);
        assert!(unmappable > 0);

        // The detector, with capstones built like create_capstone builds them, in a 64x64
        // image of noise.
        const IMAGE_COORDS: [i32; 8] = [0, 1, 2, 5, 9, 20, 40, 63];
        let mut pool = Vec::new();
        for _ in 0..3000 {
            let corners = rng.quad(&IMAGE_COORDS);
            if !never_turns_back(&corners) {
                continue;
            }
            if let Some(c) = geometry::Perspective::create(&corners, 7.0, 7.0) {
                if let Some(center) = c.map(3.5, 3.5) {
                    pool.push(CapStone { corners, center, c });
                }
            }
        }

        assert!(!pool.is_empty());
        let mut rejected_rotations = 0;
        for cap in &pool {
            let h0 = point(rng.pick(&IMAGE_COORDS), rng.pick(&IMAGE_COORDS));
            let hd = point(rng.pick(&IMAGE_COORDS), -rng.pick(&IMAGE_COORDS));
            if rotate_capstone(&mut cap.clone(), &h0, &hd).is_none() {
                rejected_rotations += 1;
            }
        }
        assert!(rejected_rotations > 0);

        let img = PreparedImage::prepare_from_bitmap(64, 64, |_, _| rng.next() % 3 == 0);
        let (mut located, mut rejected) = (0, 0);
        for _ in 0..150 {
            let group = CapStoneGroup(
                pool[rng.index(pool.len())].clone(),
                pool[rng.index(pool.len())].clone(),
                pool[rng.index(pool.len())].clone(),
            );
            let mut img = img.clone();
            let Some(location) = SkewedGridLocation::from_group(&mut img, group, true) else {
                rejected += 1;
                continue;
            };
            located += 1;
            let size = location.grid_size;
            assert_eq!((size - 17) % 4, 0);
            assert!(version_from_grid_size(size) < VERSION_DATA_BASE.len());

            assert!(location.bounds().is_some());
            let grid = location.into_grid_image(&img);
            for y in 0..size {
                for x in 0..size {
                    let _ = grid.bit(y, x);
                }
            }
        }
        assert!(located > 0, "{located} located, {rejected} rejected");
        assert!(rejected > 0, "{located} located, {rejected} rejected");
    }

    #[test]
    fn test_steps_inside() {
        assert_eq!(steps_inside(-3, 1, 10), 3..13);
        assert_eq!(steps_inside(4, 1, 10), 0..6);
        assert_eq!(steps_inside(12, -1, 10), 3..13);
        assert_eq!(steps_inside(4, -1, 10), 0..5);
        assert_eq!(steps_inside(9, 0, 10), 0..i64::MAX);
        assert_eq!(steps_inside(10, 0, 10), 0..0);
        assert_eq!(steps_inside(-1, 0, 10), 0..0);
    }
}
