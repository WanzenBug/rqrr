use std::{sync::mpsc, thread, time::Duration};

use rqrr::PreparedImage;

/// Count the grids in a square image, but don't wait forever if the search does
/// not end
fn count_grids<F>(size: usize, fill: F) -> usize
where
    F: Fn(usize, usize) -> bool + Send + 'static,
{
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut img = PreparedImage::prepare_from_bitmap(size, size, fill);
        sender.send(img.detect_grids().len())
    });
    receiver
        .recv_timeout(Duration::from_secs(60))
        .expect("the search should end")
}

/// The pattern of a capstone, for positions in 0..9 with a white border
fn is_capstone(x: usize, y: usize) -> bool {
    let ring = usize::max(x.abs_diff(4), y.abs_diff(4));
    ring < 2 || ring == 3
}

#[test]
fn test_alignment_outside_of_image() {
    const SIZE: usize = 200;
    const SQUARE: [(usize, usize); 4] = [(20, 20), (74, 20), (74, 74), (20, 74)];
    // Skewed such that one step along the grid at the 4th corner is a huge distance
    const SKEWED: [(usize, usize); 4] = [(103, 31), (176, 19), (181, 82), (137, 69)];

    let mut img = vec![false; SIZE * SIZE];
    for (i, pixel) in img.iter_mut().enumerate() {
        *pixel = (i % SIZE / 6 + i / SIZE / 6) % 2 == 1;
    }
    for [a, b, c, d] in [SQUARE, SKEWED] {
        for i in 0..400 * 400 {
            let (u, v) = (i % 400, i / 400);
            let interpolate = |a, b, c, d| {
                let top = a * (400 - u) + b * u;
                let bottom = d * (400 - u) + c * u;
                (top * (400 - v) + bottom * v) / (400 * 400)
            };
            let x = interpolate(a.0, b.0, c.0, d.0);
            let y = interpolate(a.1, b.1, c.1, d.1);
            // The third capstone is the mirror image of the second
            img[y * SIZE + x] = is_capstone(u * 9 / 400, v * 9 / 400);
            img[x * SIZE + y] = is_capstone(u * 9 / 400, v * 9 / 400);
        }
    }

    assert_eq!(count_grids(SIZE, move |x, y| img[y * SIZE + x]), 0);
}

#[test]
fn test_page_of_capstones() {
    // 60 x 60 capstones, almost any 3 of them could be part of a QR code. There is no
    // time to try them all, but what was found up to that point is returned.
    let grids = count_grids(540, |x, y| is_capstone(x % 9, y % 9));
    assert!(grids > 0);
}

#[test]
fn test_no_timing_pattern() {
    // Three capstones, turned by 45 degrees, on a checkerboard. The scans between them
    // move diagonally, so they only see black pixels.
    const CENTERS: [(usize, usize); 3] = [(96, 36), (36, 96), (156, 96)];
    let grids = count_grids(192, |x, y| {
        let distances = CENTERS.map(|(cx, cy)| x.abs_diff(cx) + y.abs_diff(cy));
        match distances.into_iter().min() {
            Some(0..=12 | 21..=28) => true,
            Some(13..=20) => false,
            _ => (x + y) % 2 == 0,
        }
    });
    assert_eq!(grids, 0);
}
