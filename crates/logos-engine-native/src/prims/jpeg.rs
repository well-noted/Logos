//! JPEG images, decoded as Java decodes them. Java's
//! image reader uses the IJG's libjpeg, and another decoder's pixels can differ from it by a
//! few units of red, green or blue, more at the edges of a small image. What a JPEG file holds
//! is the JPEG standard's (ITU-T T.81); how libjpeg makes pixels of it is followed here from the
//! facts of its arithmetic, so the pixels are Java's: NetLogo 7.0.4's recorded imports of
//! 4:2:0, 4:2:2 and 4:4:4 JPEGs, progressive ones, ones with restarts or their own Huffman
//! tables, gray ones and ones of odd sizes match pixel for pixel (`tests/images.rs` in the
//! native bridge).
//!
//! - Huffman-coded JPEGs of 8-bit samples, sequential or progressive, with one component
//!   (gray) or three (YCbCr, or RGB when an Adobe marker says so, or the components are named
//!   R, G and B). Four components (CMYK), arithmetic coding, 12-bit samples and lossless JPEGs
//!   are refused, as Java refuses them.
//! - The inverse DCT is libjpeg's slow integer one: 13-bit constants, the columns then the
//!   rows, each pass rounded, the second giving samples around 128 limited to 0..255.
//! - Color samples kept at half the width are spread over two pixels with 3/4 of the nearer
//!   sample and 1/4 of the further one, and when they are kept at half the height too, in both
//!   directions (9/16, 3/16, 3/16 and 1/16), each output pixel rounded by turns up and down as
//!   libjpeg rounds; the first and last rows and columns repeat past the edge. When the half-
//!   width samples are two or fewer across, each is repeated instead, as libjpeg does; other
//!   ratios repeat samples too.
//! - YCbCr becomes RGB with libjpeg's factors in 16-bit fixed point.

/// A decoded image: its size, and its samples row by row from the top, gray or RGB.
pub(crate) struct Jpeg {
    pub width: u32,
    pub height: u32,
    pub gray: bool,
    pub samples: Vec<u8>,
}

/// Why a JPEG wasn't decoded.
pub(crate) enum JpegError {
    /// A kind of JPEG Java's reader refuses.
    Unsupported,
    /// Not a JPEG Java's reader can make sense of.
    Corrupt,
}

type Result<T> = std::result::Result<T, JpegError>;

pub(crate) fn decode(data: &[u8]) -> Result<Jpeg> {
    let mut decoder = Decoder {
        data,
        pos: 0,
        quant: [None; 4],
        dc: Default::default(),
        ac: Default::default(),
        frame: None,
        restart: 0,
        jfif: false,
        adobe: None,
        byte: 0,
        left: 0,
        at_marker: false,
        eobrun: 0,
    };
    decoder.read()?;
    decoder.finish()
}

/// Each place of a block in the order its coefficients are coded (zigzag), as its place in
/// the block's rows.
const NATURAL: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// A Huffman table, as the standard decodes one (its Annex F): for each code length, the
/// first and last code and where its values start.
#[derive(Clone, Default)]
struct Huffman {
    min: [i32; 17],
    max: [i32; 17],
    first: [usize; 17],
    values: Vec<u8>,
}

impl Huffman {
    fn new(counts: &[u8; 16], values: Vec<u8>) -> Huffman {
        let mut table = Huffman {
            values,
            ..Huffman::default()
        };
        let (mut code, mut k) = (0i32, 0usize);
        for len in 1..=16 {
            let n = counts[len - 1] as usize;
            table.first[len] = k;
            table.min[len] = code;
            code += n as i32;
            k += n;
            table.max[len] = if n > 0 { code - 1 } else { -1 };
            code <<= 1;
        }
        table
    }
}

#[derive(Clone)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    table: usize,
    /// The quantization table, in the blocks' row order, as it was when the component's first
    /// scan began.
    quant: Option<[u16; 64]>,
    /// The samples it has, across and down, and the blocks that hold them.
    width: usize,
    height: usize,
    blocks_x: usize,
    blocks_y: usize,
    /// The blocks kept, whole MCUs of them.
    stride: usize,
    rows: usize,
    /// 64 coefficients a block, in the blocks' row order.
    coefficients: Vec<i32>,
    dc_table: usize,
    ac_table: usize,
    predicted: i32,
}

struct Frame {
    width: usize,
    height: usize,
    progressive: bool,
    components: Vec<Component>,
    h_max: usize,
    v_max: usize,
}

struct Decoder<'d> {
    data: &'d [u8],
    pos: usize,
    quant: [Option<[u16; 64]>; 4],
    dc: [Option<Huffman>; 4],
    ac: [Option<Huffman>; 4],
    frame: Option<Frame>,
    restart: usize,
    jfif: bool,
    adobe: Option<u8>,
    /// The bits of the entropy-coded data: the byte being read and how many of its bits are
    /// left, and whether a marker ended the data (the bits after it read as 0).
    byte: u32,
    left: u32,
    at_marker: bool,
    /// Blocks left with no more coefficients in this band (progressive scans).
    eobrun: u32,
}

impl<'d> Decoder<'d> {
    fn u8(&mut self) -> Result<u8> {
        let b = *self.data.get(self.pos).ok_or(JpegError::Corrupt)?;
        self.pos += 1;
        Ok(b)
    }

    fn u16(&mut self) -> Result<usize> {
        Ok((usize::from(self.u8()?) << 8) | usize::from(self.u8()?))
    }

    /// The segment after a marker: its bytes, without its length.
    fn segment(&mut self) -> Result<&'d [u8]> {
        let data: &'d [u8] = self.data;
        let len = self.u16()?;
        let end = (self.pos + len)
            .checked_sub(2)
            .filter(|&e| e <= data.len() && len >= 2)
            .ok_or(JpegError::Corrupt)?;
        let start = self.pos;
        self.pos = end;
        Ok(&data[start..end])
    }

    /// The next marker's code, skipping what isn't one.
    fn marker(&mut self) -> Result<u8> {
        loop {
            while self.u8()? != 0xFF {}
            let mut code = self.u8()?;
            while code == 0xFF {
                code = self.u8()?;
            }
            if code != 0 {
                return Ok(code);
            }
        }
    }

    fn read(&mut self) -> Result<()> {
        if self.data.get(..2) != Some(&[0xFF, 0xD8]) {
            return Err(JpegError::Corrupt);
        }
        self.pos = 2;
        loop {
            let code = match self.marker() {
                Ok(code) => code,
                // A file that ends early: what it has, as libjpeg reads it.
                Err(_) if self.frame.is_some() => return Ok(()),
                Err(e) => return Err(e),
            };
            match code {
                0xD9 => return Ok(()),
                0xE0 => {
                    let s = self.segment()?;
                    if s.starts_with(b"JFIF\0") {
                        self.jfif = true;
                    }
                }
                0xEE => {
                    let s = self.segment()?;
                    if s.len() >= 12 && s.starts_with(b"Adobe") {
                        self.adobe = Some(s[11]);
                    }
                }
                0xDB => self.quant_tables()?,
                0xC4 => self.huffman_tables()?,
                0xDD => {
                    let s = self.segment()?;
                    let s = s.get(..2).ok_or(JpegError::Corrupt)?;
                    self.restart = (usize::from(s[0]) << 8) | usize::from(s[1]);
                }
                0xC0..=0xC2 => self.start_frame(code == 0xC2)?,
                // Lossless, hierarchical and arithmetic-coded frames.
                0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                    return Err(JpegError::Unsupported);
                }
                0xDA => self.scan()?,
                // The other markers have segments to skip; restarts out of place have none.
                0xD0..=0xD7 | 0x01 => {}
                _ => {
                    self.segment()?;
                }
            }
        }
    }

    fn quant_tables(&mut self) -> Result<()> {
        let s = self.segment()?;
        let mut i = 0;
        while i < s.len() {
            let (precision, id) = (s[i] >> 4, usize::from(s[i] & 15));
            i += 1;
            let size = if precision == 0 { 64 } else { 128 };
            let values = s.get(i..i + size).ok_or(JpegError::Corrupt)?;
            let mut table = [0u16; 64];
            for (k, &place) in NATURAL.iter().enumerate() {
                table[place] = if precision == 0 {
                    u16::from(values[k])
                } else {
                    (u16::from(values[2 * k]) << 8) | u16::from(values[2 * k + 1])
                };
            }
            *self.quant.get_mut(id).ok_or(JpegError::Corrupt)? = Some(table);
            i += size;
        }
        Ok(())
    }

    fn huffman_tables(&mut self) -> Result<()> {
        let s = self.segment()?;
        let mut i = 0;
        while i < s.len() {
            let (class, id) = (s[i] >> 4, usize::from(s[i] & 15));
            let counts: [u8; 16] = s
                .get(i + 1..i + 17)
                .ok_or(JpegError::Corrupt)?
                .try_into()
                .map_err(|_| JpegError::Corrupt)?;
            let n: usize = counts.iter().map(|&c| usize::from(c)).sum();
            let values = s
                .get(i + 17..i + 17 + n)
                .ok_or(JpegError::Corrupt)?
                .to_vec();
            let table = Some(Huffman::new(&counts, values));
            let tables = if class == 0 {
                &mut self.dc
            } else {
                &mut self.ac
            };
            *tables.get_mut(id).ok_or(JpegError::Corrupt)? = table;
            i += 17 + n;
        }
        Ok(())
    }

    fn start_frame(&mut self, progressive: bool) -> Result<()> {
        let s = self.segment()?;
        if s.len() < 6 {
            return Err(JpegError::Corrupt);
        }
        if s[0] != 8 {
            return Err(JpegError::Unsupported);
        }
        let height = (usize::from(s[1]) << 8) | usize::from(s[2]);
        let width = (usize::from(s[3]) << 8) | usize::from(s[4]);
        let n = usize::from(s[5]);
        if width == 0 || height == 0 || n == 0 || s.len() < 6 + 3 * n {
            return Err(JpegError::Corrupt);
        }
        let mut components = Vec::with_capacity(n);
        for c in 0..n {
            let at = 6 + 3 * c;
            let (h, v) = (usize::from(s[at + 1] >> 4), usize::from(s[at + 1] & 15));
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
                return Err(JpegError::Corrupt);
            }
            components.push(Component {
                id: s[at],
                h,
                v,
                table: usize::from(s[at + 2] & 3),
                quant: None,
                width: 0,
                height: 0,
                blocks_x: 0,
                blocks_y: 0,
                stride: 0,
                rows: 0,
                coefficients: Vec::new(),
                dc_table: 0,
                ac_table: 0,
                predicted: 0,
            });
        }
        let h_max = components.iter().map(|c| c.h).max().unwrap_or(1);
        let v_max = components.iter().map(|c| c.v).max().unwrap_or(1);
        let (mcus_x, mcus_y) = (width.div_ceil(8 * h_max), height.div_ceil(8 * v_max));
        for c in &mut components {
            c.width = (width * c.h).div_ceil(h_max);
            c.height = (height * c.v).div_ceil(v_max);
            c.blocks_x = c.width.div_ceil(8);
            c.blocks_y = c.height.div_ceil(8);
            c.stride = c.blocks_x.next_multiple_of(c.h).max(mcus_x * c.h);
            c.rows = c.blocks_y.next_multiple_of(c.v).max(mcus_y * c.v);
            c.coefficients = vec![0; 64 * c.stride * c.rows];
        }
        self.frame = Some(Frame {
            width,
            height,
            progressive,
            components,
            h_max,
            v_max,
        });
        Ok(())
    }

    // --- The entropy-coded data ------------------------------------------------------------

    fn next_byte(&mut self) -> u32 {
        if self.at_marker {
            return 0;
        }
        let Some(&b) = self.data.get(self.pos) else {
            self.at_marker = true;
            return 0;
        };
        if b != 0xFF {
            self.pos += 1;
            return u32::from(b);
        }
        let mut next = self.pos + 1;
        while self.data.get(next) == Some(&0xFF) {
            next += 1;
        }
        if self.data.get(next) == Some(&0) {
            self.pos = next + 1;
            0xFF
        } else {
            self.at_marker = true;
            0
        }
    }

    fn bit(&mut self) -> u32 {
        if self.left == 0 {
            self.byte = self.next_byte();
            self.left = 8;
        }
        self.left -= 1;
        (self.byte >> self.left) & 1
    }

    fn bits(&mut self, n: u32) -> i32 {
        let mut v = 0i32;
        for _ in 0..n {
            v = (v << 1) | self.bit() as i32;
        }
        v
    }

    /// `n` bits as a signed value (the standard's EXTEND).
    fn signed(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        let v = self.bits(n);
        if v < 1 << (n - 1) {
            v - (1 << n) + 1
        } else {
            v
        }
    }

    /// The next value of a Huffman table; 0 for a code it doesn't have.
    fn huffman(&mut self, table: &Huffman) -> u8 {
        let mut code = self.bit() as i32;
        for len in 1..=16 {
            if code <= table.max[len] {
                let i = table.first[len] + (code - table.min[len]) as usize;
                return table.values.get(i).copied().unwrap_or(0);
            }
            code = (code << 1) | self.bit() as i32;
        }
        0
    }

    fn reset_bits(&mut self) {
        self.left = 0;
        self.at_marker = false;
    }

    // --- Scans ---------------------------------------------------------------------------

    fn scan(&mut self) -> Result<()> {
        let s = self.segment()?;
        let mut frame = self.frame.take().ok_or(JpegError::Corrupt)?;
        let n = usize::from(*s.first().ok_or(JpegError::Corrupt)?);
        if n == 0 || s.len() < 4 + 2 * n {
            return Err(JpegError::Corrupt);
        }
        let mut members = Vec::with_capacity(n);
        for i in 0..n {
            let (id, tables) = (s[1 + 2 * i], s[2 + 2 * i]);
            let c = frame
                .components
                .iter()
                .position(|c| c.id == id)
                .ok_or(JpegError::Corrupt)?;
            let component = &mut frame.components[c];
            component.dc_table = usize::from(tables >> 4) & 3;
            component.ac_table = usize::from(tables & 15) & 3;
            if component.quant.is_none() {
                component.quant = self.quant[component.table];
            }
            members.push(c);
        }
        let at = 1 + 2 * n;
        let (start, end) = (usize::from(s[at]), usize::from(s[at + 1]).min(63));
        let (high, low) = (u32::from(s[at + 2] >> 4), u32::from(s[at + 2] & 15));
        let band = Band {
            start,
            end,
            high,
            low,
        };
        for &c in &members {
            frame.components[c].predicted = 0;
        }
        self.eobrun = 0;
        self.reset_bits();
        let decoded = self.scan_blocks(&mut frame, &members, band);
        self.frame = Some(frame);
        decoded?;
        // On to the marker after the data.
        self.reset_bits();
        while self.pos < self.data.len() {
            if self.data[self.pos] == 0xFF
                && self
                    .data
                    .get(self.pos + 1)
                    .is_some_and(|&b| b != 0 && b != 0xFF)
                && !(0xD0..=0xD7).contains(&self.data[self.pos + 1])
            {
                break;
            }
            self.pos += 1;
        }
        Ok(())
    }

    fn scan_blocks(&mut self, frame: &mut Frame, members: &[usize], band: Band) -> Result<()> {
        let single = members.len() == 1;
        let (mcus_x, mcus_y) = if single {
            let c = &frame.components[members[0]];
            (c.blocks_x, c.blocks_y)
        } else {
            (
                frame.width.div_ceil(8 * frame.h_max),
                frame.height.div_ceil(8 * frame.v_max),
            )
        };
        let tables = (self.dc.clone(), self.ac.clone());
        for m in 0..mcus_x * mcus_y {
            if self.restart > 0 && m > 0 && m % self.restart == 0 {
                self.next_restart();
                for &c in members {
                    frame.components[c].predicted = 0;
                }
                self.eobrun = 0;
            }
            let (mx, my) = (m % mcus_x, m / mcus_x);
            for &c in members {
                let (h, v) = if single {
                    (1, 1)
                } else {
                    (frame.components[c].h, frame.components[c].v)
                };
                for by in 0..v {
                    for bx in 0..h {
                        let (x, y) = (mx * h + bx, my * v + by);
                        let component = &mut frame.components[c];
                        let block = 64 * (y * component.stride + x);
                        let dc = tables.0[component.dc_table].as_ref();
                        let ac = tables.1[component.ac_table].as_ref();
                        self.block(frame.progressive, component, block, dc, ac, band)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Past a restart marker: the bits left in the byte are padding.
    fn next_restart(&mut self) {
        self.reset_bits();
        while self.pos + 1 < self.data.len() {
            if self.data[self.pos] == 0xFF && (0xD0..=0xD7).contains(&self.data[self.pos + 1]) {
                self.pos += 2;
                return;
            }
            if self.data[self.pos] == 0xFF
                && self.data[self.pos + 1] != 0
                && self.data[self.pos + 1] != 0xFF
            {
                // Another marker: no restart here.
                return;
            }
            self.pos += 1;
        }
    }

    fn block(
        &mut self,
        progressive: bool,
        component: &mut Component,
        block: usize,
        dc: Option<&Huffman>,
        ac: Option<&Huffman>,
        band: Band,
    ) -> Result<()> {
        let Band {
            start,
            end,
            high,
            low,
        } = band;
        let coefficients = &mut component.coefficients[block..block + 64];
        if !progressive {
            let (dc, ac) = (dc.ok_or(JpegError::Corrupt)?, ac.ok_or(JpegError::Corrupt)?);
            let size = self.huffman(dc);
            component.predicted += self.signed(u32::from(size));
            coefficients[0] = component.predicted;
            let mut k = 1;
            while k < 64 {
                let rs = self.huffman(ac);
                let (run, size) = (usize::from(rs >> 4), u32::from(rs & 15));
                if size == 0 {
                    if run != 15 {
                        break;
                    }
                    k += 16;
                    continue;
                }
                k += run;
                coefficients[NATURAL[k.min(63)]] = self.signed(size);
                k += 1;
            }
            return Ok(());
        }
        if start == 0 {
            // The DC coefficient: its first bits, or one more.
            if high == 0 {
                let size = self.huffman(dc.ok_or(JpegError::Corrupt)?);
                component.predicted += self.signed(u32::from(size));
                coefficients[0] = component.predicted << low;
            } else if self.bit() == 1 {
                coefficients[0] |= 1 << low;
            }
            return Ok(());
        }
        let ac = ac.ok_or(JpegError::Corrupt)?;
        if high == 0 {
            self.ac_first(coefficients, ac, start, end, low);
        } else {
            self.ac_refine(coefficients, ac, start, end, low);
        }
        Ok(())
    }

    /// A progressive scan's first bits of a band of AC coefficients.
    fn ac_first(
        &mut self,
        coefficients: &mut [i32],
        ac: &Huffman,
        start: usize,
        end: usize,
        low: u32,
    ) {
        if self.eobrun > 0 {
            self.eobrun -= 1;
            return;
        }
        let mut k = start;
        while k <= end {
            let rs = self.huffman(ac);
            let (run, size) = (u32::from(rs >> 4), u32::from(rs & 15));
            if size == 0 {
                if run != 15 {
                    self.eobrun = (1 << run) - 1;
                    if run > 0 {
                        self.eobrun += self.bits(run) as u32;
                    }
                    break;
                }
                k += 16;
                continue;
            }
            k += run as usize;
            coefficients[NATURAL[k.min(63)]] = self.signed(size) * (1 << low);
            k += 1;
        }
    }

    /// A progressive scan's next bit of a band of AC coefficients: a bit more of each that
    /// isn't 0, and new ones of 1 or -1 at this bit.
    fn ac_refine(
        &mut self,
        coefficients: &mut [i32],
        ac: &Huffman,
        start: usize,
        end: usize,
        low: u32,
    ) {
        let (plus, minus) = (1 << low, -1 << low);
        let mut k = start;
        if self.eobrun == 0 {
            while k <= end {
                let rs = self.huffman(ac);
                let (mut run, size) = (i32::from(rs >> 4), rs & 15);
                let mut value = 0;
                if size != 0 {
                    value = if self.bit() == 1 { plus } else { minus };
                } else if run != 15 {
                    self.eobrun = 1 << run;
                    if run > 0 {
                        self.eobrun += self.bits(run as u32) as u32;
                    }
                    break;
                }
                // Past the coefficients already set, each with a bit more, and `run` zeros.
                while k <= end {
                    let place = NATURAL[k];
                    if coefficients[place] != 0 {
                        self.refine(&mut coefficients[place], plus, minus);
                    } else {
                        if run == 0 {
                            break;
                        }
                        run -= 1;
                    }
                    k += 1;
                }
                if value != 0 && k <= end {
                    coefficients[NATURAL[k]] = value;
                }
                k += 1;
            }
        }
        if self.eobrun > 0 {
            while k <= end {
                let place = NATURAL[k];
                if coefficients[place] != 0 {
                    self.refine(&mut coefficients[place], plus, minus);
                }
                k += 1;
            }
            self.eobrun -= 1;
        }
    }

    fn refine(&mut self, coefficient: &mut i32, plus: i32, minus: i32) {
        if self.bit() == 1 && (*coefficient & plus) == 0 {
            *coefficient += if *coefficient >= 0 { plus } else { minus };
        }
    }

    // --- Pixels --------------------------------------------------------------------------

    fn finish(mut self) -> Result<Jpeg> {
        let frame = self.frame.take().ok_or(JpegError::Corrupt)?;
        let rgb = match frame.components.len() {
            1 => false,
            3 => true,
            _ => return Err(JpegError::Unsupported),
        };
        let (width, height) = (frame.width, frame.height);
        let mut planes = Vec::with_capacity(frame.components.len());
        for c in &frame.components {
            if frame.h_max % c.h != 0 || frame.v_max % c.v != 0 {
                return Err(JpegError::Unsupported);
            }
            let quant = c.quant.or(self.quant[c.table]).ok_or(JpegError::Corrupt)?;
            let samples = samples(c, &quant);
            planes.push(upsample(
                &samples,
                c,
                frame.h_max / c.h,
                frame.v_max / c.v,
                width,
                height,
            ));
        }
        let samples = if !rgb {
            planes.swap_remove(0)
        } else if self.ycbcr(&frame) {
            ycbcr_to_rgb(&planes, width * height)
        } else {
            (0..width * height)
                .flat_map(|i| [planes[0][i], planes[1][i], planes[2][i]])
                .collect()
        };
        Ok(Jpeg {
            width: width as u32,
            height: height as u32,
            gray: !rgb,
            samples,
        })
    }

    /// Whether three components are YCbCr, as libjpeg guesses: JFIF says so, an Adobe marker
    /// says which, and otherwise components named R, G and B are RGB.
    fn ycbcr(&self, frame: &Frame) -> bool {
        if self.jfif {
            return true;
        }
        if let Some(transform) = self.adobe {
            return transform != 0;
        }
        let ids: Vec<u8> = frame.components.iter().map(|c| c.id).collect();
        ids != b"RGB"
    }
}

#[derive(Clone, Copy)]
struct Band {
    start: usize,
    end: usize,
    high: u32,
    low: u32,
}

/// A component's samples, `width` by `height`, from its blocks.
fn samples(c: &Component, quant: &[u16; 64]) -> Vec<u8> {
    let stride = c.stride * 8;
    let mut plane = vec![0u8; stride * c.rows * 8];
    let mut block = [0u8; 64];
    for by in 0..c.rows {
        for bx in 0..c.stride {
            let at = 64 * (by * c.stride + bx);
            inverse_dct(&c.coefficients[at..at + 64], quant, &mut block);
            for row in 0..8 {
                let to = (by * 8 + row) * stride + bx * 8;
                plane[to..to + 8].copy_from_slice(&block[row * 8..row * 8 + 8]);
            }
        }
    }
    let mut out = Vec::with_capacity(c.width * c.height);
    for y in 0..c.height {
        out.extend_from_slice(&plane[y * stride..y * stride + c.width]);
    }
    out
}

// libjpeg's slow integer inverse DCT: its constants, cosines times 2^13, rounded.
const BITS: u32 = 13;
const PASS1: u32 = 2;
const F0_298631336: i64 = 2446;
const F0_390180644: i64 = 3196;
const F0_541196100: i64 = 4433;
const F0_765366865: i64 = 6270;
const F0_899976223: i64 = 7373;
const F1_175875602: i64 = 9633;
const F1_501321110: i64 = 12299;
const F1_847759065: i64 = 15137;
const F1_961570560: i64 = 16069;
const F2_053119869: i64 = 16819;
const F2_562915447: i64 = 20995;
const F3_072711026: i64 = 25172;

/// `x` divided by 2^`n`, rounded.
fn descale(x: i64, n: u32) -> i64 {
    (x + (1 << (n - 1))) >> n
}

/// One dimension of the inverse DCT, of eight values `stride` apart: the eight outputs before
/// they are divided down.
fn idct_1d(v: [i64; 8]) -> [i64; 8] {
    // The even part.
    let z1 = (v[2] + v[6]) * F0_541196100;
    let tmp2 = z1 - v[6] * F1_847759065;
    let tmp3 = z1 + v[2] * F0_765366865;
    let tmp0 = (v[0] + v[4]) << BITS;
    let tmp1 = (v[0] - v[4]) << BITS;
    let (t10, t13) = (tmp0 + tmp3, tmp0 - tmp3);
    let (t11, t12) = (tmp1 + tmp2, tmp1 - tmp2);
    // The odd part.
    let (o0, o1, o2, o3) = (v[7], v[5], v[3], v[1]);
    let z1 = o0 + o3;
    let z2 = o1 + o2;
    let z3 = o0 + o2;
    let z4 = o1 + o3;
    let z5 = (z3 + z4) * F1_175875602;
    let o0 = o0 * F0_298631336;
    let o1 = o1 * F2_053119869;
    let o2 = o2 * F3_072711026;
    let o3 = o3 * F1_501321110;
    let z1 = -z1 * F0_899976223;
    let z2 = -z2 * F2_562915447;
    let z3 = -z3 * F1_961570560 + z5;
    let z4 = -z4 * F0_390180644 + z5;
    let o0 = o0 + z1 + z3;
    let o1 = o1 + z2 + z4;
    let o2 = o2 + z2 + z3;
    let o3 = o3 + z1 + z4;
    [
        t10 + o3,
        t11 + o2,
        t12 + o1,
        t13 + o0,
        t13 - o0,
        t12 - o1,
        t11 - o2,
        t10 - o3,
    ]
}

/// A sample from the second pass's value around 0, as libjpeg limits it: 128 more, kept in
/// 0..255 within its range of 1024 values, which wraps.
fn limit(x: i64) -> u8 {
    match x & 1023 {
        v @ 0..=127 => (v + 128) as u8,
        128..=511 => 255,
        512..=895 => 0,
        v => (v - 896) as u8,
    }
}

fn inverse_dct(coefficients: &[i32], quant: &[u16; 64], out: &mut [u8; 64]) {
    let mut work = [0i64; 64];
    for col in 0..8 {
        let v = std::array::from_fn(|row| {
            i64::from(coefficients[row * 8 + col]) * i64::from(quant[row * 8 + col])
        });
        let r = idct_1d(v);
        for row in 0..8 {
            work[row * 8 + col] = descale(r[row], BITS - PASS1);
        }
    }
    for row in 0..8 {
        let v = std::array::from_fn(|col| work[row * 8 + col]);
        let r = idct_1d(v);
        for col in 0..8 {
            out[row * 8 + col] = limit(descale(r[col], BITS + PASS1 + 3));
        }
    }
}

/// A component's samples spread to the image's size, as libjpeg spreads them (the module's
/// notes).
fn upsample(
    samples: &[u8],
    c: &Component,
    h: usize,
    v: usize,
    width: usize,
    height: usize,
) -> Vec<u8> {
    let (w, rows) = (c.width, c.height);
    let at = |x: usize, y: usize| i32::from(samples[y * w + x]);
    let full_w = w * h;
    let mut full = vec![0u8; full_w * rows * v];
    if h == 2 && v <= 2 && w > 2 {
        for y in 0..rows {
            for half in 0..v {
                let out_row = y * v + half;
                let out = &mut full[out_row * full_w..(out_row + 1) * full_w];
                if v == 1 {
                    // 3/4 of the nearer sample and 1/4 of the further one.
                    out[0] = at(0, y) as u8;
                    out[1] = ((at(0, y) * 3 + at(1, y) + 2) >> 2) as u8;
                    for x in 1..w - 1 {
                        out[2 * x] = ((at(x, y) * 3 + at(x - 1, y) + 1) >> 2) as u8;
                        out[2 * x + 1] = ((at(x, y) * 3 + at(x + 1, y) + 2) >> 2) as u8;
                    }
                    out[2 * w - 2] = ((at(w - 1, y) * 3 + at(w - 2, y) + 1) >> 2) as u8;
                    out[2 * w - 1] = at(w - 1, y) as u8;
                } else {
                    // The same down the column first: the row above for the upper half, the
                    // row below for the lower, the first and last rows repeated past the edge.
                    let other = if half == 0 {
                        y.saturating_sub(1)
                    } else {
                        (y + 1).min(rows - 1)
                    };
                    let sum = |x: usize| at(x, y) * 3 + at(x, other);
                    out[0] = ((sum(0) * 4 + 8) >> 4) as u8;
                    out[1] = ((sum(0) * 3 + sum(1) + 7) >> 4) as u8;
                    for x in 1..w - 1 {
                        out[2 * x] = ((sum(x) * 3 + sum(x - 1) + 8) >> 4) as u8;
                        out[2 * x + 1] = ((sum(x) * 3 + sum(x + 1) + 7) >> 4) as u8;
                    }
                    out[2 * w - 2] = ((sum(w - 1) * 3 + sum(w - 2) + 8) >> 4) as u8;
                    out[2 * w - 1] = ((sum(w - 1) * 4 + 7) >> 4) as u8;
                }
            }
        }
    } else {
        // Each sample repeated.
        for y in 0..rows * v {
            for x in 0..full_w {
                full[y * full_w + x] = samples[(y / v) * w + x / h];
            }
        }
    }
    // The image's own size.
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        out.extend_from_slice(&full[y * full_w..y * full_w + width]);
    }
    out
}

/// YCbCr to RGB with libjpeg's factors: 1.402, 0.34414, 0.71414 and 1.772, times 2^16 and
/// rounded, with the green's two parts added before they are divided down.
fn ycbcr_to_rgb(planes: &[Vec<u8>], n: usize) -> Vec<u8> {
    let fix = |x: f64| (x * 65536.0 + 0.5) as i32;
    let half = 1 << 15;
    let cr_r: Vec<i32> = (0..256)
        .map(|i| (fix(1.40200) * (i - 128) + half) >> 16)
        .collect();
    let cb_b: Vec<i32> = (0..256)
        .map(|i| (fix(1.77200) * (i - 128) + half) >> 16)
        .collect();
    let cr_g: Vec<i32> = (0..256).map(|i| -fix(0.71414) * (i - 128)).collect();
    let cb_g: Vec<i32> = (0..256).map(|i| -fix(0.34414) * (i - 128) + half).collect();
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    let mut out = Vec::with_capacity(3 * n);
    let samples = planes[0].iter().zip(&planes[1]).zip(&planes[2]).take(n);
    for ((&y, &cb), &cr) in samples {
        let (y, cb, cr) = (i32::from(y), usize::from(cb), usize::from(cr));
        out.push(clamp(y + cr_r[cr]));
        out.push(clamp(y + ((cb_g[cb] + cr_g[cr]) >> 16)));
        out.push(clamp(y + cb_b[cb]));
    }
    out
}
