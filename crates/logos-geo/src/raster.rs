//! Rasters: a grid of cells over an envelope, with the gis extension's sampling, resampling and
//! convolution, and cell-by-cell algebra.
//!
//! Cells are numbered from the upper left, columns left to right and rows top to bottom, as
//! `gis:raster-value` numbers them. A cell with no data holds NaN.
//!
//! The sampling rules below were read off NetLogo 7.0.4's gis extension (`tests/gis/`). Its
//! interpolation gives no data when it needs a cell beyond the raster's edge, and it rounds the
//! position inside a cell: to single precision for bilinear, and down to 1/256 of a cell for
//! the bicubic methods.

use crate::{Crs, Envelope, Error, Result};

/// `gis:set-sampling-method`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SamplingMethod {
    #[default]
    NearestNeighbor,
    Bilinear,
    /// Cubic convolution with a = -0.5.
    Bicubic,
    /// Cubic convolution with a = -1.
    Bicubic2,
}

impl SamplingMethod {
    /// From the names `gis:set-sampling-method` takes, without regard to case.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "NEAREST_NEIGHBOR" => Some(Self::NearestNeighbor),
            "BILINEAR" => Some(Self::Bilinear),
            "BICUBIC" => Some(Self::Bicubic),
            "BICUBIC_2" => Some(Self::Bicubic2),
            _ => None,
        }
    }

    /// The name `gis:sampling-method-of` reports.
    pub fn name(self) -> &'static str {
        match self {
            Self::NearestNeighbor => "NEAREST_NEIGHBOR",
            Self::Bilinear => "BILINEAR",
            Self::Bicubic => "BICUBIC",
            Self::Bicubic2 => "BICUBIC_2",
        }
    }

    /// The first cell offset and the weights along one axis for a position `f` (0 to 1) past
    /// a cell.
    fn weights(self, f: f64) -> (i64, Vec<f64>) {
        match self {
            Self::NearestNeighbor => (0, vec![1.0]),
            Self::Bilinear => {
                let f = f as f32 as f64;
                (0, vec![1.0 - f, f])
            }
            Self::Bicubic | Self::Bicubic2 => {
                let a = if self == Self::Bicubic { -0.5 } else { -1.0 };
                let f = ((f as f32 as f64) * 256.0).floor() / 256.0;
                (-1, (-1..=2).map(|k| cubic(a, f - k as f64)).collect())
            }
        }
    }
}

/// A raster dataset.
#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    pub width: usize,
    pub height: usize,
    pub envelope: Envelope,
    /// Row by row from the top.
    pub values: Vec<f64>,
    pub crs: Option<Crs>,
    /// The method the patch and point operations use (`gis:set-sampling-method`).
    pub sampling_method: SamplingMethod,
}

impl Raster {
    /// A raster with every cell set to `value` (`gis:create-raster` fills with 0).
    pub fn filled(width: usize, height: usize, envelope: Envelope, value: f64) -> Result<Raster> {
        Raster::from_values(width, height, envelope, vec![value; width * height])
    }

    pub fn from_values(
        width: usize,
        height: usize,
        envelope: Envelope,
        values: Vec<f64>,
    ) -> Result<Raster> {
        if width == 0 || height == 0 {
            return Err(Error::Invalid("a raster needs at least one cell".into()));
        }
        if values.len() != width * height {
            return Err(Error::Invalid(format!(
                "{} values for a {width} by {height} raster",
                values.len()
            )));
        }
        if !(envelope.width() > 0.0 && envelope.height() > 0.0) {
            return Err(Error::Invalid(format!(
                "a raster's envelope must have area: {:?}",
                envelope.to_list()
            )));
        }
        Ok(Raster {
            width,
            height,
            envelope,
            values,
            crs: None,
            sampling_method: SamplingMethod::default(),
        })
    }

    /// `gis:raster-world-envelope`: the envelope that makes the patches of a world `width` by
    /// `height` patches match the cells from column `x` and row `y` (counted from the top) at
    /// the world's top left corner (the extension's arithmetic, from research into its source,
    /// the facts, no code).
    pub fn world_envelope(&self, x: i64, y: i64, width: i64, height: i64) -> Envelope {
        let (w, h) = (width - 1, height - 1);
        let top_row = self.height as i64 - y - 1;
        let (cw, ch) = (self.cell_width(), self.cell_height());
        let e = self.envelope;
        Envelope::new(
            e.min_x + cw * x as f64,
            e.min_x + cw * (x + w + 1) as f64,
            e.min_y + ch * (top_row - h) as f64,
            e.min_y + ch * (top_row + 1) as f64,
        )
    }

    pub fn cell_width(&self) -> f64 {
        self.envelope.width() / self.width as f64
    }

    pub fn cell_height(&self) -> f64 {
        self.envelope.height() / self.height as f64
    }

    /// `gis:raster-value`: `None` for a cell outside the raster.
    pub fn value(&self, col: i64, row: i64) -> Option<f64> {
        if col < 0 || row < 0 || col >= self.width as i64 || row >= self.height as i64 {
            return None;
        }
        Some(self.values[row as usize * self.width + col as usize])
    }

    /// `gis:set-raster-value`.
    pub fn set_value(&mut self, col: i64, row: i64, value: f64) -> Result<()> {
        if self.value(col, row).is_none() {
            return Err(Error::Invalid(format!(
                "cell ({col}, {row}) is outside the {} by {} raster",
                self.width, self.height
            )));
        }
        self.values[row as usize * self.width + col as usize] = value;
        Ok(())
    }

    /// `gis:minimum-of`, ignoring cells with no data.
    pub fn minimum(&self) -> Option<f64> {
        self.values
            .iter()
            .copied()
            .filter(|v| !v.is_nan())
            .reduce(f64::min)
    }

    /// `gis:maximum-of`.
    pub fn maximum(&self) -> Option<f64> {
        self.values
            .iter()
            .copied()
            .filter(|v| !v.is_nan())
            .reduce(f64::max)
    }

    /// `gis:raster-sample` at a GIS point. Each cell's sample sits at its lower left corner:
    /// nearest neighbor gives the cell whose lower left corner is the nearest one below and to
    /// the left, and the interpolating methods weigh the corners around the point. NaN outside
    /// the raster, when a weighted cell is beyond its edge, or when a weighted cell has no data.
    pub fn sample(&self, x: f64, y: f64, method: SamplingMethod) -> f64 {
        let u = (x - self.envelope.min_x) / self.cell_width();
        let up = (y - self.envelope.min_y) / self.cell_height();
        if !(u.is_finite() && up.is_finite()) {
            return f64::NAN;
        }
        let (col, from_bottom) = (u.floor() as i64, up.floor() as i64);
        let last_row = self.height as i64 - 1;
        // Rows counted up from the bottom, so the second index grows with y.
        let get = |c: i64, b: i64| self.value(c, last_row - b);
        interpolate(
            method,
            (col, u - col as f64),
            (from_bottom, up - from_bottom as f64),
            get,
        )
    }

    /// `gis:raster-sample` for a patch: the mean of every cell the area overlaps, whatever the
    /// sampling method. Cells with no data are left out; NaN if no cell with data is left.
    pub fn sample_area(&self, area: Envelope) -> f64 {
        let Some((cols, rows)) = self.cells_overlapping(area) else {
            return f64::NAN;
        };
        let mut sum = 0.0;
        let mut n = 0usize;
        // NetLogo adds the rows from the bottom up (the sums' last bits depend on it).
        for row in rows.rev() {
            for col in cols.clone() {
                let v = self.values[row * self.width + col];
                if !v.is_nan() {
                    sum += v;
                    n += 1;
                }
            }
        }
        if n == 0 { f64::NAN } else { sum / n as f64 }
    }

    /// The columns and rows of the cells that share some area with `area`.
    fn cells_overlapping(
        &self,
        area: Envelope,
    ) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
        let (cw, ch) = (self.cell_width(), self.cell_height());
        let clamp = |v: f64, n: usize| v.clamp(0.0, n as f64) as usize;
        let c0 = clamp(
            ((area.min_x - self.envelope.min_x) / cw).floor(),
            self.width,
        );
        let c1 = clamp(((area.max_x - self.envelope.min_x) / cw).ceil(), self.width);
        let r0 = clamp(
            ((self.envelope.max_y - area.max_y) / ch).floor(),
            self.height,
        );
        let r1 = clamp(
            ((self.envelope.max_y - area.min_y) / ch).ceil(),
            self.height,
        );
        (c0 < c1 && r0 < r1).then_some((c0..c1, r0..r1))
    }

    /// `gis:resample`: a new raster over `envelope` whose cells take the sample at their
    /// centers, with this raster's cell centers as the sample positions. The source is first
    /// cut to the cells that overlap `envelope`; a weighted cell outside that cut gives no data.
    pub fn resample(
        &self,
        envelope: Envelope,
        width: usize,
        height: usize,
        method: SamplingMethod,
    ) -> Result<Raster> {
        let mut out = Raster::filled(width, height, envelope, f64::NAN)?;
        out.crs = self.crs.clone();
        out.sampling_method = self.sampling_method;
        let Some((cols, rows)) = self.cells_overlapping(envelope) else {
            return Ok(out);
        };
        let get = |c: i64, r: i64| {
            let inside =
                c >= 0 && r >= 0 && cols.contains(&(c as usize)) && rows.contains(&(r as usize));
            if inside { self.value(c, r) } else { None }
        };
        let (cw, ch) = (out.cell_width(), out.cell_height());
        for row in 0..height {
            let y = envelope.max_y - (row as f64 + 0.5) * ch;
            for col in 0..width {
                let x = envelope.min_x + (col as f64 + 0.5) * cw;
                let u = (x - self.envelope.min_x) / self.cell_width();
                let v = (self.envelope.max_y - y) / self.cell_height();
                let value = if method == SamplingMethod::NearestNeighbor {
                    get(u.floor() as i64, v.floor() as i64).unwrap_or(f64::NAN)
                } else {
                    // Positions between cell centers.
                    let (u, v) = (u - 0.5, v - 0.5);
                    let (c0, r0) = (u.floor() as i64, v.floor() as i64);
                    interpolate(method, (c0, u - c0 as f64), (r0, v - r0 as f64), get)
                };
                out.values[row * width + col] = value;
            }
        }
        Ok(out)
    }

    /// `gis:convolve`: the kernel is given row by row and its key element sits on the cell.
    /// Kernel rows run down the raster's rows and kernel columns run right to left across its
    /// columns. A cell whose kernel reaches past the raster's edge, or that uses a cell with no
    /// data, has no data.
    ///
    /// NetLogo 7.0.4 computes two ways, told apart only by what they produce (recorded in
    /// `tests/gis/convolve-recorded.txt` and by the rasters of `GIS Gradient Example`):
    ///
    /// - A kernel of one row or one column, or one that is not a product of a column and a row
    ///   (rank 1), adds 0.5 to each sum: `[1]` on 7.25 gives 7.75 and a kernel of zeros gives
    ///   0.5. The sums start at 0.5 and run from the smallest raster column up (the kernel's
    ///   columns last to first), as NetLogo's do to the last bit.
    /// - A kernel that is such a product, with both sizes above one (the two gradient kernels of
    ///   `GIS Gradient Example` are), adds nothing and is applied in two passes, a row factor
    ///   across the columns and then a column factor down the rows, each sum running from the
    ///   smallest column or row up. The factors are derived in [`separable_factors`].
    pub fn convolve(
        &self,
        kernel_rows: usize,
        kernel_cols: usize,
        kernel: &[f64],
        key_col: usize,
        key_row: usize,
    ) -> Result<Raster> {
        if kernel.len() != kernel_rows * kernel_cols {
            return Err(Error::Invalid(format!(
                "a {kernel_rows} by {kernel_cols} kernel needs {} values, not {}",
                kernel_rows * kernel_cols,
                kernel.len()
            )));
        }
        if key_col >= kernel_cols || key_row >= kernel_rows {
            return Err(Error::Invalid(format!(
                "the key element ({key_col}, {key_row}) is outside the kernel"
            )));
        }
        if let Some((row_factor, col_factor)) = separable_factors(kernel, kernel_rows, kernel_cols)
        {
            return Ok(self.convolve_separable(&row_factor, &col_factor, key_col, key_row));
        }
        let mut out = self.clone();
        for row in 0..self.height as i64 {
            for col in 0..self.width as i64 {
                let mut sum = 0.5;
                'kernel: for i in 0..kernel_rows {
                    for j in (0..kernel_cols).rev() {
                        let c = col - (j as i64 - key_col as i64);
                        let r = row + (i as i64 - key_row as i64);
                        match self.value(c, r) {
                            Some(v) => sum += kernel[i * kernel_cols + j] * v,
                            None => {
                                sum = f64::NAN;
                                break 'kernel;
                            }
                        }
                    }
                }
                out.values[row as usize * self.width + col as usize] = sum;
            }
        }
        Ok(out)
    }

    /// The two passes of [`Raster::convolve`] for a kernel that is a column times a row. The
    /// row factor runs across the columns (the kernel's columns right to left, so the sum goes
    /// from the smallest column up), then the column factor down the rows of that result. A cell
    /// whose window reaches past the edge has no data. Each sum starts with its first term, not
    /// with zero, so a sum of negative zeros stays negative.
    fn convolve_separable(
        &self,
        row_factor: &[f64],
        col_factor: &[f64],
        key_col: usize,
        key_row: usize,
    ) -> Raster {
        let (w, h) = (self.width, self.height);
        let mut across = vec![f64::NAN; w * h];
        for row in 0..h {
            for col in 0..w {
                // Kernel column j reads raster column col - (j - key_col).
                let first = col as i64 - (row_factor.len() as i64 - 1 - key_col as i64);
                let last = col as i64 + key_col as i64;
                if first < 0 || last >= w as i64 {
                    continue;
                }
                let mut sum = 0.0;
                for (n, c) in (first..=last).enumerate() {
                    let j = (key_col as i64 + col as i64 - c) as usize;
                    let term = row_factor[j] * self.values[row * w + c as usize];
                    sum = if n == 0 { term } else { sum + term };
                }
                across[row * w + col] = sum;
            }
        }
        let mut out = self.clone();
        for row in 0..h {
            for col in 0..w {
                let first = row as i64 - key_row as i64;
                let last = first + col_factor.len() as i64 - 1;
                if first < 0 || last >= h as i64 {
                    out.values[row * w + col] = f64::NAN;
                    continue;
                }
                let mut sum = 0.0;
                for (i, r) in (first..=last).enumerate() {
                    let term = col_factor[i] * across[r as usize * w + col];
                    sum = if i == 0 { term } else { sum + term };
                }
                out.values[row * w + col] = sum;
            }
        }
        out
    }

    /// A raster with `f` applied to every cell.
    pub fn map(&self, f: impl Fn(f64) -> f64) -> Raster {
        let mut out = self.clone();
        out.values.iter_mut().for_each(|v| *v = f(*v));
        out
    }

    /// Cell-by-cell combination of two rasters on the same grid (same size and envelope).
    pub fn zip_with(&self, other: &Raster, f: impl Fn(f64, f64) -> f64) -> Result<Raster> {
        if self.width != other.width
            || self.height != other.height
            || self.envelope != other.envelope
        {
            return Err(Error::Invalid(
                "the rasters aren't on the same grid; resample one first".into(),
            ));
        }
        let mut out = self.clone();
        for (v, w) in out.values.iter_mut().zip(&other.values) {
            *v = f(*v, *w);
        }
        Ok(out)
    }
}

/// Weighs the cells around a position: `(index, fraction past it)` on each axis, and `get` for
/// a cell's value (`None` beyond what may be used). A cell with weight 0 isn't asked for.
fn interpolate(
    method: SamplingMethod,
    (c0, fu): (i64, f64),
    (r0, fv): (i64, f64),
    get: impl Fn(i64, i64) -> Option<f64>,
) -> f64 {
    if method == SamplingMethod::Bilinear {
        // NetLogo 7.0.4 interpolates along the columns of the two rows and then between them,
        // each as `a + (b - a) * f` (every point of GIS Gradient Example's 6561 turtles matches
        // to the last bit; the weighted sum of the cells did not). The fractions are single
        // precision. A cell is only needed where its weight is not zero.
        let (fu, fv) = (f64::from(fu as f32), f64::from(fv as f32));
        let lower_left = match get(c0, r0) {
            Some(v) => v,
            None => return f64::NAN,
        };
        let right = if fu == 0.0 {
            lower_left
        } else {
            match get(c0 + 1, r0) {
                Some(v) => v,
                None => return f64::NAN,
            }
        };
        let (above, above_right) = if fv == 0.0 {
            (lower_left, right)
        } else {
            let above = match get(c0, r0 + 1) {
                Some(v) => v,
                None => return f64::NAN,
            };
            let above_right = if fu == 0.0 {
                above
            } else {
                match get(c0 + 1, r0 + 1) {
                    Some(v) => v,
                    None => return f64::NAN,
                }
            };
            (above, above_right)
        };
        let bottom = lower_left + (right - lower_left) * fu;
        let top = above + (above_right - above) * fu;
        return bottom + (top - bottom) * fv;
    }
    let (ou, wu) = method.weights(fu);
    let (ov, wv) = method.weights(fv);
    let mut sum = 0.0;
    for (j, wr) in wv.iter().enumerate() {
        for (i, wc) in wu.iter().enumerate() {
            let w = wr * wc;
            if w == 0.0 {
                continue;
            }
            match get(c0 + ou + i as i64, r0 + ov + j as i64) {
                Some(v) => sum += w * v,
                None => return f64::NAN,
            }
        }
    }
    sum
}

/// The cubic convolution kernel with parameter `a`.
fn cubic(a: f64, t: f64) -> f64 {
    let t = t.abs();
    if t <= 1.0 {
        (a + 2.0) * t * t * t - (a + 3.0) * t * t + 1.0
    } else if t < 2.0 {
        a * t * t * t - 5.0 * a * t * t + 8.0 * a * t - 4.0 * a
    } else {
        0.0
    }
}

/// The row and column factors NetLogo 7.0.4 applies to a convolution kernel that is the product
/// of a column and a row (rank 1) with more than one row and more than one column, or `None`
/// for any other kernel.
///
/// The factors are the kernel's first nonzero column (`col`) and its first nonzero row divided
/// by their shared element (`row`). One factor is then scaled to sum to one, each element
/// computed in single precision as `x * (1 / sum)`, and the other is multiplied by that sum. The
/// column is the one scaled unless its sum is zero (then the row, unless that sums to zero too,
/// when both stay as they are), except for a kernel whose elements are all equal, which scales
/// the row when that element is at most 1 in size and the column otherwise. This reproduces
/// every probe recorded from NetLogo (3 by 3, 3 by 5 and 5 by 5 gradients, Sobel, Gaussian,
/// box and one-sided kernels, and the 2 by 2 box); kernels whose elements are not exact in
/// binary (a 3 by 3 box of 0.1111111s) and some with large uneven ratios (a column of 1 2 3
/// times a row of 5 3 1) differ from NetLogo in the last bits, and no simple rule for them is
/// known. Its choice of row or column for other kernels is likewise only what the probes showed.
fn separable_factors(kernel: &[f64], rows: usize, cols: usize) -> Option<(Vec<f64>, Vec<f64>)> {
    if rows < 2 || cols < 2 {
        return None;
    }
    let first = kernel.iter().position(|v| *v != 0.0)?;
    let (pivot_row, pivot_col) = (first / cols, first % cols);
    let pivot = kernel[first];
    let col: Vec<f64> = (0..rows).map(|i| kernel[i * cols + pivot_col]).collect();
    let row: Vec<f64> = (0..cols)
        .map(|j| kernel[pivot_row * cols + j] / pivot)
        .collect();
    let biggest = kernel.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    for i in 0..rows {
        for j in 0..cols {
            if (kernel[i * cols + j] - col[i] * row[j]).abs() > biggest * 1e-9 {
                return None;
            }
        }
    }
    let sum = |v: &[f64]| v.iter().copied().reduce(|a, b| a + b).unwrap_or(0.0);
    let (col_sum, row_sum) = (sum(&col), sum(&row));
    let constant = kernel.iter().all(|v| *v == pivot);
    let scale_row = if constant {
        pivot.abs() <= 1.0
    } else {
        col_sum == 0.0
    };
    let normalize = |v: &[f64], s: f64| -> Vec<f64> {
        v.iter()
            .map(|x| f64::from((x * (1.0 / s)) as f32))
            .collect()
    };
    if scale_row && row_sum != 0.0 {
        let scaled = col.iter().map(|x| x * row_sum).collect();
        Some((normalize(&row, row_sum), scaled))
    } else if !scale_row && col_sum != 0.0 {
        let scaled = row.iter().map(|x| x * col_sum).collect();
        Some((scaled, normalize(&col, col_sum)))
    } else {
        Some((row, col))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4 by 3 cells of size 10 over [0 40 0 30], value = 10 * row + col.
    fn grid() -> Raster {
        let values = (0..3)
            .flat_map(|r| (0..4).map(move |c| (10 * r + c) as f64))
            .collect();
        Raster::from_values(4, 3, Envelope::new(0.0, 40.0, 0.0, 30.0), values).unwrap()
    }

    const ALL: [SamplingMethod; 4] = [
        SamplingMethod::NearestNeighbor,
        SamplingMethod::Bilinear,
        SamplingMethod::Bicubic,
        SamplingMethod::Bicubic2,
    ];

    #[test]
    fn cells_count_from_the_upper_left() {
        let mut r = grid();
        assert_eq!(r.value(0, 0), Some(0.0));
        assert_eq!(r.value(3, 2), Some(23.0));
        assert_eq!(r.value(4, 0), None);
        r.set_value(1, 1, f64::NAN).unwrap();
        assert!(r.set_value(-1, 0, 1.0).is_err());
        assert_eq!((r.minimum(), r.maximum()), (Some(0.0), Some(23.0)));
    }

    #[test]
    fn point_samples_sit_at_lower_left_corners() {
        let r = grid();
        let nn = SamplingMethod::NearestNeighbor;
        // (19, 11) is in column 1 and the middle row.
        assert_eq!(r.sample(19.0, 11.0, nn), 11.0);
        // On a corner every method gives the cell above and to the right of it.
        for m in ALL {
            assert_eq!(r.sample(10.0, 10.0, m), 11.0, "{m:?}");
        }
        assert!(r.sample(-1.0, 11.0, nn).is_nan());
        assert!(r.sample(10.0, 30.0, nn).is_nan());
        // Between the corners of cells 11, 12 (bottom) and 1, 2 (top).
        assert_eq!(r.sample(15.0, 15.0, SamplingMethod::Bilinear), 6.5);
        // Needs column 4, past the edge.
        assert!(r.sample(35.0, 15.0, SamplingMethod::Bilinear).is_nan());
        let mut holes = grid();
        holes.set_value(2, 1, f64::NAN).unwrap();
        assert!(holes.sample(15.0, 15.0, SamplingMethod::Bilinear).is_nan());
        assert_eq!(holes.sample(10.0, 10.0, SamplingMethod::Bilinear), 11.0);

        // Cubic convolution with a = -0.5 reproduces a ramp; 0.25 is a whole number of 256ths.
        let ramp = Raster::from_values(
            8,
            4,
            Envelope::new(0.0, 8.0, 0.0, 4.0),
            (0..32).map(|i| (i % 8) as f64).collect(),
        )
        .unwrap();
        let v = ramp.sample(4.25, 1.5, SamplingMethod::Bicubic);
        assert!((v - 4.25).abs() < 1e-12, "{v}");
        // The position is rounded down to 1/256 of a cell.
        let v = ramp.sample(4.0 + 1.0 / 512.0, 1.5, SamplingMethod::Bicubic);
        assert!((v - 4.0).abs() < 1e-12, "{v}");
        assert_eq!(
            SamplingMethod::from_name("bicubic_2"),
            Some(SamplingMethod::Bicubic2)
        );
        assert_eq!(SamplingMethod::Bilinear.name(), "BILINEAR");
    }

    #[test]
    fn area_samples_average_the_cells_overlapped() {
        let r = grid();
        assert_eq!(r.sample_area(Envelope::new(10.0, 30.0, 10.0, 30.0)), 6.5);
        assert_eq!(r.sample_area(Envelope::new(11.0, 12.0, 11.0, 12.0)), 11.0);
        // Touching a cell's edge isn't overlapping it.
        assert_eq!(r.sample_area(Envelope::new(10.0, 20.0, 10.0, 20.0)), 11.0);
        assert!(r.sample_area(Envelope::new(50.0, 60.0, 0.0, 1.0)).is_nan());
    }

    #[test]
    fn resample_uses_cell_centers_within_the_cut() {
        let r = grid();
        for m in ALL {
            let same = r.resample(r.envelope, 4, 3, m).unwrap();
            assert_eq!(same.values, r.values, "{m:?}");
        }
        let half = r
            .resample(r.envelope, 2, 1, SamplingMethod::Bilinear)
            .unwrap();
        // Centers (10, 15) and (30, 15): between columns 0 and 1, and 2 and 3, on row 1.
        assert_eq!(half.values, vec![10.5, 12.5]);
        // At x = 20 bicubic needs columns 0 to 3; cut to [10 30] only 1 and 2 are left.
        let whole = r.resample(
            Envelope::new(0.0, 40.0, 0.0, 30.0),
            1,
            3,
            SamplingMethod::Bicubic,
        );
        assert!(!whole.unwrap().values[1].is_nan());
        let cut = r
            .resample(
                Envelope::new(10.0, 30.0, 0.0, 30.0),
                1,
                3,
                SamplingMethod::Bicubic,
            )
            .unwrap();
        assert!(cut.values[1].is_nan());
        let cut = r
            .resample(
                Envelope::new(10.0, 30.0, 0.0, 30.0),
                1,
                3,
                SamplingMethod::Bilinear,
            )
            .unwrap();
        assert_eq!(cut.values[1], 11.5);
    }

    #[test]
    fn convolution_and_algebra() {
        let r = grid();
        // Kernel columns run right to left: the left neighbor minus the cell, plus 0.5.
        let d = r.convolve(1, 2, &[-1.0, 1.0], 0, 0).unwrap();
        assert!(d.value(0, 0).unwrap().is_nan());
        assert_eq!(d.value(1, 0), Some(-0.5));
        // Kernel rows run down: rows [3 2 1], [6 5 4], [9 8 7] over the cell's neighbors.
        let k = r
            .convolve(3, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0], 1, 1)
            .unwrap();
        assert_eq!(k.value(1, 1), Some(669.5));
        assert!(k.value(0, 1).unwrap().is_nan());
        assert!(r.convolve(2, 2, &[1.0; 3], 0, 0).is_err());

        let doubled = r.map(|v| v * 2.0);
        let sum = r.zip_with(&doubled, |a, b| a + b).unwrap();
        assert_eq!(sum.value(3, 2), Some(69.0));
        let other = Raster::filled(2, 2, r.envelope, 0.0).unwrap();
        assert!(r.zip_with(&other, |a, _| a).is_err());
    }
}
