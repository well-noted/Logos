//! NetLogo's colors as RGB.
//!
//! A color number from 0 up to 140 names one of 1400 colors, a tenth apart: fourteen hues, each
//! from near black (`x0`) through the hue itself (`x5`) to near white (`x9.9`). `palette.bin`
//! holds their red, green and blue, three bytes each, as NetLogo 7.0.4's `extract-rgb` reports
//! them (recorded behavior; `crates/logos-native-bridge/tests/colors.rs` checks the table
//! against the recording and makes it again). Between two tenths a number takes the lower
//! one's color, and numbers outside 0 to 140 wrap, as the recording shows (15.37 is 15.3's
//! color).

static PALETTE: &[u8; 4200] = include_bytes!("palette.bin");

/// The RGB of a NetLogo color number.
pub fn rgb(color: f64) -> [u8; 3] {
    let c = color.rem_euclid(140.0);
    let i = ((c * 10.0) as usize).min(1399) * 3;
    [PALETTE[i], PALETTE[i + 1], PALETTE[i + 2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_colors_black_and_white() {
        assert_eq!(rgb(0.0), [0, 0, 0]);
        assert_eq!(rgb(9.9), [255, 255, 255]);
        assert_eq!(rgb(15.0), [215, 50, 41]);
        assert_eq!(rgb(15.37), rgb(15.3));
        assert_eq!(rgb(155.0), rgb(15.0));
        assert_eq!(rgb(-125.0), rgb(15.0));
    }
}
