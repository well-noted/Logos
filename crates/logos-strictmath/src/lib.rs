//! Java's `StrictMath` functions the engine needs. Java defines their results as those of
//! fdlibm 5.3, so NetLogo's numbers depend on fdlibm's exact steps, not only on the
//! mathematical function: a logarithm that is right to within one unit in the last place can
//! still differ from fdlibm's in that place. `log` follows fdlibm's published `e_log.c` and
//! `exp` its `e_exp.c`; `sin` and `cos` its `s_sin.c`, `s_cos.c`, `k_sin.c`, `k_cos.c` and
//! `e_rem_pio2.c`; `atan` and `atan2` its `s_atan.c` and `e_atan2.c`. `to_radians` and
//! `to_degrees` are Java 17's (a multiplication by a constant).
//!
//! The native engine (as its `strict` module) and `logos-landscape` both use this crate, so
//! the two can't differ; it needs nothing else.
//!
//! fdlibm's notice, which its license asks to be kept with its algorithms:
//!
//! Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//! Developed at SunSoft, a Sun Microsystems, Inc. business. Permission to use, copy, modify,
//! and distribute this software is freely granted, provided that this notice is preserved.

const LN2_HI: f64 = f64::from_bits(0x3fe6_2e42_fee0_0000);
const LN2_LO: f64 = f64::from_bits(0x3dea_39ef_3579_3c76);
const TWO54: f64 = f64::from_bits(0x4350_0000_0000_0000);
const ONE_THIRD: f64 = f64::from_bits(0x3fd5_5555_5555_5555);
const LG1: f64 = f64::from_bits(0x3fe5_5555_5555_5593);
const LG2: f64 = f64::from_bits(0x3fd9_9999_9997_fa04);
const LG3: f64 = f64::from_bits(0x3fd2_4924_9422_9359);
const LG4: f64 = f64::from_bits(0x3fcc_71c5_1d8e_78af);
const LG5: f64 = f64::from_bits(0x3fc7_4664_96cb_03de);
const LG6: f64 = f64::from_bits(0x3fc3_9a09_d078_c69f);
const LG7: f64 = f64::from_bits(0x3fc2_f112_df3e_5244);

#[path = "strict_funcs.rs"]
mod funcs;
#[path = "strict_pio2.rs"]
mod strict_pio2;
pub use funcs::{acos, asin, tan};

/// `StrictMath.pow`: fdlibm's `pow` with Java's two special cases, where C99 differs: a NaN
/// exponent gives NaN even when the base is 1, and a base of 1 or -1 with an infinite
/// exponent gives NaN.
pub fn pow(x: f64, y: f64) -> f64 {
    if y.is_nan() || (y.is_infinite() && x.abs() == 1.0) {
        return f64::NAN;
    }
    funcs::pow(x, y)
}

/// `StrictMath.log`, the natural logarithm, as fdlibm computes it. `x` is written as
/// `2^k * (1 + f)` with `1 + f` between `sqrt(2)/2` and `sqrt(2)`; `log(1 + f)` comes from a
/// polynomial in `s = f / (2 + f)`, and `k * ln 2` is added in two parts so no precision is
/// lost. The order of the additions is fdlibm's. `log(0)` is negative infinity, a negative
/// number gives NaN, and infinity and NaN give themselves.
pub fn log(x: f64) -> f64 {
    let mut x = x;
    let mut hx = (x.to_bits() >> 32) as i32;
    let lx = x.to_bits() as u32;
    let mut k: i32 = 0;
    if hx < 0x0010_0000 {
        if ((hx & 0x7fff_ffff) as u32 | lx) == 0 {
            return f64::NEG_INFINITY;
        }
        if hx < 0 {
            return f64::NAN;
        }
        // A subnormal number: scale it up into the normal range.
        k -= 54;
        x *= TWO54;
        hx = (x.to_bits() >> 32) as i32;
    }
    if hx >= 0x7ff0_0000 {
        return x + x;
    }
    k += (hx >> 20) - 1023;
    hx &= 0x000f_ffff;
    let i = (hx + 0x95f64) & 0x0010_0000;
    // Give x the exponent of 1 (or of 1/2 when its fraction is above sqrt(2) - 1).
    let high = (hx | (i ^ 0x3ff0_0000)) as u32;
    let x = f64::from_bits((u64::from(high) << 32) | (x.to_bits() & 0xffff_ffff));
    k += i >> 20;
    let f = x - 1.0;
    let dk = f64::from(k);
    if (0x000f_ffff & (2 + hx)) < 3 {
        // |f| < 2^-20
        if f == 0.0 {
            return if k == 0 {
                0.0
            } else {
                dk * LN2_HI + dk * LN2_LO
            };
        }
        let r = f * f * (0.5 - ONE_THIRD * f);
        return if k == 0 {
            f - r
        } else {
            dk * LN2_HI - ((r - dk * LN2_LO) - f)
        };
    }
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    let r = t2 + t1;
    if ((hx - 0x6147a) | (0x6b851 - hx)) > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 {
            f - (hfsq - s * (hfsq + r))
        } else {
            dk * LN2_HI - ((hfsq - (s * (hfsq + r) + dk * LN2_LO)) - f)
        }
    } else if k == 0 {
        f - s * (f - r)
    } else {
        dk * LN2_HI - ((s * (f - r) - dk * LN2_LO) - f)
    }
}

const INV_LN2: f64 = f64::from_bits(0x3ff7_1547_652b_82fe);
const EXP_OVER: f64 = f64::from_bits(0x4086_2e42_fefa_39ef);
const EXP_UNDER: f64 = f64::from_bits(0xc087_4910_d52d_3051);
const TWO_M1000: f64 = f64::from_bits(0x0170_0000_0000_0000);
const P1: f64 = f64::from_bits(0x3fc5_5555_5555_553e);
const P2: f64 = f64::from_bits(0xbf66_c16c_16be_bd93);
const P3: f64 = f64::from_bits(0x3f11_566a_af25_de2c);
const P4: f64 = f64::from_bits(0xbebb_bd41_c5d2_6bf1);
const P5: f64 = f64::from_bits(0x3e66_3769_72be_a4d0);

/// `StrictMath.exp`, as fdlibm's `e_exp.c` computes it. `x` is reduced to `r = x - k ln 2`
/// with `|r| <= ln 2 / 2` (`k ln 2` taken off in two parts); `exp(r)` comes from a rational
/// approximation in `r`, and `2^k` goes into the exponent. Above about 709.78 the result is
/// infinity and below about -745.13 it is 0.
pub fn exp(x: f64) -> f64 {
    let hx = high(x) as u32;
    let negative = hx >> 31 == 1;
    let hx = hx & 0x7fff_ffff;
    if hx >= 0x4086_2e42 {
        if hx >= 0x7ff0_0000 {
            if ((hx & 0x000f_ffff) | low(x)) != 0 {
                return x + x;
            }
            return if negative { 0.0 } else { x };
        }
        if x > EXP_OVER {
            return f64::INFINITY;
        }
        if x < EXP_UNDER {
            return 0.0;
        }
    }
    let (mut x, mut hi, mut lo, mut k) = (x, 0.0, 0.0, 0i32);
    if hx > 0x3fd6_2e42 {
        // |x| > ln 2 / 2
        if hx < 0x3ff0_a2b2 {
            // and |x| < 3 ln 2 / 2: k is 1 or -1
            (hi, lo, k) = if negative {
                (x + LN2_HI, -LN2_LO, -1)
            } else {
                (x - LN2_HI, LN2_LO, 1)
            };
        } else {
            k = (INV_LN2 * x + if negative { -0.5 } else { 0.5 }) as i32;
            let t = f64::from(k);
            hi = x - t * LN2_HI;
            lo = t * LN2_LO;
        }
        x = hi - lo;
    } else if hx < 0x3e30_0000 {
        // |x| < 2^-28
        return 1.0 + x;
    }
    let t = x * x;
    let c = x - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))));
    if k == 0 {
        return 1.0 - ((x * c) / (c - 2.0) - x);
    }
    let y = 1.0 - ((lo - (x * c) / (2.0 - c)) - hi);
    if k >= -1021 {
        with_high(y, (high(y) + (k << 20)) as u32)
    } else {
        with_high(y, (high(y) + ((k + 1000) << 20)) as u32) * TWO_M1000
    }
}

/// Java 17's `StrictMath.toRadians`: the angle times pi/180 rounded to a double.
pub fn to_radians(degrees: f64) -> f64 {
    degrees * 0.017_453_292_519_943_295
}

/// Java 17's `StrictMath.toDegrees`: the angle times 180/pi rounded to a double.
pub fn to_degrees(radians: f64) -> f64 {
    radians * 57.295_779_513_082_32
}

fn high(x: f64) -> i32 {
    (x.to_bits() >> 32) as i32
}

fn low(x: f64) -> u32 {
    x.to_bits() as u32
}

fn with_high(x: f64, hi: u32) -> f64 {
    f64::from_bits((u64::from(hi) << 32) | (x.to_bits() & 0xffff_ffff))
}

const S1: f64 = f64::from_bits(0xbfc5_5555_5555_5549);
const S2: f64 = f64::from_bits(0x3f81_1111_1110_f8a6);
const S3: f64 = f64::from_bits(0xbf2a_01a0_19c1_61d5);
const S4: f64 = f64::from_bits(0x3ec7_1de3_57b1_fe7d);
const S5: f64 = f64::from_bits(0xbe5a_e5e6_8a2b_9ceb);
const S6: f64 = f64::from_bits(0x3de5_d93a_5acf_d57c);

/// fdlibm's `__kernel_sin` on `[-pi/4, pi/4]`: `x + y` is the reduced argument, with `y`
/// the tail; `iy` is 0 when there is no tail.
fn kernel_sin(x: f64, y: f64, iy: i32) -> f64 {
    let ix = high(x) & 0x7fff_ffff;
    if ix < 0x3e40_0000 && x as i32 == 0 {
        // |x| < 2^-27
        return x;
    }
    let z = x * x;
    let v = z * x;
    let r = S2 + z * (S3 + z * (S4 + z * (S5 + z * S6)));
    if iy == 0 {
        x + v * (S1 + z * r)
    } else {
        x - ((z * (0.5 * y - v * r) - y) - v * S1)
    }
}

const C1: f64 = f64::from_bits(0x3fa5_5555_5555_554c);
const C2: f64 = f64::from_bits(0xbf56_c16c_16c1_5177);
const C3: f64 = f64::from_bits(0x3efa_01a0_19cb_1590);
const C4: f64 = f64::from_bits(0xbe92_7e4f_809c_52ad);
const C5: f64 = f64::from_bits(0x3e21_ee9e_bdb4_b1c4);
const C6: f64 = f64::from_bits(0xbda8_fae9_be88_38d4);

/// fdlibm 5.3's `__kernel_cos` on `[-pi/4, pi/4]`, with `y` the tail of the argument.
fn kernel_cos(x: f64, y: f64) -> f64 {
    let ix = high(x) & 0x7fff_ffff;
    if ix < 0x3e40_0000 && x as i32 == 0 {
        // |x| < 2^-27
        return 1.0;
    }
    let z = x * x;
    let r = z * (C1 + z * (C2 + z * (C3 + z * (C4 + z * (C5 + z * C6)))));
    if ix < 0x3fd3_3333 {
        // |x| < 0.3
        1.0 - (0.5 * z - (z * r - x * y))
    } else {
        let qx = if ix > 0x3fe9_0000 {
            // |x| > 0.78125
            0.28125
        } else {
            // |x| / 4, with the low word cleared.
            f64::from_bits(u64::from((ix - 0x0020_0000) as u32) << 32)
        };
        let hz = 0.5 * z - qx;
        let a = 1.0 - qx;
        a - (hz - (z * r - x * y))
    }
}

const INVPIO2: f64 = f64::from_bits(0x3fe4_5f30_6dc9_c883);
const PIO2_1: f64 = f64::from_bits(0x3ff9_21fb_5440_0000);
const PIO2_1T: f64 = f64::from_bits(0x3dd0_b461_1a62_6331);
const PIO2_2: f64 = f64::from_bits(0x3dd0_b461_1a60_0000);
const PIO2_2T: f64 = f64::from_bits(0x3ba3_198a_2e03_7073);
const PIO2_3: f64 = f64::from_bits(0x3ba3_198a_2e00_0000);
const PIO2_3T: f64 = f64::from_bits(0x397b_839a_2520_49c1);

/// The high words of n * pi/2 for n from 1 to 32.
const NPIO2_HW: [i32; 32] = [
    0x3ff9_21fb,
    0x4009_21fb,
    0x4012_d97c,
    0x4019_21fb,
    0x401f_6a7a,
    0x4022_d97c,
    0x4025_fdbb,
    0x4029_21fb,
    0x402c_463a,
    0x402f_6a7a,
    0x4031_475c,
    0x4032_d97c,
    0x4034_6b9c,
    0x4035_fdbb,
    0x4037_8fdb,
    0x4039_21fb,
    0x403a_b41b,
    0x403c_463a,
    0x403d_d85a,
    0x403f_6a7a,
    0x4040_7e4c,
    0x4041_475c,
    0x4042_106c,
    0x4042_d97c,
    0x4043_a28c,
    0x4044_6b9c,
    0x4045_34ac,
    0x4045_fdbb,
    0x4046_c6cb,
    0x4047_8fdb,
    0x4048_58eb,
    0x4049_21fb,
];

/// fdlibm's `__ieee754_rem_pio2` for a finite `x`: `x` is `n * pi/2 + y0 + y1`. Arguments
/// beyond 2^19 * pi/2 take fdlibm's long reduction, `__kernel_rem_pio2`.
fn rem_pio2(x: f64) -> (i32, f64, f64) {
    let hx = high(x);
    let ix = hx & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        return (0, x, 0.0);
    }
    if ix < 0x4002_d97c {
        // |x| < 3pi/4: n is 1 or -1.
        return if hx > 0 {
            let z = x - PIO2_1;
            if ix != 0x3ff9_21fb {
                let y0 = z - PIO2_1T;
                (1, y0, (z - y0) - PIO2_1T)
            } else {
                let z = z - PIO2_2;
                let y0 = z - PIO2_2T;
                (1, y0, (z - y0) - PIO2_2T)
            }
        } else {
            let z = x + PIO2_1;
            if ix != 0x3ff9_21fb {
                let y0 = z + PIO2_1T;
                (-1, y0, (z - y0) + PIO2_1T)
            } else {
                let z = z + PIO2_2;
                let y0 = z + PIO2_2T;
                (-1, y0, (z - y0) + PIO2_2T)
            }
        };
    }
    if ix > LARGE {
        return rem_pio2_large(x, hx, ix);
    }
    let t = x.abs();
    let n = (t * INVPIO2 + 0.5) as i32;
    let fn_ = f64::from(n);
    let mut r = t - fn_ * PIO2_1;
    let mut w = fn_ * PIO2_1T;
    let mut y0 = r - w;
    if n >= 32 || ix == NPIO2_HW[(n - 1) as usize] {
        // Possible cancellation: subtract the next 33 bits of pi/2, and the next if needed.
        let j = ix >> 20;
        let mut i = j - ((high(y0) >> 20) & 0x7ff);
        if i > 16 {
            let t = r;
            w = fn_ * PIO2_2;
            r = t - w;
            w = fn_ * PIO2_2T - ((t - r) - w);
            y0 = r - w;
            i = j - ((high(y0) >> 20) & 0x7ff);
            if i > 49 {
                let t = r;
                w = fn_ * PIO2_3;
                r = t - w;
                w = fn_ * PIO2_3T - ((t - r) - w);
                y0 = r - w;
            }
        }
    }
    let y1 = (r - y0) - w;
    if hx < 0 { (-n, -y0, -y1) } else { (n, y0, y1) }
}

/// Arguments beyond this size need the long reduction fdlibm does in `__kernel_rem_pio2`.
const LARGE: i32 = 0x4139_21fb;

/// The long reduction of `__ieee754_rem_pio2`, for finite `x` past [`LARGE`]: `hx` and `ix` are
/// its high word and that without the sign.
fn rem_pio2_large(x: f64, hx: i32, ix: i32) -> (i32, f64, f64) {
    // The mantissa as a number from 2^23 up, split into three pieces of 24 bits.
    let e0 = (ix >> 20) - 1046;
    let mut z = with_high(x, (ix - (e0 << 20)) as u32);
    let mut tx = [0.0_f64; 3];
    for t in tx.iter_mut().take(2) {
        *t = f64::from(z as i32);
        z = (z - *t) * 16_777_216.0;
    }
    tx[2] = z;
    let mut nx = 3;
    while tx[nx - 1] == 0.0 {
        nx -= 1;
    }
    let mut y = [0.0_f64; 2];
    let n = strict_pio2::rem_pio2_large(&tx[..nx], &mut y, e0, 2);
    if hx < 0 {
        (-n, -y[0], -y[1])
    } else {
        (n, y[0], y[1])
    }
}

/// `StrictMath.sin`, in radians.
pub fn sin(x: f64) -> f64 {
    let ix = high(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        return kernel_sin(x, 0.0, 0);
    }
    if ix >= 0x7ff0_0000 {
        // Infinity or NaN.
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => kernel_sin(y0, y1, 1),
        1 => kernel_cos(y0, y1),
        2 => -kernel_sin(y0, y1, 1),
        _ => -kernel_cos(y0, y1),
    }
}

/// `StrictMath.cos`, in radians.
pub fn cos(x: f64) -> f64 {
    let ix = high(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        return kernel_cos(x, 0.0);
    }
    if ix >= 0x7ff0_0000 {
        // Infinity or NaN.
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => kernel_cos(y0, y1),
        1 => -kernel_sin(y0, y1, 1),
        2 => -kernel_cos(y0, y1),
        _ => kernel_sin(y0, y1, 1),
    }
}

/// `(StrictMath.sin(x), StrictMath.cos(x))`: the same two values [`sin`] and [`cos`] give,
/// with the argument reduced once instead of twice. Each branch below is the one those
/// functions take, so every bit is the same.
pub fn sin_cos(x: f64) -> (f64, f64) {
    let ix = high(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        return (kernel_sin(x, 0.0, 0), kernel_cos(x, 0.0));
    }
    if ix >= 0x7ff0_0000 {
        return (f64::NAN, f64::NAN);
    }
    let (n, y0, y1) = rem_pio2(x);
    let (s, c) = (kernel_sin(y0, y1, 1), kernel_cos(y0, y1));
    match n & 3 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

const ATANHI: [f64; 4] = [
    f64::from_bits(0x3fdd_ac67_0561_bb4f),
    f64::from_bits(0x3fe9_21fb_5444_2d18),
    f64::from_bits(0x3fef_730b_d281_f69b),
    f64::from_bits(0x3ff9_21fb_5444_2d18),
];
const ATANLO: [f64; 4] = [
    f64::from_bits(0x3c7a_2b7f_222f_65e2),
    f64::from_bits(0x3c81_a626_3314_5c07),
    f64::from_bits(0x3c70_0788_7af0_cbbd),
    f64::from_bits(0x3c91_a626_3314_5c07),
];
const AT: [f64; 11] = [
    f64::from_bits(0x3fd5_5555_5555_550d),
    f64::from_bits(0xbfc9_9999_9998_ebc4),
    f64::from_bits(0x3fc2_4924_9200_83ff),
    f64::from_bits(0xbfbc_71c6_fe23_1671),
    f64::from_bits(0x3fb7_45cd_c54c_206e),
    f64::from_bits(0xbfb3_b0f2_af74_9a6d),
    f64::from_bits(0x3fb1_0d66_a0d0_3d51),
    f64::from_bits(0xbfad_de2d_52de_fd9a),
    f64::from_bits(0x3fa9_7b4b_2476_0deb),
    f64::from_bits(0xbfa2_b444_2c6a_6c2f),
    f64::from_bits(0x3f90_ad3a_e322_da11),
];

/// `StrictMath.atan`.
pub fn atan(x: f64) -> f64 {
    let hx = high(x);
    let ix = hx & 0x7fff_ffff;
    let mut x = x;
    let id: i32;
    if ix >= 0x4410_0000 {
        // |x| >= 2^66
        if ix > 0x7ff0_0000 || (ix == 0x7ff0_0000 && low(x) != 0) {
            return x + x;
        }
        return if hx > 0 {
            ATANHI[3] + ATANLO[3]
        } else {
            -ATANHI[3] - ATANLO[3]
        };
    }
    if ix < 0x3fdc_0000 {
        // |x| < 0.4375
        if ix < 0x3e20_0000 {
            // |x| < 2^-29
            return x;
        }
        id = -1;
    } else {
        x = x.abs();
        if ix < 0x3ff3_0000 {
            // |x| < 1.1875
            if ix < 0x3fe6_0000 {
                // 7/16 <= |x| < 11/16
                id = 0;
                x = (2.0 * x - 1.0) / (2.0 + x);
            } else {
                // 11/16 <= |x| < 19/16
                id = 1;
                x = (x - 1.0) / (x + 1.0);
            }
        } else if ix < 0x4003_8000 {
            // |x| < 2.4375
            id = 2;
            x = (x - 1.5) / (1.0 + 1.5 * x);
        } else {
            // 2.4375 <= |x| < 2^66
            id = 3;
            x = -1.0 / x;
        }
    }
    let z = x * x;
    let w = z * z;
    let s1 = z * (AT[0] + w * (AT[2] + w * (AT[4] + w * (AT[6] + w * (AT[8] + w * AT[10])))));
    let s2 = w * (AT[1] + w * (AT[3] + w * (AT[5] + w * (AT[7] + w * AT[9]))));
    if id < 0 {
        return x - x * (s1 + s2);
    }
    let id = id as usize;
    let z = ATANHI[id] - ((x * (s1 + s2) - ATANLO[id]) - x);
    if hx < 0 { -z } else { z }
}

const PI_O_4: f64 = f64::from_bits(0x3fe9_21fb_5444_2d18);
const PI_O_2: f64 = f64::from_bits(0x3ff9_21fb_5444_2d18);
const PI: f64 = f64::from_bits(0x4009_21fb_5444_2d18);
const PI_LO: f64 = f64::from_bits(0x3ca1_a626_3314_5c07);

/// `StrictMath.atan2(y, x)`: the angle of the point `(x, y)` from the positive x axis, from
/// -pi to pi.
pub fn atan2(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    let (hx, lx) = (high(x), low(x));
    let (hy, ly) = (high(y), low(y));
    let ix = hx & 0x7fff_ffff;
    let iy = hy & 0x7fff_ffff;
    if x == 1.0 {
        return atan(y);
    }
    // 2 * sign of x + sign of y.
    let m = ((hy >> 31) & 1) | ((hx >> 30) & 2);
    if (iy as u32 | ly) == 0 {
        return match m {
            0 | 1 => y,
            2 => PI,
            _ => -PI,
        };
    }
    if (ix as u32 | lx) == 0 {
        return if hy < 0 { -PI_O_2 } else { PI_O_2 };
    }
    if ix == 0x7ff0_0000 {
        return if iy == 0x7ff0_0000 {
            match m {
                0 => PI_O_4,
                1 => -PI_O_4,
                2 => 3.0 * PI_O_4,
                _ => -3.0 * PI_O_4,
            }
        } else {
            match m {
                0 => 0.0,
                1 => -0.0,
                2 => PI,
                _ => -PI,
            }
        };
    }
    if iy == 0x7ff0_0000 {
        return if hy < 0 { -PI_O_2 } else { PI_O_2 };
    }
    let k = (iy - ix) >> 20;
    let z = if k > 60 {
        // |y/x| > 2^60
        PI_O_2 + 0.5 * PI_LO
    } else if hx < 0 && k < -60 {
        // |y|/x < -2^60
        0.0
    } else {
        atan((y / x).abs())
    };
    match m {
        0 => z,
        1 => with_high(z, (high(z) as u32) ^ 0x8000_0000),
        2 => PI - (z - PI_LO),
        _ => (z - PI_LO) - PI,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small generator for the tests (SplitMix64), so they need nothing from the engine.
    struct Generator(u64);

    impl Generator {
        fn new(seed: u64) -> Self {
            Generator(seed)
        }

        fn next_double(&mut self) -> f64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^= z >> 31;
            (z >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// How many steps of the number format apart two doubles are.
    fn apart(a: f64, b: f64) -> i64 {
        (a.to_bits() as i64 - b.to_bits() as i64).abs()
    }

    /// `sin_cos` gives `sin` and `cos` bit for bit, over every kind of argument.
    #[test]
    fn sin_cos_is_sin_and_cos() {
        let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan());
        let mut rng = Generator::new(11);
        let check = |x: f64| {
            let (s, c) = sin_cos(x);
            assert!(same(s, sin(x)) && same(c, cos(x)), "sin_cos({x:e})");
        };
        for _ in 0..200_000 {
            let scale = [1.0, 10.0, 1000.0, 1e6, 1e8, 1e12][(rng.next_double() * 6.0) as usize];
            check((rng.next_double() - 0.5) * 2.0 * scale);
        }
        for deg in -1080..=1080 {
            check(to_radians(f64::from(deg)));
            check(to_radians(f64::from(deg) + 0.5));
        }
        for x in [
            0.0,
            -0.0,
            1e-30,
            f64::MAX,
            f64::MIN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            check(x);
        }
    }

    /// Against Java 17's `StrictMath`: a file of lines `x sin cos`, each the hex bits of a
    /// double, written by a small Java program over whole and fractional degrees,
    /// arguments up to 1e300, and arguments next to multiples of pi/2. Make the file with
    /// `java tools/java-trig/Trig.java FILE`, then run
    /// `LOGOS_JAVA_TRIG=FILE cargo test -- --ignored java_trig`. Without the variable the test
    /// says it was skipped and passes; CI always sets it.
    #[test]
    #[ignore = "needs the file of Java's results"]
    fn java_trig_matches_bit_for_bit() {
        let Ok(path) = std::env::var("LOGOS_JAVA_TRIG") else {
            // CI always sets it (the CI setup makes the file with Java 17 first).
            eprintln!("java_trig_matches_bit_for_bit: skipped, LOGOS_JAVA_TRIG is not set");
            return;
        };
        let text = std::fs::read_to_string(path).unwrap();
        let mut n = 0;
        for line in text.lines() {
            let mut bits = line
                .split(' ')
                .map(|h| f64::from_bits(u64::from_str_radix(h, 16).unwrap()));
            let (x, s, c) = (
                bits.next().unwrap(),
                bits.next().unwrap(),
                bits.next().unwrap(),
            );
            assert_eq!(sin(x).to_bits(), s.to_bits(), "sin({x:e})");
            assert_eq!(cos(x).to_bits(), c.to_bits(), "cos({x:e})");
            let (s2, c2) = sin_cos(x);
            assert_eq!(
                (s2.to_bits(), c2.to_bits()),
                (s.to_bits(), c.to_bits()),
                "sin_cos({x:e})"
            );
            n += 1;
        }
        assert!(n > 100_000);
    }

    /// Against Java 17's `StrictMath` tan, asin, acos and pow: a file of lines `tan X R`,
    /// `asin X R`, `acos X R` and `pow X Y R` (hex bits), made by `tools/java-trig/Funcs.java`.
    /// Run with `LOGOS_JAVA_MATH=FILE cargo test -- --ignored java_math`; without the variable
    /// the test says it was skipped and passes. CI always sets it.
    #[test]
    #[ignore = "needs the file of Java's results"]
    fn java_math_matches_bit_for_bit() {
        let Ok(path) = std::env::var("LOGOS_JAVA_MATH") else {
            eprintln!("java_math_matches_bit_for_bit: skipped, LOGOS_JAVA_MATH is not set");
            return;
        };
        let text = std::fs::read_to_string(path).unwrap();
        let bits = |h: &str| f64::from_bits(u64::from_str_radix(h, 16).unwrap());
        let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan());
        let mut counts = [0_usize; 4];
        for line in text.lines() {
            let f: Vec<&str> = line.split(' ').collect();
            let (name, x) = (f[0], bits(f[1]));
            let (got, want, which) = match name {
                "tan" => (tan(x), bits(f[2]), 0),
                "asin" => (asin(x), bits(f[2]), 1),
                "acos" => (acos(x), bits(f[2]), 2),
                _ => (pow(x, bits(f[2])), bits(f[3]), 3),
            };
            assert!(same(got, want), "{line}: got {:x}", got.to_bits());
            counts[which] += 1;
        }
        assert!(counts.iter().all(|&n| n > 10_000), "{counts:?}");
    }

    #[test]
    fn trigonometry_is_within_one_step_of_the_platform() {
        let mut rng = Generator::new(3);
        for _ in 0..50_000 {
            let x = (rng.next_double() - 0.5) * 2000.0;
            assert!(apart(sin(x), x.sin()) <= 1, "sin({x})");
            assert!(apart(cos(x), x.cos()) <= 1, "cos({x})");
            assert!(apart(atan(x), x.atan()) <= 1, "atan({x})");
            let y = (rng.next_double() - 0.5) * 20.0;
            assert!(apart(atan2(y, x), y.atan2(x)) <= 1, "atan2({y}, {x})");
        }
        for deg in 0..=720 {
            let r = to_radians(f64::from(deg));
            assert!(apart(sin(r), r.sin()) <= 1, "sin of {deg} degrees");
            assert!(apart(cos(r), r.cos()) <= 1, "cos of {deg} degrees");
        }
    }

    #[test]
    fn special_values_and_the_table_of_multiples_of_half_pi() {
        assert_eq!(sin(0.0), 0.0);
        assert_eq!(cos(0.0), 1.0);
        assert_eq!(sin(-0.0).to_bits(), (-0.0f64).to_bits());
        assert!(sin(f64::NAN).is_nan() && cos(f64::INFINITY).is_nan());
        assert_eq!(atan2(0.0, -1.0), std::f64::consts::PI);
        assert_eq!(atan2(1.0, 0.0), std::f64::consts::FRAC_PI_2);
        assert_eq!(atan(f64::INFINITY), std::f64::consts::FRAC_PI_2);
        for (n, hw) in NPIO2_HW.iter().enumerate() {
            let multiple = (n as f64 + 1.0) * std::f64::consts::FRAC_PI_2;
            assert_eq!(high(multiple), *hw, "{} pi/2", n + 1);
        }
        assert_eq!(to_degrees(std::f64::consts::PI), 180.0);
        assert_eq!(to_radians(180.0), std::f64::consts::PI);
    }

    #[test]
    fn exact_and_special_values() {
        assert_eq!(log(1.0).to_bits(), 0);
        assert_eq!(log(2.0), std::f64::consts::LN_2);
        assert_eq!(log(0.0), f64::NEG_INFINITY);
        assert_eq!(log(-0.0), f64::NEG_INFINITY);
        assert!(log(-1.0).is_nan() && log(f64::NAN).is_nan());
        assert_eq!(log(f64::INFINITY), f64::INFINITY);
        let tiny = f64::MIN_POSITIVE / 1024.0;
        assert!((log(tiny) - tiny.ln()).abs() < 1e-12);
    }

    /// Within one unit in the last place of the platform's logarithm everywhere, over the
    /// values `random-normal` takes logarithms of and over many sizes.
    #[test]
    fn within_one_step_of_the_platform_logarithm() {
        let mut rng = Generator::new(7);
        let mut values: Vec<f64> = (0..20_000).map(|_| rng.next_double()).collect();
        values.extend((-300..300).map(|e| 1.37f64 * 10f64.powi(e)));
        values.extend((0..2000).map(|i| 0.999 + f64::from(i) * 1e-6));
        for x in values.into_iter().filter(|&x| x > 0.0) {
            let (ours, platform) = (log(x), x.ln());
            let apart = (ours.to_bits() as i64 - platform.to_bits() as i64).abs();
            assert!(apart <= 1, "log({x:e}): {ours:e} and {platform:e}");
        }
    }

    /// Within one unit in the last place of the platform's exponential over the whole range,
    /// with fdlibm's limits and special values.
    #[test]
    fn exponential_within_one_step_of_the_platform() {
        let mut rng = Generator::new(9);
        let mut values: Vec<f64> = (0..20_000)
            .map(|_| (rng.next_double() - 0.5) * 1490.0)
            .collect();
        values.extend((0..20_000).map(|_| (rng.next_double() - 0.5) * 4.0));
        values.extend(
            (-30..30).map(|e| 1.37f64 * 10f64.powi(e) * if e % 2 == 0 { 1.0 } else { -1.0 }),
        );
        for x in values.into_iter().filter(|x| x.abs() < 709.0) {
            let (ours, platform) = (exp(x), x.exp());
            assert!(
                apart(ours, platform) <= 1,
                "exp({x:e}): {ours:e} and {platform:e}"
            );
        }
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(exp(-0.0), 1.0);
        assert_eq!(exp(710.0), f64::INFINITY);
        assert_eq!(exp(-746.0), 0.0);
        assert_eq!(exp(f64::NEG_INFINITY), 0.0);
        assert_eq!(exp(f64::INFINITY), f64::INFINITY);
        assert!(exp(f64::NAN).is_nan());
        // A subnormal result: 2^-1070.
        assert_eq!(
            exp(-1070.0 * std::f64::consts::LN_2),
            f64::from_bits(1 << 4)
        );
    }
}
