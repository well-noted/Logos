//! MP4 files of H.264 video, as the `vid` extension's recorder saves them: each frame a picture
//! of its own (an IDR picture) whose macroblocks hold their samples uncompressed (I_PCM),
//! in the Baseline profile, 25 frames a second. Such a stream needs no motion search or
//! transform, so it is exact and simple to write, at the cost of size (about 1.5 bytes a
//! pixel a frame). Written from ITU-T H.264 (the syntax of sequence and picture parameter
//! sets, slices and macroblocks) and ISO/IEC 14496-12 and -15 (the MP4 boxes and `avcC`).

/// Frames a second, as NetLogo's recorder writes them.
pub const FRAME_RATE: u32 = 25;

/// The movie's clock: ticks a second.
const TIMESCALE: u32 = 12_800;

/// Bits written most significant first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    /// Bits in the last byte so far.
    used: u8,
}

impl Bits {
    fn bit(&mut self, b: bool) {
        if self.used == 0 {
            self.bytes.push(0);
        }
        if b {
            *self.bytes.last_mut().unwrap() |= 0x80 >> self.used;
        }
        self.used = (self.used + 1) % 8;
    }

    fn bits(&mut self, value: u64, n: u32) {
        for i in (0..n).rev() {
            self.bit(value >> i & 1 == 1);
        }
    }

    /// An unsigned Exp-Golomb code, `ue(v)`.
    fn ue(&mut self, value: u32) {
        let v = u64::from(value) + 1;
        let len = 64 - v.leading_zeros();
        self.bits(0, len - 1);
        self.bits(v, len);
    }

    /// A signed Exp-Golomb code, `se(v)`.
    fn se(&mut self, value: i32) {
        let mapped = if value > 0 {
            2 * value as u32 - 1
        } else {
            (-2 * value) as u32
        };
        self.ue(mapped);
    }

    fn aligned(&self) -> bool {
        self.used == 0
    }

    /// The trailing bits of an RBSP: a 1, then 0s to the byte.
    fn trailing(&mut self) {
        self.bit(true);
        while !self.aligned() {
            self.bit(false);
        }
    }
}

/// A NAL unit: its header byte and its payload, with emulation-prevention bytes so no start
/// code appears inside.
fn nal(header: u8, rbsp: &[u8]) -> Vec<u8> {
    let mut out = vec![header];
    let mut zeros = 0;
    for &b in rbsp {
        if zeros >= 2 && b <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
    }
    out
}

/// A picture to encode: its size in pixels and its pixels, RGB row by row from the top.
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub rgb: &'a [u8],
}

/// The H.264 level for a picture of `mbs` macroblocks, 25 a second, by the table of levels'
/// largest frame and macroblock rate; at least 3.0.
fn level(mbs: u32) -> u8 {
    let rate = mbs * FRAME_RATE;
    [
        (30, 1620, 40_500),
        (31, 3600, 108_000),
        (32, 5120, 216_000),
        (40, 8192, 245_760),
        (42, 8704, 522_240),
        (50, 22_080, 589_824),
        (51, 36_864, 983_040),
        (52, 36_864, 2_073_600),
    ]
    .iter()
    .find(|(_, frame, per_second)| mbs <= *frame && rate <= *per_second)
    .map_or(52, |(level, _, _)| *level)
}

/// The sequence and picture parameter sets for pictures `width` by `height`.
fn parameter_sets(width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
    let (mbw, mbh) = (width.div_ceil(16), height.div_ceil(16));
    let mut s = Bits::default();
    s.bits(66, 8); // Baseline
    s.bits(0b1100_0000, 8); // constrained: sets 0 and 1
    s.bits(u64::from(level(mbw * mbh)), 8);
    s.ue(0); // seq_parameter_set_id
    s.ue(0); // log2_max_frame_num_minus4
    s.ue(2); // pic_order_cnt_type
    s.ue(1); // max_num_ref_frames
    s.bit(false); // gaps_in_frame_num_value_allowed_flag
    s.ue(mbw - 1);
    s.ue(mbh - 1);
    s.bit(true); // frame_mbs_only_flag
    s.bit(true); // direct_8x8_inference_flag
    let (crop_right, crop_bottom) = (mbw * 16 - width, mbh * 16 - height);
    let cropped = crop_right > 0 || crop_bottom > 0;
    s.bit(cropped);
    if cropped {
        // In units of two pixels for 4:2:0 frames.
        s.ue(0);
        s.ue(crop_right / 2);
        s.ue(0);
        s.ue(crop_bottom / 2);
    }
    // Colors as BT.601, in the limited range.
    s.bit(true); // vui_parameters_present_flag
    s.bit(false); // aspect_ratio_info_present_flag
    s.bit(false); // overscan_info_present_flag
    s.bit(true); // video_signal_type_present_flag
    s.bits(5, 3); // video_format: unspecified
    s.bit(false); // video_full_range_flag
    s.bit(true); // colour_description_present_flag
    s.bits(6, 8);
    s.bits(6, 8);
    s.bits(6, 8);
    s.bit(false); // chroma_loc_info_present_flag
    s.bit(false); // timing_info_present_flag
    s.bit(false); // nal_hrd_parameters_present_flag
    s.bit(false); // vcl_hrd_parameters_present_flag
    s.bit(false); // pic_struct_present_flag
    s.bit(false); // bitstream_restriction_flag
    s.trailing();
    let mut p = Bits::default();
    p.ue(0); // pic_parameter_set_id
    p.ue(0); // seq_parameter_set_id
    p.bit(false); // entropy_coding_mode_flag: CAVLC
    p.bit(false); // bottom_field_pic_order_in_frame_present_flag
    p.ue(0); // num_slice_groups_minus1
    p.ue(0); // num_ref_idx_l0_default_active_minus1
    p.ue(0); // num_ref_idx_l1_default_active_minus1
    p.bit(false); // weighted_pred_flag
    p.bits(0, 2); // weighted_bipred_idc
    p.se(0); // pic_init_qp_minus26
    p.se(0); // pic_init_qs_minus26
    p.se(0); // chroma_qp_index_offset
    p.bit(true); // deblocking_filter_control_present_flag
    p.bit(false); // constrained_intra_pred_flag
    p.bit(false); // redundant_pic_cnt_present_flag
    p.trailing();
    (nal(0x67, &s.bytes), nal(0x68, &p.bytes))
}

/// A frame's pixels as Y, Cb and Cr (BT.601, limited range), the chroma at half size, padded to
/// whole macroblocks by repeating the last row and column.
pub(crate) fn ycbcr(frame: &Frame, mbw: u32, mbh: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (w, h) = (mbw as usize * 16, mbh as usize * 16);
    let pixel = |x: usize, y: usize| {
        let x = x.min(frame.width as usize - 1);
        let y = y.min(frame.height as usize - 1);
        let i = 3 * (y * frame.width as usize + x);
        [
            f32::from(frame.rgb[i]),
            f32::from(frame.rgb[i + 1]),
            f32::from(frame.rgb[i + 2]),
        ]
    };
    let mut luma = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let [r, g, b] = pixel(x, y);
            luma[y * w + x] =
                (16.0 + (65.481 * r + 128.553 * g + 24.966 * b) / 255.0).round() as u8;
        }
    }
    let (cw, ch) = (w / 2, h / 2);
    let (mut cb, mut cr) = (vec![0u8; cw * ch], vec![0u8; cw * ch]);
    for y in 0..ch {
        for x in 0..cw {
            let mut sum = [0.0f32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = pixel(2 * x + dx, 2 * y + dy);
                for c in 0..3 {
                    sum[c] += p[c] / 4.0;
                }
            }
            let [r, g, b] = sum;
            cb[y * cw + x] = (128.0 + (-37.797 * r - 74.203 * g + 112.0 * b) / 255.0).round() as u8;
            cr[y * cw + x] = (128.0 + (112.0 * r - 93.786 * g - 18.214 * b) / 255.0).round() as u8;
        }
    }
    (luma, cb, cr)
}

/// A frame as an IDR slice of I_PCM macroblocks.
fn slice(frame: &Frame, idr_id: u32) -> Vec<u8> {
    let (mbw, mbh) = (frame.width.div_ceil(16), frame.height.div_ceil(16));
    let (luma, cb, cr) = ycbcr(frame, mbw, mbh);
    planes_slice(&luma, &cb, &cr, mbw, mbh, idr_id)
}

/// A frame's planes, as [`ycbcr`] gives them for `mbw` by `mbh` macroblocks, as an IDR slice
/// of I_PCM macroblocks.
fn planes_slice(luma: &[u8], cb: &[u8], cr: &[u8], mbw: u32, mbh: u32, idr_id: u32) -> Vec<u8> {
    let (w, cw) = (mbw as usize * 16, mbw as usize * 8);
    let mut s = Bits::default();
    s.ue(0); // first_mb_in_slice
    s.ue(7); // slice_type: I, as all of the picture's
    s.ue(0); // pic_parameter_set_id
    s.bits(0, 4); // frame_num
    s.ue(idr_id);
    s.bit(false); // no_output_of_prior_pics_flag
    s.bit(false); // long_term_reference_flag
    s.se(0); // slice_qp_delta
    s.ue(1); // disable_deblocking_filter_idc: off
    for my in 0..mbh as usize {
        for mx in 0..mbw as usize {
            s.ue(25); // mb_type: I_PCM
            while !s.aligned() {
                s.bit(false);
            }
            for y in 0..16 {
                let row = (my * 16 + y) * w + mx * 16;
                s.bytes.extend_from_slice(&luma[row..row + 16]);
            }
            for plane in [cb, cr] {
                for y in 0..8 {
                    let row = (my * 8 + y) * cw + mx * 8;
                    s.bytes.extend_from_slice(&plane[row..row + 8]);
                }
            }
        }
    }
    s.trailing();
    nal(0x65, &s.bytes)
}

/// A box: its size, its type, and its contents.
fn mp4_box(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size: usize = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&(size as u32).to_be_bytes());
    out.extend_from_slice(kind);
    for p in parts {
        out.extend_from_slice(p);
    }
    out
}

/// A full box: a box that starts with its version and flags.
fn full_box(kind: &[u8; 4], version: u8, flags: u32, parts: &[&[u8]]) -> Vec<u8> {
    let mut head = flags.to_be_bytes();
    head[0] = version;
    let mut all: Vec<&[u8]> = vec![&head];
    all.extend_from_slice(parts);
    mp4_box(kind, &all)
}

fn be32(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// The unity matrix of a movie or track header.
const MATRIX: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];

/// An MP4 file of the frames, all `width` by `height` (even sizes), 25 a second.
pub fn mp4(width: u32, height: u32, frames: &[Frame]) -> Vec<u8> {
    let samples: Vec<Vec<u8>> = frames
        .iter()
        .enumerate()
        .map(|(i, f)| sample(f, i))
        .collect();
    let sizes: Vec<u32> = samples.iter().map(|s| s.len() as u32).collect();
    let (mut file, tail) = container(width, height, &sizes);
    for sample in &samples {
        file.extend_from_slice(sample);
    }
    file.extend_from_slice(&tail);
    file
}

/// Frame `index` of a movie as its sample in the file: an IDR slice after its length.
pub fn sample(frame: &Frame, index: usize) -> Vec<u8> {
    length_prefixed(slice(frame, (index % 2) as u32))
}

/// Frame `index` of a movie from its planes, as [`ycbcr`] gives them, as its sample in the
/// file.
pub(crate) fn planes_sample(
    (luma, cb, cr): (&[u8], &[u8], &[u8]),
    (mbw, mbh): (u32, u32),
    index: usize,
) -> Vec<u8> {
    length_prefixed(planes_slice(luma, cb, cr, mbw, mbh, (index % 2) as u32))
}

fn length_prefixed(unit: Vec<u8>) -> Vec<u8> {
    let mut sample = (unit.len() as u32).to_be_bytes().to_vec();
    sample.extend_from_slice(&unit);
    sample
}

/// What goes before and after a movie's samples of these sizes in its file: the file type
/// and the head of the data's box; then the movie's description.
pub fn container(width: u32, height: u32, sizes: &[u32]) -> (Vec<u8>, Vec<u8>) {
    let (sps, pps) = parameter_sets(width, height);
    let ftyp = mp4_box(
        b"ftyp",
        &[b"isom", &512u32.to_be_bytes(), b"isomiso2avc1mp41"],
    );
    let data: usize = sizes.iter().map(|&s| s as usize).sum();
    let wide = 8 + data > u32::MAX as usize;
    // The data's box, with a 64-bit size when it is larger than 4 GB.
    let mut mdat = Vec::new();
    if wide {
        mdat.extend_from_slice(&1u32.to_be_bytes());
        mdat.extend_from_slice(b"mdat");
        mdat.extend_from_slice(&(16 + data as u64).to_be_bytes());
    } else {
        mdat.extend_from_slice(&(8 + data as u32).to_be_bytes());
        mdat.extend_from_slice(b"mdat");
    }
    let first = (ftyp.len() + mdat.len()) as u64;
    let n = sizes.len() as u32;
    let delta = TIMESCALE / FRAME_RATE;
    let duration_ms = u64::from(n) * 1000 / u64::from(FRAME_RATE);

    let mvhd = full_box(
        b"mvhd",
        0,
        0,
        &[
            &be32(&[0, 0, 1000, duration_ms as u32, 0x10000]),
            &0x0100u16.to_be_bytes(),
            &[0; 10],
            &be32(&MATRIX),
            &[0; 24],
            &be32(&[2]),
        ],
    );
    let tkhd = full_box(
        b"tkhd",
        0,
        3,
        &[
            &be32(&[0, 0, 1, 0, duration_ms as u32]),
            &[0; 8],
            &[0; 4],
            &[0; 4],
            &be32(&MATRIX),
            &be32(&[width << 16, height << 16]),
        ],
    );
    let mdhd = full_box(
        b"mdhd",
        0,
        0,
        &[
            &be32(&[0, 0, TIMESCALE, n * delta]),
            &0x55C4u16.to_be_bytes(),
            &[0, 0],
        ],
    );
    let hdlr = full_box(
        b"hdlr",
        0,
        0,
        &[&[0; 4], b"vide", &[0; 12], b"VideoHandler\0"],
    );
    let vmhd = full_box(b"vmhd", 0, 1, &[&[0; 8]]);
    let url = full_box(b"url ", 0, 1, &[]);
    let dref = full_box(b"dref", 0, 0, &[&be32(&[1]), &url]);
    let dinf = mp4_box(b"dinf", &[&dref]);
    let mut avcc = vec![1, 66, 0b1100_0000, sps[3], 0xFF, 0xE1];
    avcc.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    avcc.extend_from_slice(&sps);
    avcc.push(1);
    avcc.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    avcc.extend_from_slice(&pps);
    let avcc = mp4_box(b"avcC", &[&avcc]);
    let mut compressor = [0u8; 32];
    compressor[1..12].copy_from_slice(b"Logos H.264");
    compressor[0] = 11;
    let avc1 = mp4_box(
        b"avc1",
        &[
            &[0; 6],
            &1u16.to_be_bytes(),
            &[0; 16],
            &(width as u16).to_be_bytes(),
            &(height as u16).to_be_bytes(),
            &be32(&[0x0048_0000, 0x0048_0000, 0]),
            &1u16.to_be_bytes(),
            &compressor,
            &0x0018u16.to_be_bytes(),
            &(-1i16).to_be_bytes(),
            &avcc,
        ],
    );
    let stsd = full_box(b"stsd", 0, 0, &[&be32(&[1]), &avc1]);
    let stts = full_box(b"stts", 0, 0, &[&be32(&[1, n, delta])]);
    let stsc = full_box(b"stsc", 0, 0, &[&be32(&[1, 1, n, 1])]);
    let stsz = full_box(b"stsz", 0, 0, &[&be32(&[0, n]), &be32(sizes)]);
    let chunk = if first > u64::from(u32::MAX) {
        full_box(b"co64", 0, 0, &[&be32(&[1]), &first.to_be_bytes()])
    } else {
        full_box(b"stco", 0, 0, &[&be32(&[1, first as u32])])
    };
    let stbl = mp4_box(b"stbl", &[&stsd, &stts, &stsc, &stsz, &chunk]);
    let minf = mp4_box(b"minf", &[&vmhd, &dinf, &stbl]);
    let mdia = mp4_box(b"mdia", &[&mdhd, &hdlr, &minf]);
    let trak = mp4_box(b"trak", &[&tkhd, &mdia]);
    let moov = mp4_box(b"moov", &[&mvhd, &trak]);

    let mut head = ftyp;
    head.extend_from_slice(&mdat);
    (head, moov)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_golomb_codes() {
        let mut b = Bits::default();
        for v in [0, 1, 2, 3, 7] {
            b.ue(v);
        }
        b.se(-1);
        b.trailing();
        // 1 010 011 00100 0001000 011 then the stop bit.
        let mut want = Bits::default();
        for bit in "1010011001000001000011".chars() {
            want.bit(bit == '1');
        }
        want.trailing();
        assert_eq!(b.bytes, want.bytes);
    }

    #[test]
    fn no_start_code_inside_a_unit() {
        assert_eq!(
            nal(0x65, &[0, 0, 1, 0, 0, 0]),
            vec![0x65, 0, 0, 3, 1, 0, 0, 3, 0]
        );
    }

    #[test]
    fn a_file_of_frames() {
        let rgb = vec![200u8; 3 * 30 * 18];
        let frames: Vec<Frame> = (0..3)
            .map(|_| Frame {
                width: 30,
                height: 18,
                rgb: &rgb,
            })
            .collect();
        let file = mp4(30, 18, &frames);
        assert_eq!(&file[4..8], b"ftyp");
        let moov = file.windows(4).position(|w| w == b"moov").unwrap();
        assert!(moov > 0);
        // Each sample: a length, then an IDR slice of 2 by 2 macroblocks of 384 bytes each.
        let mdat = file.windows(4).position(|w| w == b"mdat").unwrap() + 4;
        let len = u32::from_be_bytes(file[mdat..mdat + 4].try_into().unwrap()) as usize;
        assert_eq!(file[mdat + 4], 0x65);
        assert!(len > 4 * 384);
        assert_eq!(level(4), 30);
        assert_eq!(level(3600), 31);
    }
}
