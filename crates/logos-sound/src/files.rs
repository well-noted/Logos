//! Sound files, the kinds Java's sound system plays for the `sound` extension: WAV, AIFF (and
//! AIFF-C) and AU, of linear samples (8 to 32 bits, or floating point) or of mu-law or A-law
//! (ITU-T G.711), read from the formats' published layouts.

use std::path::Path;
use std::time::Duration;

/// A sound: its frames, left and right samples from -1 to 1 (a mono sound's the same on both
/// sides), at its own rate.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub rate: u32,
    pub frames: Vec<[f32; 2]>,
}

impl Clip {
    /// How long it plays.
    pub fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.frames.len() as f64 / f64::from(self.rate))
    }
}

/// The sound in the file at `path`.
pub fn read_clip(path: &Path) -> Result<Clip, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    decode(&bytes)
}

/// The sound in a file's bytes.
pub(crate) fn decode(bytes: &[u8]) -> Result<Clip, String> {
    let kind = |at: std::ops::Range<usize>| bytes.get(at).unwrap_or_default();
    if kind(0..4) == b"RIFF" && kind(8..12) == b"WAVE" {
        wav(bytes)
    } else if kind(0..4) == b"FORM" && matches!(kind(8..12), b"AIFF" | b"AIFC") {
        aiff(bytes)
    } else if kind(0..4) == b".snd" {
        au(bytes)
    } else {
        Err("not a WAV, AIFF or AU file".into())
    }
}

/// How a sample is written.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Encoding {
    /// 8 bits from 0, its middle 128.
    Unsigned8,
    /// Two's complement of `bytes` bytes, most significant first when `big`.
    Signed {
        bytes: usize,
        big: bool,
    },
    /// IEEE floating point of 4 or 8 bytes.
    Float {
        bytes: usize,
        big: bool,
    },
    MuLaw,
    ALaw,
}

impl Encoding {
    fn size(self) -> usize {
        match self {
            Encoding::Unsigned8 | Encoding::MuLaw | Encoding::ALaw => 1,
            Encoding::Signed { bytes, .. } | Encoding::Float { bytes, .. } => bytes,
        }
    }

    fn read(self, b: &[u8]) -> f32 {
        match self {
            Encoding::Unsigned8 => (f32::from(b[0]) - 128.0) / 128.0,
            Encoding::Signed { bytes, big } => {
                let mut value: u32 = 0;
                for i in 0..bytes {
                    let byte = if big { b[i] } else { b[bytes - 1 - i] };
                    value = (value << 8) | u32::from(byte);
                }
                let shifted = (value << (32 - 8 * bytes)) as i32;
                shifted as f32 / 2_147_483_648.0
            }
            Encoding::Float { bytes: 4, big } => {
                let raw = [b[0], b[1], b[2], b[3]];
                let value = if big {
                    f32::from_be_bytes(raw)
                } else {
                    f32::from_le_bytes(raw)
                };
                if value.is_finite() { value } else { 0.0 }
            }
            Encoding::Float { big, .. } => {
                let raw = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
                let value = if big {
                    f64::from_be_bytes(raw)
                } else {
                    f64::from_le_bytes(raw)
                };
                if value.is_finite() { value as f32 } else { 0.0 }
            }
            Encoding::MuLaw => mu_law(b[0]),
            Encoding::ALaw => a_law(b[0]),
        }
    }
}

/// A mu-law sample (G.711) as linear.
fn mu_law(byte: u8) -> f32 {
    let u = !byte;
    let magnitude = (((i32::from(u & 0x0F)) << 3) + 0x84) << ((u >> 4) & 0x07);
    let value = if u & 0x80 != 0 {
        0x84 - magnitude
    } else {
        magnitude - 0x84
    };
    value as f32 / 32768.0
}

/// An A-law sample (G.711) as linear.
fn a_law(byte: u8) -> f32 {
    let a = byte ^ 0x55;
    let mantissa = i32::from(a & 0x0F) << 4;
    let magnitude = match (a >> 4) & 0x07 {
        0 => mantissa + 8,
        segment => (mantissa + 0x108) << (segment - 1),
    };
    let value = if a & 0x80 != 0 { magnitude } else { -magnitude };
    value as f32 / 32768.0
}

/// The frames of `channels` channels in `data`; past two channels, the first two.
fn frames(data: &[u8], encoding: Encoding, channels: usize) -> Result<Vec<[f32; 2]>, String> {
    let size = encoding.size();
    if channels == 0 || channels > 64 {
        return Err(format!("{channels} channels"));
    }
    Ok(data
        .chunks_exact(size * channels)
        .map(|f| {
            let left = encoding.read(&f[..size]);
            let right = if channels > 1 {
                encoding.read(&f[size..2 * size])
            } else {
                left
            };
            [left, right]
        })
        .collect())
}

fn u16_at(b: &[u8], at: usize, big: bool) -> Option<u16> {
    let raw = [*b.get(at)?, *b.get(at + 1)?];
    Some(if big {
        u16::from_be_bytes(raw)
    } else {
        u16::from_le_bytes(raw)
    })
}

fn u32_at(b: &[u8], at: usize, big: bool) -> Option<u32> {
    let raw = [
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ];
    Some(if big {
        u32::from_be_bytes(raw)
    } else {
        u32::from_le_bytes(raw)
    })
}

/// The chunks of a RIFF or IFF file from `at`: each one's name and contents (cut at the
/// file's end), each padded to an even length.
fn chunks(bytes: &[u8], mut at: usize, big: bool) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    while let Some(size) = u32_at(bytes, at + 4, big) {
        let start = at + 8;
        let end = start.saturating_add(size as usize).min(bytes.len());
        out.push((&bytes[at..at + 4], &bytes[start..end]));
        at = end + (size as usize & 1);
    }
    out
}

fn wav(bytes: &[u8]) -> Result<Clip, String> {
    let mut format = None;
    let mut data = None;
    for (name, body) in chunks(bytes, 12, false) {
        match name {
            b"fmt " => format = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
    }
    let (Some(format), Some(data)) = (format, data) else {
        return Err("a WAV file without its format or its data".into());
    };
    let field = |at| u16_at(format, at, false).ok_or("a short WAV format");
    let mut tag = field(0)?;
    let channels = usize::from(field(2)?);
    let rate = u32_at(format, 4, false).ok_or("a short WAV format")?;
    let align = usize::from(field(12)?);
    let bits = field(14)?;
    if tag == 0xFFFE {
        tag = field(24)?;
    }
    let size = align.checked_div(channels).unwrap_or(0);
    let encoding = match (tag, size) {
        (1, 1) => Encoding::Unsigned8,
        (1, 2..=4) => Encoding::Signed {
            bytes: size,
            big: false,
        },
        (3, 4 | 8) => Encoding::Float {
            bytes: size,
            big: false,
        },
        (6, 1) => Encoding::ALaw,
        (7, 1) => Encoding::MuLaw,
        _ => return Err(format!("a WAV file of format {tag} with {bits} bits")),
    };
    clip(rate, frames(data, encoding, channels)?)
}

/// An 80-bit IEEE extended number, as AIFF gives its rate.
fn extended(b: &[u8]) -> f64 {
    let exponent = i32::from(u16::from_be_bytes([b[0] & 0x7F, b[1]]));
    let mantissa = u64::from_be_bytes([b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9]]);
    let value = if exponent == 0 && mantissa == 0 {
        0.0
    } else {
        mantissa as f64 * 2f64.powi(exponent - 16383 - 63)
    };
    if b[0] & 0x80 != 0 { -value } else { value }
}

fn aiff(bytes: &[u8]) -> Result<Clip, String> {
    let compressed = &bytes[8..12] == b"AIFC";
    let mut common = None;
    let mut sound = None;
    for (name, body) in chunks(bytes, 12, true) {
        match name {
            b"COMM" => common = Some(body),
            b"SSND" => sound = Some(body),
            _ => {}
        }
    }
    let (Some(common), Some(sound)) = (common, sound) else {
        return Err("an AIFF file without its description or its sound".into());
    };
    if common.len() < 18 || sound.len() < 8 {
        return Err("a short AIFF file".into());
    }
    let channels = usize::from(u16::from_be_bytes([common[0], common[1]]));
    let bits = u16::from_be_bytes([common[6], common[7]]);
    let rate = extended(&common[8..18]);
    let bytes_each = usize::from(bits.div_ceil(8));
    let kind: &[u8] = if compressed {
        common.get(18..22).ok_or("a short AIFF-C description")?
    } else {
        b"NONE"
    };
    let encoding = match kind {
        b"NONE" | b"twos" if (1..=4).contains(&bytes_each) => Encoding::Signed {
            bytes: bytes_each,
            big: true,
        },
        b"sowt" if (1..=4).contains(&bytes_each) => Encoding::Signed {
            bytes: bytes_each,
            big: false,
        },
        b"raw " => Encoding::Unsigned8,
        b"fl32" | b"FL32" => Encoding::Float {
            bytes: 4,
            big: true,
        },
        b"fl64" | b"FL64" => Encoding::Float {
            bytes: 8,
            big: true,
        },
        b"ulaw" | b"ULAW" => Encoding::MuLaw,
        b"alaw" | b"ALAW" => Encoding::ALaw,
        _ => {
            return Err(format!(
                "an AIFF file compressed as {}",
                String::from_utf8_lossy(kind)
            ));
        }
    };
    let offset = u32::from_be_bytes([sound[0], sound[1], sound[2], sound[3]]) as usize;
    let data = sound.get(8 + offset..).unwrap_or_default();
    if !(1.0..=1e6).contains(&rate) {
        return Err(format!("a rate of {rate}"));
    }
    clip(rate.round() as u32, frames(data, encoding, channels)?)
}

fn au(bytes: &[u8]) -> Result<Clip, String> {
    let field = |at| u32_at(bytes, at, true).ok_or("a short AU header");
    let offset = field(4)? as usize;
    let size = field(8)?;
    let encoding = match field(12)? {
        1 => Encoding::MuLaw,
        2 => Encoding::Signed {
            bytes: 1,
            big: true,
        },
        3 => Encoding::Signed {
            bytes: 2,
            big: true,
        },
        4 => Encoding::Signed {
            bytes: 3,
            big: true,
        },
        5 => Encoding::Signed {
            bytes: 4,
            big: true,
        },
        6 => Encoding::Float {
            bytes: 4,
            big: true,
        },
        7 => Encoding::Float {
            bytes: 8,
            big: true,
        },
        27 => Encoding::ALaw,
        other => return Err(format!("an AU file of encoding {other}")),
    };
    let rate = field(16)?;
    let channels = field(20)? as usize;
    let data = bytes.get(offset..).unwrap_or_default();
    let data = if size == u32::MAX {
        data
    } else {
        &data[..data.len().min(size as usize)]
    };
    clip(rate, frames(data, encoding, channels)?)
}

fn clip(rate: u32, frames: Vec<[f32; 2]>) -> Result<Clip, String> {
    if rate == 0 {
        return Err("a rate of 0".into());
    }
    Ok(Clip { rate, frames })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV file's bytes: its format tag, channels, rate, bytes a sample, and data.
    fn wav_bytes(tag: u16, channels: u16, rate: u32, size: u16, data: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * u32::from(channels * size)).to_le_bytes());
        b.extend_from_slice(&(channels * size).to_le_bytes());
        b.extend_from_slice(&(size * 8).to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(data);
        b
    }

    #[test]
    fn wav_files_of_each_kind() {
        let clip = decode(&wav_bytes(1, 1, 8000, 2, &[0x00, 0x40, 0x00, 0xC0])).unwrap();
        assert_eq!(clip.rate, 8000);
        assert_eq!(clip.frames, vec![[0.5, 0.5], [-0.5, -0.5]]);
        let clip = decode(&wav_bytes(1, 2, 22050, 1, &[255, 0, 128, 128])).unwrap();
        assert_eq!(clip.frames, vec![[127.0 / 128.0, -1.0], [0.0, 0.0]]);
        let clip = decode(&wav_bytes(1, 1, 44100, 3, &[0, 0, 0x80])).unwrap();
        assert_eq!(clip.frames, vec![[-1.0, -1.0]]);
        let clip = decode(&wav_bytes(3, 1, 48000, 4, &0.25f32.to_le_bytes())).unwrap();
        assert_eq!(clip.frames, vec![[0.25, 0.25]]);
        assert_eq!(clip.duration(), Duration::from_secs_f64(1.0 / 48000.0));
        let clip = decode(&wav_bytes(7, 1, 8000, 1, &[0xFF, 0x80, 0x00])).unwrap();
        assert_eq!(clip.frames[0][0], 0.0);
        assert!((clip.frames[1][0] - 32124.0 / 32768.0).abs() < 1e-6);
        assert!((clip.frames[2][0] + 32124.0 / 32768.0).abs() < 1e-6);
        let clip = decode(&wav_bytes(6, 1, 8000, 1, &[0xD5, 0x55])).unwrap();
        assert_eq!(clip.frames[0][0], 8.0 / 32768.0);
        assert_eq!(clip.frames[1][0], -8.0 / 32768.0);
        assert!(decode(&wav_bytes(2, 1, 8000, 1, &[0])).is_err());
        assert!(decode(b"RIFF\0\0\0\0WAVE").is_err());
        assert!(decode(b"not a sound").is_err());
    }

    #[test]
    fn aiff_and_au_files() {
        // 16-bit stereo AIFF at 44100 hertz.
        let mut b = Vec::new();
        b.extend_from_slice(b"FORM\0\0\0\0AIFFCOMM");
        b.extend_from_slice(&18u32.to_be_bytes());
        b.extend_from_slice(&2u16.to_be_bytes());
        b.extend_from_slice(&1u32.to_be_bytes());
        b.extend_from_slice(&16u16.to_be_bytes());
        b.extend_from_slice(&[0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
        b.extend_from_slice(b"SSND");
        b.extend_from_slice(&12u32.to_be_bytes());
        b.extend_from_slice(&[0; 8]);
        b.extend_from_slice(&[0x40, 0x00, 0xC0, 0x00]);
        let clip = decode(&b).unwrap();
        assert_eq!(clip.rate, 44100);
        assert_eq!(clip.frames, vec![[0.5, -0.5]]);
        // A mu-law AU file of unknown length at 8000 hertz.
        let mut b = Vec::new();
        b.extend_from_slice(b".snd");
        for field in [24u32, u32::MAX, 1, 8000, 1] {
            b.extend_from_slice(&field.to_be_bytes());
        }
        b.extend_from_slice(&[0xFF, 0xFF]);
        let clip = decode(&b).unwrap();
        assert_eq!((clip.rate, clip.frames.len()), (8000, 2));
    }
}
