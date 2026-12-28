//! `bitmap:to-base64` against NetLogo 7.0.4 (recorded 2026-12-03): the PNG bytes differ (another
//! encoder, a known harmless difference) but the pictures decoded are the same pixels, in the
//! same color type, for an import, its gray picture and a scaled one.

mod common;

use logos_engine_native::{Interface, Model, Topology, Value};

const T1: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x03, 0x08, 0x02, 0x00, 0x00, 0x00, 0x3b, 0x96, 0x39,
    0x91, 0x00, 0x00, 0x00, 0x2d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0x60, 0x60, 0xb0,
    0x61, 0x60, 0xa8, 0x60, 0x60, 0xd8, 0x02, 0x64, 0x31, 0xa4, 0x30, 0xd8, 0xa4, 0x88, 0x54, 0xa4,
    0x68, 0x6c, 0x49, 0x01, 0x0a, 0x9e, 0x60, 0xb0, 0x39, 0xa1, 0x51, 0x71, 0x22, 0x60, 0xcb, 0x89,
    0x0a, 0x00, 0x89, 0x2f, 0x0a, 0x51, 0x65, 0x9d, 0x30, 0x68, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

const NETLOGO: &[(&str, &str)] = &[
    (
        "g1",
        "iVBORw0KGgoAAAANSUhEUgAAAAQAAAADCAIAAAA7ljmRAAAALUlEQVR4XmNgYGCwYWCoYGDYAmQxpDDYpIhUpGhsSQEKnmCwOaFRcSJgy4kKAIkvClF1XAf/AAAAAElFTkSuQmCC",
    ),
    (
        "g2",
        "iVBORw0KGgoAAAANSUhEUgAAAAQAAAADCAAAAACRn/EaAAAAF0lEQVR4XmNgEFIxY7D2T65gKO1ZtBMAFIAELiMxGUgAAAAASUVORK5CYII=",
    ),
    (
        "g3",
        "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAG0lEQVR4XmOQk2T+P02S9z+D3Hqh/9PWR/wHADZCB2+YK7SgAAAAAElFTkSuQmCC",
    ),
];

fn decode(base64: &str) -> (png::OutputInfo, Vec<u8>) {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64)
        .unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    buffer.truncate(info.buffer_size());
    (info, buffer)
}

#[test]
fn the_pictures_have_netlogos_pixels() {
    let dir = std::env::temp_dir().join(format!("logos_bitmap_px_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t1.png"), T1).unwrap();
    let path = dir.join("t1.png").to_string_lossy().replace('\\', "/");
    let code = "extensions [ bitmap ]
globals [ g1 g2 g3 ]
to go
  set g1 bitmap:import \"{path}\"
  set g2 bitmap:to-grayscale g1
  set g3 bitmap:scaled g1 2 2
end
"
    .replace("{path}", &path);
    let language = std::sync::Arc::new(
        logos_syntax::Language::from_table(
            &logos_syntax::builtin::with_extensions(common::table()),
        )
        .unwrap(),
    );
    let mut m = Model::new(
        language,
        &[code.as_str()],
        &Interface {
            globals: Default::default(),
            plots: Vec::new(),
        },
        Topology::new((-2, 2), (-2, 2), true, true).unwrap(),
        0,
    )
    .unwrap();
    m.run("go").unwrap();
    for (var, want) in NETLOGO {
        let Value::String(got) = m.report(&format!("bitmap:to-base64 {var}")).unwrap() else {
            panic!("{var}: no text")
        };
        let got = got.trim_start_matches("data:image/png;base64,");
        let want = want.trim_start_matches("data:image/png;base64,");
        let (a, pa) = decode(got);
        let (b, pb) = decode(want);
        assert_eq!(
            (a.width, a.height, a.color_type, a.bit_depth),
            (b.width, b.height, b.color_type, b.bit_depth),
            "{var}"
        );
        assert_eq!(pa, pb, "{var}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
