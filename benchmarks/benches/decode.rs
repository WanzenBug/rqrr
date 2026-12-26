//! Instruction-count benchmarks, run under Valgrind with gungraun.
//!
//! Each stage of the pipeline is measured on its own: the setup functions run
//! the earlier stages, and gungraun leaves setup out of the counts.

use std::hint::black_box;

use gungraun::prelude::*;
use image::GrayImage;
use rqrr::{BitGrid, Grid, PreparedImage, SimpleGrid};

/// Open an image by its path from the repository root.
fn load(path: &str) -> GrayImage {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    image::open(format!("{root}/{path}")).unwrap().to_luma8()
}

fn prepared(path: &str) -> PreparedImage<GrayImage> {
    PreparedImage::prepare(load(path))
}

/// Copy the detected grids out of the image, so decoding can be measured alone.
fn owned_grids(path: &str) -> Vec<Grid<SimpleGrid>> {
    let mut img = prepared(path);
    let grids = img.detect_grids();
    assert!(!grids.is_empty(), "no grid found in {path}");
    grids
        .iter()
        .map(|g| {
            let size = g.grid.size();
            Grid::new(SimpleGrid::from_func(size, |x, y| g.grid.bit(x, y)))
        })
        .collect()
}

#[library_benchmark]
#[bench::gogh(args = ("tests/data/full/gogh.jpg"), setup = load)]
#[bench::multiple(args = ("tests/data/full/multiple.png"), setup = load)]
#[bench::superlong(args = ("tests/data/full/superlong.gif"), setup = load)]
#[bench::asymmetric(args = ("tests/data/full/asymmetric_capstones.png"), setup = load)]
#[bench::gs1(args = ("tests/data/gs1.png"), setup = load)]
#[bench::art(args = ("benchmarks/data/art_small.png"), setup = load)]
fn prepare(img: GrayImage) -> PreparedImage<GrayImage> {
    black_box(PreparedImage::prepare(black_box(img)))
}

#[library_benchmark]
#[bench::gogh(args = ("tests/data/full/gogh.jpg"), setup = prepared)]
#[bench::multiple(args = ("tests/data/full/multiple.png"), setup = prepared)]
#[bench::superlong(args = ("tests/data/full/superlong.gif"), setup = prepared)]
#[bench::asymmetric(args = ("tests/data/full/asymmetric_capstones.png"), setup = prepared)]
#[bench::gs1(args = ("tests/data/gs1.png"), setup = prepared)]
#[bench::art(args = ("benchmarks/data/art_small.png"), setup = prepared)]
fn detect_grids(mut img: PreparedImage<GrayImage>) -> usize {
    black_box(black_box(&mut img).detect_grids().len())
}

#[library_benchmark]
#[bench::gogh(args = ("tests/data/full/gogh.jpg"), setup = owned_grids)]
#[bench::multiple(args = ("tests/data/full/multiple.png"), setup = owned_grids)]
#[bench::superlong(args = ("tests/data/full/superlong.gif"), setup = owned_grids)]
#[bench::asymmetric(args = ("tests/data/full/asymmetric_capstones.png"), setup = owned_grids)]
#[bench::gs1(args = ("tests/data/gs1.png"), setup = owned_grids)]
fn decode(grids: Vec<Grid<SimpleGrid>>) -> usize {
    let mut decoded = 0;
    for grid in black_box(&grids) {
        decoded += black_box(grid.decode()).is_ok() as usize;
    }
    decoded
}

library_benchmark_group!(
    name = pipeline,
    benchmarks = [prepare, detect_grids, decode]
);

main!(library_benchmark_groups = pipeline);
