//! Pen lines along a row or a column lie on whole pixels as NetLogo 7.0.4 draws them (Java2D's
//! stroke normalization, `render.rs`): each end moves down to the nearest pixel center; a line
//! of width 1 is one row of solid pixels, of width 3 three. Recorded from NetLogo 7.0.4 as a
//! black box (the equality sweep's export-world drawing, 2026-11-17): white lines on a 13-pixel
//! patch, a sixteenth of a pixel apart in eight steps, across and down; for each, seven pixels
//! across the line. (A line drawn half a pixel off lies over two rows at half strength.)

use std::path::Path;
use std::time::Duration;

use logos_bridge_client::protocol::DataFrame;

#[test]
fn lines_along_rows_and_columns_lie_on_whole_pixels() {
    // (model, across a row?, the fixed column or row, the first pixel, NetLogo's values)
    let cases: &[(&str, bool, usize, usize, [u8; 7])] = &[
        ("pen-1", true, 84, 55, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-1", false, 110, 159, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-1", true, 84, 79, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-1", false, 110, 187, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", true, 84, 104, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", false, 110, 214, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-1", true, 84, 128, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-1", false, 110, 242, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", true, 84, 153, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", false, 110, 270, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", true, 84, 177, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", false, 110, 297, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-1", true, 84, 201, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-1", false, 110, 325, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", true, 84, 226, [0, 0, 255, 0, 0, 0, 0]),
        ("pen-1", false, 110, 352, [0, 0, 0, 255, 0, 0, 0]),
        ("pen-3", true, 84, 55, [0, 0, 255, 255, 255, 0, 0]),
        ("pen-3", false, 110, 159, [0, 0, 255, 255, 255, 0, 0]),
        ("pen-3", true, 84, 79, [0, 0, 255, 255, 255, 0, 0]),
        ("pen-3", false, 110, 187, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", true, 84, 104, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", false, 110, 214, [0, 0, 255, 255, 255, 0, 0]),
        ("pen-3", true, 84, 128, [0, 0, 255, 255, 255, 0, 0]),
        ("pen-3", false, 110, 242, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", true, 84, 153, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", false, 110, 270, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", true, 84, 177, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", false, 110, 297, [0, 0, 255, 255, 255, 0, 0]),
        ("pen-3", true, 84, 201, [0, 0, 255, 255, 255, 0, 0]),
        ("pen-3", false, 110, 325, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", true, 84, 226, [0, 255, 255, 255, 0, 0, 0]),
        ("pen-3", false, 110, 352, [0, 0, 255, 255, 255, 0, 0]),
    ];
    let bridge = logos_native_bridge::start().expect("the native bridge");
    for model in ["pen-1", "pen-3"] {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/data/pen_lines")
                .join(format!("{model}.nlogox")),
        )
        .unwrap();
        let ws = bridge.open_string(&text).expect("open").workspace;
        bridge
            .command_with_timeout(ws, "setup", Duration::from_secs(60))
            .unwrap();
        while bridge.try_data_frame().is_some() {}
        bridge.snapshot(ws, true, false).expect("snapshot");
        let view = loop {
            match bridge.next_data_frame(Duration::from_secs(30)) {
                Some(DataFrame::View(v)) if v.workspace as u64 == ws.0 && v.run == 0 => break v,
                Some(_) => {}
                None => panic!("{model}: no view frame"),
            }
        };
        let _ = bridge.dispose(ws);
        let at = |x: usize, y: usize| view.rgba[(y * view.width as usize + x) * 4];
        for (m, across, fixed, first, want) in cases {
            if *m != model {
                continue;
            }
            let got: Vec<u8> = (0..7)
                .map(|i| {
                    if *across {
                        at(*fixed, first + i)
                    } else {
                        at(first + i, *fixed)
                    }
                })
                .collect();
            assert_eq!(
                got, want,
                "{model}, across {across} at {fixed}, from {first}"
            );
        }
    }
}
