#![cfg(feature = "img")]

use std::collections::HashSet;

#[test]
fn test_full_time() {
    let jpg = image::open("tests/data/full/gogh.jpg").unwrap().to_luma8();

    let mut search_img = rqrr::PreparedImage::prepare(jpg);
    let grids = search_img.detect_grids();
    assert_eq!(grids.len(), 3);

    let mut codes = HashSet::new();
    for grid in grids {
        let (_meta, content) = grid.decode().unwrap();
        codes.insert(content);
    }
    let mut ref_set = HashSet::new();
    ref_set.insert("https://github.com/WanzenBug/rqrr".to_string());
    ref_set.insert("rqrr".to_string());
    ref_set.insert("1234567891011121314151617181920".to_string());
    assert_eq!(codes, ref_set);
}

#[test]
fn test_full_large_version() {
    let gif = image::open("tests/data/full/superlong.gif")
        .unwrap()
        .to_luma8();

    let mut search_img = rqrr::PreparedImage::prepare(gif);
    let grids = search_img.detect_grids();
    assert_eq!(grids.len(), 1);

    let (meta, content) = grids[0].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(14));
    assert_eq!(content, "superlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdatasuperlongdata");
}

#[test]
fn test_full_multi() {
    let png = image::open("tests/data/full/multiple.png")
        .unwrap()
        .to_luma8();

    let mut search_img = rqrr::PreparedImage::prepare(png);
    let grids = search_img.detect_grids();
    assert_eq!(grids.len(), 3);

    let (meta, content) = grids[0].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(13));
    assert_eq!(content, "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariat");

    let (meta, content) = grids[1].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(13));
    assert_eq!(content, "ur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea comm");

    let (meta, content) = grids[2].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(11));
    assert_eq!(content, "odo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.");
}

#[test]
fn test_full_multi_rotated() {
    let png = image::open("tests/data/full/multiple_rotated.png")
        .unwrap()
        .to_luma8();

    let mut search_img = rqrr::PreparedImage::prepare(png);
    let grids = search_img.detect_grids();
    assert_eq!(grids.len(), 3);

    let (meta, content) = grids[0].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(13));
    assert_eq!(content, "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariat");

    let (meta, content) = grids[1].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(13));
    assert_eq!(content, "ur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea comm");

    let (meta, content) = grids[2].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(11));
    assert_eq!(content, "odo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.");
}

#[test]
fn test_gs1() {
    // GS1 QR Codes (FNC1 in first position) made with bwip-js. They hold
    // (01)09506000134352(10)ABC123(21)SER42 and the same with AB%12 as the
    // value of (10). A GS separator ends the variable length field (10); the
    // encoder writes it as `%` in alphanumeric mode, and a literal `%` as `%%`.
    for (path, expected) in [
        (
            "tests/data/gs1.png",
            "010950600013435210ABC123\u{1d}21SER42",
        ),
        (
            "tests/data/gs1_percent.png",
            "010950600013435210AB%12\u{1d}21SER42",
        ),
    ] {
        let png = image::open(path).unwrap().to_luma8();

        let mut search_img = rqrr::PreparedImage::prepare(png);
        let grids = search_img.detect_grids();
        assert_eq!(grids.len(), 1, "{path}");

        let (_meta, content) = grids[0].decode().unwrap();
        assert_eq!(content, expected, "{path}");
    }
}

#[test]
fn test_mirrored() {
    let img = image::open("tests/data/mirrored.gif").unwrap().to_luma8();

    let mut search_img = rqrr::PreparedImage::prepare(img);
    let grids = search_img.detect_grids();
    assert_eq!(grids.len(), 1);

    let (meta, raw) = grids[0].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(1));
    assert_eq!(meta.ecc_level, 0);
    assert_eq!(meta.mask, 0);
    assert_eq!(raw, "rqrr");
}

/// A scanned code whose three finder patterns sit at visibly unequal
/// distances, scoring just over the first-pass viability threshold. Nothing
/// else in the image competes for those capstones, so the relaxed second pass
/// has to pick them up.
#[test]
fn test_full_asymmetric_capstones() {
    let png = image::open("tests/data/full/asymmetric_capstones.png")
        .unwrap()
        .to_luma8();

    let mut search_img = rqrr::PreparedImage::prepare(png);
    let grids = search_img.detect_grids();
    assert_eq!(grids.len(), 1);

    let (meta, content) = grids[0].decode().unwrap();
    assert_eq!(meta.version, rqrr::Version(2));
    assert_eq!(content, "VlACKS54ZWneBua5wgAAAIQA");
}

/// One pixel per module leaves no room for error: a transform that is off by
/// half a pixel reads the neighboring modules.
#[test]
fn test_one_pixel_per_module() {
    use rqrr::BitGrid;

    let png = image::open("tests/data/full/multiple.png")
        .unwrap()
        .to_luma8();
    let mut source = rqrr::PreparedImage::prepare(png);

    for grid in source.detect_grids() {
        let size = grid.grid.size();
        let (_meta, expected) = grid.decode().unwrap();

        for offset in (0..180).step_by(15) {
            let image_size = size + 2 * offset;
            let modules = offset..offset + size;
            let mut img =
                rqrr::PreparedImage::prepare_from_bitmap(image_size, image_size, |x, y| {
                    modules.contains(&x)
                        && modules.contains(&y)
                        && grid.grid.bit(y - offset, x - offset)
                });

            let grids = img.detect_grids();
            assert_eq!(grids.len(), 1, "size {size}, offset {offset}");
            let content = grids[0].decode().map(|(_meta, content)| content);
            assert_eq!(
                content.as_ref(),
                Ok(&expected),
                "size {size}, offset {offset}"
            );
        }
    }
}
