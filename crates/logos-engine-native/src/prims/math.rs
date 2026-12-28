//! Arithmetic, logic, comparison, random numbers and colors.
//!
//! Every arithmetic result is checked as NetLogo checks it: infinity is "a number too large
//! for NetLogo" and NaN "a non-number", both errors. Trigonometry goes through Java's
//! `StrictMath` ([`crate::strict`]), in degrees as NetLogo's primitives take them.

use std::cmp::Ordering;

use crate::code::Node;
use crate::eval::{Env, Error, Machine, Result};
use crate::random;
use crate::rng::Draws;
use crate::strict;
use crate::value::{Agent, AgentSet, LinkKey, Value, Who};
use crate::world::World;

use super::Prim;

/// A number as NetLogo's math messages show it (Java's `#,##0.###`): at most three decimals,
/// thousands set apart by commas, and a negative that rounds to nothing as "-0".
pub(crate) fn message_number(n: f64) -> String {
    // From 14 digits before the point on, Java's `DecimalFormat` writes the digits
    // `Double.toString` has (17 at most, so no more than three after the point), then zeros:
    // 1e300 is a 1 and 300 zeros, not its exact value 1,000,000,000,000,000,052,504,...; and
    // 541021562714867.8125 is 541,021,562,714,867.8 (7.0.4, recorded).
    let text = if n.is_finite() && n.abs() >= 1e13 {
        let (digits, exp) = crate::dump::java_digits(n.abs());
        let before = exp as usize + 1;
        let sign = if n < 0.0 { "-" } else { "" };
        if digits.len() <= before {
            format!("{sign}{digits}{}", "0".repeat(before - digits.len()))
        } else {
            format!("{sign}{}.{}", &digits[..before], &digits[before..])
        }
    } else if n.abs() == 0.0005 {
        // The one number whose digits are a lone 5 at the place after the last: NetLogo 7.0.4
        // rounds it down, to zero, though its exact value is above the half (recorded; 0.0015
        // and 0.0125 round up, as the exact value says).
        if n < 0.0 {
            "-0.000".to_owned()
        } else {
            "0.000".to_owned()
        }
    } else {
        format!("{n:.3}")
    };
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (whole, fraction) = text
        .split_once('.')
        .map_or((text, None), |(w, f)| (w, Some(f)));
    let mut out = String::from(sign);
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(fraction) = fraction {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

/// A result as NetLogo checks it.
pub(crate) fn checked(n: f64) -> Result<f64> {
    if n.is_nan() {
        Err(Error::runtime("math operation produced a non-number"))
    } else if n.is_infinite() {
        Err(Error::runtime(
            "math operation produced a number too large for NetLogo",
        ))
    } else {
        Ok(n)
    }
}

/// `x` brought into 0 up to `m`, as colors and headings are.
pub(crate) fn modulo(x: f64, m: f64) -> f64 {
    if (0.0..m).contains(&x) {
        x
    } else {
        ((x % m) + m) % m
    }
}

/// The shade a color is in, as `shade-of?` compares them: its tens after it is brought into 0
/// up to 140. That is `floor` of a number from 0 up to 14, which dropping the fraction gives
/// exactly for one above 0, without the call `floor` is on processors without a rounding
/// instruction; anything else (0 and -0, which `floor` keeps as they are, and values no color
/// can be) still goes through `floor`, with its result.
#[inline(always)]
pub(crate) fn shade(c: f64) -> f64 {
    let tens = modulo(c, 140.0) / 10.0;
    if 0.0 < tens && tens < 14.0 {
        f64::from(tens as u32)
    } else {
        tens.floor()
    }
}

/// NetLogo's `round`: the nearest whole number, with halves going up.
pub(crate) fn round(x: f64) -> f64 {
    let f = floor(x);
    // `round -0` is 0, not -0 (a whole number from a long).
    if x - f >= 0.5 { f + 1.0 } else { f + 0.0 }
}

/// `StrictMath.pow`: fdlibm's `e_pow.c` and Java's special cases ([`strict::pow`]).
pub(crate) fn pow(x: f64, y: f64) -> f64 {
    // A square is the product in fdlibm, for every number.
    if y == 2.0 {
        return x * x;
    }
    // 2 to a whole power in the normal range is exact in fdlibm (a unit test below compares
    // every one), so it is built from its exponent bits instead of worked out.
    if x == 2.0 && y == trunc(y) && (-1022.0..=1023.0).contains(&y) {
        return f64::from_bits(((1023 + y as i64) as u64) << 52);
    }
    // fdlibm answers these with little work, less than looking for one kept.
    if y == 0.5 || y == 1.0 || y == 0.0 || y == -1.0 {
        return strict::pow(x, y);
    }
    // Every member of an `ask` often raises the same number to the same power (a rate worked out
    // from sliders), or to one of a few (a chance that depends on how many neighbors it has), so
    // the last powers are kept, each at a place its inputs give.
    POWERS.with(|kept| {
        let (of, to) = (x.to_bits(), y.to_bits());
        let at = (of.rotate_left(32) ^ to).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 60;
        let kept = &kept[at as usize];
        if kept.of.get() == of && kept.to.get() == to {
            return kept.power.get();
        }
        let power = strict::pow(x, y);
        kept.of.set(of);
        kept.to.set(to);
        kept.power.set(power);
        power
    })
}

/// A power [`pow`] worked out: its inputs' bits and its result.
struct Power {
    of: std::cell::Cell<u64>,
    to: std::cell::Cell<u64>,
    power: std::cell::Cell<f64>,
}

thread_local! {
    /// The powers [`pow`] keeps. A place not used yet holds 0 to the power 0.
    static POWERS: [Power; 16] = const {
        [const {
            Power {
                of: std::cell::Cell::new(0),
                to: std::cell::Cell::new(0),
                power: std::cell::Cell::new(1.0),
            }
        }; 16]
    };
}

/// `precision`, as NetLogo 7.0.4 rounds (measured as a black box on 9,000 numbers from 10^-25
/// to 10^15, with -5 to 25 places, `tests/precision.rs`): the number as its shortest decimal
/// text (Java's `Double.toString`), rounded exactly to `places` decimal places with halves
/// going up (towards positive infinity), then read back to the nearest double. Rounding
/// `x * 10^places` as a double parted from NetLogo in the last digit wherever the product
/// came to a half, from about 10^6 with 9 places.
///
/// Most numbers take a shortcut with the same result: see [`precision_in_doubles`].
pub(crate) fn precision(x: f64, places: i32) -> f64 {
    if !x.is_finite() {
        return x;
    }
    // Zero comes back as +0, whatever its sign was and whichever way the rounding reached it
    // (NetLogo's `BigDecimal` has no negative zero; 7.0.4: `ln (precision -0.0001 2)` is "Can't
    // take logarithm of 0.", where `ln -0` is "-0.").
    if x == 0.0 {
        return 0.0;
    }
    precision_in_doubles(x, places)
        .or_else(|| precision_in_integers(x, places))
        .unwrap_or_else(|| precision_exact(x, places))
        + 0.0
}

/// The exception NetLogo 7.0.4's `precision` throws for places far from the number's own scale.
/// It is Scala's `BigDecimal(x).setScale(places, HALF_UP)` (`HALF_DOWN` below zero) on Java's
/// `BigDecimal` of `Double.toString(x)`: the scale is `places`, the number's own is `old`, and
/// a change of more than `i32::MAX` throws `Underflow` (`checkScale`); a change of `n` places
/// that does not fit in the machine word multiplies or divides by `10^n`, and
/// `BigInteger.TEN.pow(n)` throws `BigInteger would overflow supported range` from
/// `n` = 536,870,920 (`4 * n / 32` words past `MAX_MAG_LENGTH`, 2^26). Below that NetLogo
/// builds the power of ten, which takes memory and time for the largest `n` but has an answer
/// (not matched: the machine runs out of memory first for `n` over about 10^8). Zero and the
/// numbers that are not finite come back as they are.
pub(crate) fn precision_exception(x: f64, places: i32) -> Result<()> {
    // The scale of a double's text is within a few hundred places of 0, so a change of 536,870,920
    // is out of the question for places this near 0: the common case costs nothing.
    if !x.is_finite() || x == 0.0 || (-1_000_000..=1_000_000).contains(&places) {
        return Ok(());
    }
    let ax = x.abs();
    let (digits, exp) = crate::dump::java_digits(ax);
    let digits = digits.len() as i64;
    let exp = i64::from(exp);
    // The scale of `new BigDecimal(Double.toString(x))`: the digits after the point of the
    // plain text between 10^-3 and 10^7 (at least one), or of the mantissa less the exponent.
    let old = if (1e-3..1e7).contains(&ax) {
        (digits - 1 - exp).max(1)
    } else {
        (digits - 1).max(1) - exp
    };
    let places = i64::from(places);
    let change = (places - old).abs();
    let message = if places == old {
        return Ok(());
    } else if change > i64::from(i32::MAX) {
        "Underflow"
    } else if change >= 536_870_920 {
        "BigInteger would overflow supported range"
    } else {
        return Ok(());
    };
    Err(Error::runtime(format!(
        "java.lang.ArithmeticException: {message}"
    )))
}

/// Powers of ten that doubles hold exactly.
const EXACT_TENS: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// [`precision_exact`]'s result in a few double operations, or `None` where they can't be sure
/// of it. The shortest text `S` of a finite nonzero `x` under 2^53 reads back as `x`, so it lies
/// within half a unit in the last place of `x` (2^-53 of it); `y = x * 10^places` (or `x /
/// 10^-places`, both powers exact up to 10^22) is one more rounding off `S * 10^places`, so the
/// two differ by under `|y| * 2^-51`. Rounding half up changes only at `k + 1/2`, so where the
/// fraction of `y` is further than that (with room to spare) from a half, `S * 10^places` rounds
/// to the same whole number `n` as `y`. `n` is under 2^51 and the power of ten is exact, so one
/// division (or product) gives the double nearest `n * 10^-places`, as reading `"{n}e-places"`
/// does. A number already within `places` places comes back as itself the same way.
fn precision_in_doubles(x: f64, places: i32) -> Option<f64> {
    const TWO_51: f64 = 2_251_799_813_685_248.0;
    const TWO_53: f64 = 9_007_199_254_740_992.0;
    if !(-22..=22).contains(&places) || x.abs() >= TWO_53 {
        return None;
    }
    let ten = EXACT_TENS[places.unsigned_abs() as usize];
    let y = if places >= 0 { x * ten } else { x / ten };
    if y.abs() >= TWO_51 {
        return None;
    }
    let whole = floor(y);
    let fraction = y - whole;
    // 2^-49 of y is four times the bound above; 2^-52 covers the fraction's own rounding.
    let margin = y.abs() * (1.0 / 562_949_953_421_312.0) + f64::EPSILON;
    if (fraction - 0.5).abs() <= margin {
        return None;
    }
    let n = if fraction > 0.5 { whole + 1.0 } else { whole };
    // n is a whole number under 2^51; adding 0.0 turns -0.0 into 0.0, as reading "0e-p" gives.
    let n = n + 0.0;
    Some(if places >= 0 { n / ten } else { n * ten })
}

/// [`precision_exact`]'s result in integers, with no text, for about as many places as the number
/// has digits; `None` where it isn't sure. `|x|` is `m / 2^k`, and the nearest decimal with `l`
/// places reads back as `x` when it is within half of `2^-k` of it. With as many places as asked
/// for, the shortest text has no more than that and `x` is its own rounding. Otherwise the first
/// `l` past that whose nearest decimal reads back as `x` gives the shortest text, whose last
/// digits are rounded off. Powers of two, whose neighbors are not equally far away, and numbers
/// with a decimal exactly halfway stand aside.
fn precision_in_integers(x: f64, places: i32) -> Option<f64> {
    const TWO_53: i64 = 1 << 53;
    let bits = x.to_bits();
    let k = 1075 - ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    if !(0..=20).contains(&places)
        || !(1..=120).contains(&k)
        || fraction == 0
        || !crate::dump::no_decimal_tie(x)
    {
        return None;
    }
    let m = u128::from(fraction | (1u64 << 52));
    // The nearest whole number of `10^-l`, if it reads back as `x` (`Some(None)` when it
    // doesn't); nothing for a tie.
    let nearest = |l: i32| {
        let ten = 10u128.pow(l as u32);
        let (exact, half) = (m * ten, 1u128 << (k - 1));
        let n = (exact + half) >> k;
        let off = exact.abs_diff(n << k);
        if off == half || 2 * off == ten {
            return None;
        }
        Some((2 * off < ten).then_some(n))
    };
    if nearest(places)?.is_some() {
        return Some(x);
    }
    for drop in 1..=2 {
        let Some(n) = nearest(places + drop)? else {
            continue;
        };
        let n = i64::try_from(n).ok()?;
        let n = if x < 0.0 { -n } else { n };
        let unit = 10i64.pow(drop as u32);
        // Halves go up.
        let n = (n.checked_mul(2)? + unit).div_euclid(2 * unit);
        // One division of two numbers that doubles hold exactly.
        return (n.abs() < TWO_53).then(|| n as f64 / EXACT_TENS[places as usize]);
    }
    None
}

/// `precision` worked out exactly from the shortest decimal text. The places are worked with in
/// 64 bits, so `places` near `i32::MIN` (`precision 1.5 -3e9` saturates there) neither overflows
/// nor wraps; NetLogo 7.0.4 itself stops on those with an internal `ArithmeticException:
/// Underflow`, so there is no recorded answer to match, and this gives the exact rounding.
fn precision_exact(x: f64, places: i32) -> f64 {
    let (digits, exp) = crate::dump::java_digits(x.abs());
    // x = ±D × 10^last.
    let last = i64::from(exp) - (digits.len() as i64 - 1);
    let places = i64::from(places);
    if last >= -places {
        return x;
    }
    let drop = -places - last;
    let d: i128 = digits.parse().expect("digits");
    let d = if x < 0.0 { -d } else { d };
    let n = if drop > 30 {
        0
    } else {
        // drop is 1 to 30 here.
        let unit = 10i128.pow(drop as u32);
        (2 * d + unit).div_euclid(2 * unit)
    };
    format!("{n}e{}", -places).parse().expect("a number")
}

/// `x` rounded to `places` decimal places as `(x * 10^places + 0.5).floor() / 10^places` in
/// doubles, the arithmetic of NetLogo's color conversions (`colors.rs`, `palette.rs`).
pub(crate) fn round_places(x: f64, places: i32) -> f64 {
    if places >= 17 {
        return x;
    }
    let scale = |p: i32| (0..p).fold(1.0f64, |m, _| m * 10.0);
    if places >= 0 {
        let m = scale(places);
        (x * m + 0.5).floor() / m
    } else {
        let m = scale(-places);
        (x / m + 0.5).floor() * m
    }
}

/// The heading of the vector `(x, y)`: 0 up, 90 right, from 0 up to 360. Vectors along an
/// axis give exact headings. Both zero is an error.
pub(crate) fn heading_of(x: f64, y: f64) -> Result<f64> {
    if x == 0.0 && y == 0.0 {
        return Err(Error::runtime(
            "atan is undefined when both inputs are zero.",
        ));
    }
    if x == 0.0 {
        return Ok(if y > 0.0 { 0.0 } else { 180.0 });
    }
    if y == 0.0 {
        return Ok(if x > 0.0 { 90.0 } else { 270.0 });
    }
    Ok((strict::to_degrees(strict::atan2(x, y)) + 360.0) % 360.0)
}

/// `subtract-headings`: the smallest turn from `h2` to `h1`, from -180 (not included) to 180.
pub(crate) fn subtract_headings(h1: f64, h2: f64) -> f64 {
    let diff = modulo(h1, 360.0) - modulo(h2, 360.0);
    if diff > -180.0 && diff <= 180.0 {
        diff
    } else if diff > 0.0 {
        diff - 360.0
    } else {
        diff + 360.0
    }
}

/// `scale-color color number range1 range2`: the shade of `color`'s base color that
/// `number` gets on the range, darkest at `range1` and lightest at `range2`.
pub(crate) fn scale_color(color: f64, number: f64, range1: f64, range2: f64) -> f64 {
    let base = (modulo(color, 140.0) / 10.0).floor() * 10.0;
    let perc = if range1 > range2 {
        if number < range2 {
            1.0
        } else if number > range1 {
            0.0
        } else {
            (range1 - number) / (range1 - range2)
        }
    } else if number > range2 {
        1.0
    } else if number < range1 || range1 == range2 {
        // A range of no width gives 0, not 0 / 0 (NetLogo 7.0.4).
        0.0
    } else {
        (number - range1) / (range2 - range1)
    };
    let shade = (perc * 10.0).clamp(0.0, 9.9999);
    base + shade
}

/// The two-input number primitives, with their errors and the check of the result. The tree
/// and the closures both call this, so they can not differ.
#[inline]
pub(crate) fn number_op2(prim: Prim, a: f64, b: f64) -> Result<f64> {
    use Prim::*;
    let r = match prim {
        Plus => a + b,
        Minus => a - b,
        Times => a * b,
        Divide | Mod | Remainder if b == 0.0 => {
            return Err(Error::runtime("Division by zero."));
        }
        Divide => a / b,
        Mod => a - floor(a / b) * b,
        Remainder => a % b,
        Power => pow(a, b),
        Atan => heading_of(a, b)?,
        SubtractHeadings => subtract_headings(a, b),
        // As the tree's `precision`: the places cut to an integer as `as i32` does.
        Precision => {
            precision_exception(a, b as i32)?;
            precision(a, b as i32)
        }
        _ => {
            // `log number base`: the number is checked before the base.
            if a <= 0.0 {
                return Err(Error::runtime(format!(
                    "Can't take logarithm of {}.",
                    message_number(a)
                )));
            }
            if b <= 0.0 {
                return Err(Error::runtime(format!(
                    "{} isn't a valid base for a logarithm.",
                    message_number(b)
                )));
            }
            strict::log(a) / strict::log(b)
        }
    };
    checked(r)
}

/// The one-input number primitives, with their errors and the check of the result.
#[inline]
pub(crate) fn number_op1(prim: Prim, a: f64) -> Result<f64> {
    use Prim::*;
    let r = match prim {
        Negate => -a,
        // `abs -0` is -0 here: it is negated only below zero (recorded, `ln (abs (- 0))`).
        Abs => {
            if a < 0.0 {
                -a
            } else {
                a
            }
        }
        Floor => floor(a),
        Ceiling => a.ceil(),
        Round => round(a),
        Int if a.abs() > 9_007_199_254_740_992.0 => {
            return Err(Error::runtime(format!(
                "{} is too large to be represented exactly as an integer in NetLogo",
                crate::dump::number(a)
            )));
        }
        Int => trunc(a) + 0.0,
        Sqrt if a < 0.0 => {
            return Err(Error::runtime(format!(
                "The square root of {} is an imaginary number.",
                message_number(a)
            )));
        }
        Sqrt => a.sqrt(),
        Exp => strict::exp(a),
        Ln if a <= 0.0 => {
            return Err(Error::runtime(format!(
                "Can't take logarithm of {}.",
                message_number(a)
            )));
        }
        Ln => strict::log(a),
        Sin => crate::memo::sin_degrees(a),
        Cos => crate::memo::cos_degrees(a),
        // NetLogo's tan is exact at multiples of 90 degrees: 0 at those of 180 and
        // too large (an error, below) at the others (recorded in
        // `tests/math_audit.rs`).
        Tan => {
            let m = a % 180.0;
            if m == 0.0 {
                0.0
            } else if m == 90.0 || m == -90.0 {
                f64::INFINITY
            } else {
                crate::memo::tan_degrees(a)
            }
        }
        Asin | Acos if !(-1.0..=1.0).contains(&a) => {
            // NetLogo takes the NaN of Java's `asin` and `acos` for the usual non-number.
            return checked(f64::NAN);
        }
        Asin => strict::to_degrees(strict::asin(a)),
        _ => strict::to_degrees(strict::acos(a)),
    };
    checked(r)
}

impl Machine<'_> {
    pub(crate) fn eval_math(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let num = |n: f64| Ok(Value::Number(n));
        match prim {
            Plus | Minus | Times | Divide | Power | Mod | Remainder | Atan | SubtractHeadings
            | Log => {
                let a = self.number_arg(prim, args, 0, env)?;
                let b = self.number_arg(prim, args, 1, env)?;
                num(number_op2(prim, a, b)?)
            }
            Negate | Abs | Floor | Ceiling | Round | Int | Sqrt | Exp | Ln | Sin | Cos | Tan
            | Asin | Acos => {
                let a = self.number_arg(prim, args, 0, env)?;
                num(number_op1(prim, a)?)
            }
            Precision => {
                let a = self.number_arg(prim, args, 0, env)?;
                let places = self.number_arg(prim, args, 1, env)?;
                precision_exception(a, places as i32)?;
                num(checked(precision(a, places as i32))?)
            }
            Lt | Gt | Le | Ge => {
                let a = self.arg(args, 0, env)?;
                let b = self.arg(args, 1, env)?;
                Ok(Value::Boolean(ordered(self.world, prim, &a, &b)?))
            }
            Eq | Ne => {
                let a = self.arg(args, 0, env)?;
                let b = self.arg(args, 1, env)?;
                let same = equal(self.world, &a, &b);
                Ok(Value::Boolean(same == (prim == Eq)))
            }
            And => Ok(Value::Boolean(
                self.bool_arg(prim, args, 0, env)? && self.bool_arg(prim, args, 1, env)?,
            )),
            Or => Ok(Value::Boolean(
                self.bool_arg(prim, args, 0, env)? || self.bool_arg(prim, args, 1, env)?,
            )),
            Xor => {
                let a = self.bool_arg(prim, args, 0, env)?;
                let b = self.bool_arg(prim, args, 1, env)?;
                Ok(Value::Boolean(a != b))
            }
            Not => Ok(Value::Boolean(!self.bool_arg(prim, args, 0, env)?)),
            Max | Min | Mean | Median | Sum | Variance | StandardDeviation => {
                // Of a `sublist`: its inputs worked out and checked as `sublist` does, and the
                // part read where it is, with no list made.
                if let [Node::Prim(Sublist, sub)] = args
                    && sub.len() == 3
                {
                    let (items, start, end) = self.sublist_range(sub, env)?;
                    return self.statistic_range(prim, &items, start, end);
                }
                let items = self.list_arg(prim, args, 0, env)?;
                self.statistic_range(prim, &items, 0, items.len())
            }
            Random => {
                let n = self.number_arg(prim, args, 0, env)?;
                num(random::random(self.world.rng(), n)?)
            }
            RandomFloat => {
                let n = self.number_arg(prim, args, 0, env)?;
                let x = random::random_float(self.world.rng(), n);
                #[cfg(feature = "test-hooks")]
                let x = crate::test_hooks::random_float(x);
                num(x)
            }
            RandomNormal => {
                let mean = self.number_arg(prim, args, 0, env)?;
                let sd = self.number_arg(prim, args, 1, env)?;
                num(checked(random::random_normal(self.world.rng(), mean, sd)?)?)
            }
            RandomExponential => {
                let mean = self.number_arg(prim, args, 0, env)?;
                num(checked(random::random_exponential(self.world.rng(), mean))?)
            }
            RandomPoisson => {
                let mean = self.number_arg(prim, args, 0, env)?;
                num(random::random_poisson(self.world.rng(), mean))
            }
            RandomGamma => {
                let alpha = self.number_arg(prim, args, 0, env)?;
                let lambda = self.number_arg(prim, args, 1, env)?;
                let x = random::random_gamma(self.world.rng(), alpha, lambda)?;
                num(checked(x)?)
            }
            RandomXcor | RandomYcor => {
                let t = *self.world.topology();
                let (min, size) = if prim == RandomXcor {
                    (t.min_pxcor, t.width())
                } else {
                    (t.min_pycor, t.height())
                };
                let d = self.world.rng().next_double();
                num(f64::from(min) - 0.5 + d * f64::from(size))
            }
            RandomPxcor | RandomPycor => {
                let t = *self.world.topology();
                let (min, size) = if prim == RandomPxcor {
                    (t.min_pxcor, t.width())
                } else {
                    (t.min_pycor, t.height())
                };
                num(f64::from(min + self.world.rng().next_int(size)))
            }
            ScaleColor => {
                let color = self.number_arg(prim, args, 0, env)?;
                let n = self.number_arg(prim, args, 1, env)?;
                let r1 = self.number_arg(prim, args, 2, env)?;
                let r2 = self.number_arg(prim, args, 3, env)?;
                num(scale_color(color, n, r1, r2))
            }
            WrapColor => {
                let c = self.number_arg(prim, args, 0, env)?;
                num(modulo(c, 140.0))
            }
            ShadeOf => {
                let a = self.number_arg(prim, args, 0, env)?;
                let b = self.number_arg(prim, args, 1, env)?;
                Ok(Value::Boolean(shade(a) == shade(b)))
            }
            IsNumber | IsString | IsList | IsBoolean | IsAgent | IsAgentSet | IsTurtle
            | IsPatch | IsLink | IsTurtleSet | IsPatchSet | IsLinkSet | IsAnonymousCommand
            | IsAnonymousReporter => {
                let v = self.arg(args, 0, env)?;
                let alive = |a: Agent| self.world.agent_alive(a);
                Ok(Value::Boolean(match prim {
                    IsNumber => matches!(v, Value::Number(_)),
                    IsString => matches!(v, Value::String(_)),
                    IsList => matches!(v, Value::List(_)),
                    IsBoolean => matches!(v, Value::Boolean(_)),
                    IsAgent => v.agent().is_some_and(alive),
                    IsAgentSet => matches!(v, Value::AgentSet(_)),
                    IsTurtle => matches!(v, Value::Turtle(w) if alive(Agent::Turtle(w))),
                    IsPatch => matches!(v, Value::Patch(_)),
                    IsLink => matches!(v, Value::Link(k) if alive(Agent::Link(k))),
                    IsTurtleSet => {
                        matches!(&v, Value::AgentSet(s) if s.kind() == crate::value::AgentKind::Turtles)
                    }
                    IsPatchSet => {
                        matches!(&v, Value::AgentSet(s) if s.kind() == crate::value::AgentKind::Patches)
                    }
                    IsLinkSet => {
                        matches!(&v, Value::AgentSet(s) if s.kind() == crate::value::AgentKind::Links)
                    }
                    IsAnonymousCommand => {
                        matches!(&v, Value::Anonymous(c) if !c.lambda.is_reporter())
                    }
                    _ => matches!(&v, Value::Anonymous(c) if c.lambda.is_reporter()),
                }))
            }
            _ => Err(Error::runtime(format!(
                "{} is not supported by the native engine yet",
                prim.name()
            ))),
        }
    }

    /// `max`, `min`, `mean`, `median`, `sum`, `variance` and `standard-deviation` of the
    /// numbers in a list; other items are ignored. Sums are taken in the list's order.
    /// `items` makes the whole list, for an error that shows it.
    pub(crate) fn statistic(
        &self,
        prim: Prim,
        numbers: &[f64],
        items: impl Fn() -> Vec<Value>,
    ) -> Result<Value> {
        self.statistic_with(prim, || numbers.iter().copied(), items)
    }

    /// [`Machine::statistic`] of the items of `list` from `start` to before `end`, read where they
    /// are: no `sublist` made, no item copied. The tree's `mean sublist ...` and the closures'
    /// both come here, so they add the same numbers in the same order.
    pub(crate) fn statistic_range(
        &self,
        prim: Prim,
        list: &crate::value::List,
        start: usize,
        end: usize,
    ) -> Result<Value> {
        self.statistic_with(
            prim,
            || list.range(start, end).filter_map(Value::as_number),
            || list.range(start, end).cloned().collect(),
        )
    }

    /// The statistic of the numbers `numbers` gives each time it is called (in the list's
    /// order, the same ones every time); `items` makes the whole list, for an error that shows
    /// it, and is called only then.
    fn statistic_with<I: Iterator<Item = f64>>(
        &self,
        prim: Prim,
        numbers: impl Fn() -> I,
        items: impl Fn() -> Vec<Value>,
    ) -> Result<Value> {
        use Prim::*;
        let empty = || {
            Error::runtime(format!(
                "Can't find the {} of a list with no numbers: {}{}",
                match prim {
                    Max => "maximum",
                    Min => "minimum",
                    Mean => "mean",
                    Median => "median",
                    _ => "variance",
                },
                crate::dump::dump(self.world, &Value::list(items()), false),
                // NetLogo ends the mean's, median's and variance's messages with a period.
                if matches!(prim, Mean | Median | Variance) {
                    "."
                } else {
                    ""
                }
            ))
        };
        // The numbers added from 0 in the list's order, and how many there are.
        let total = || numbers().fold((0.0, 0usize), |(s, n), x| (s + x, n + 1));
        let r = match prim {
            Sum => numbers().fold(0.0, |s, x| s + x),
            Max => numbers()
                .fold(None, |m: Option<f64>, x| {
                    Some(m.map_or(x, |m| if x > m { x } else { m }))
                })
                .ok_or_else(empty)?,
            Min => numbers()
                .fold(None, |m: Option<f64>, x| {
                    Some(m.map_or(x, |m| if x < m { x } else { m }))
                })
                .ok_or_else(empty)?,
            Mean => {
                let (sum, n) = total();
                if n == 0 {
                    return Err(empty());
                }
                sum / n as f64
            }
            Median => {
                let mut sorted: Vec<f64> = numbers().collect();
                if sorted.is_empty() {
                    return Err(empty());
                }
                sorted.sort_by(f64::total_cmp);
                let n = sorted.len();
                if n % 2 == 1 {
                    sorted[n / 2]
                } else {
                    (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
                }
            }
            _ => {
                let (sum, n) = total();
                if n < 2 {
                    return Err(Error::runtime(format!(
                        "Can't find the {} of a list without at least two numbers: {}{}",
                        if prim == Variance {
                            "variance"
                        } else {
                            "standard deviation"
                        },
                        crate::dump::dump(self.world, &Value::list(items()), false),
                        if prim == Variance { "." } else { "" }
                    )));
                }
                let mean = sum / n as f64;
                let squares = numbers().fold(0.0, |s, x| s + (x - mean) * (x - mean));
                let variance = squares / (n - 1) as f64;
                if prim == Variance {
                    variance
                } else {
                    variance.sqrt()
                }
            }
        };
        Ok(Value::Number(checked(r)?))
    }
}

/// How two values compare for `<`, `>`, `<=` and `>=`: numbers, strings, or agents of one
/// kind (turtles by who number, patches in patch order, links by their ends). `None` for
/// values that can't be compared.
pub(crate) fn compare(world: &World, a: &Value, b: &Value) -> Option<Ordering> {
    // A dead turtle has no who number left and comes before every living one, and so does a
    // link's end that has died (NetLogo 7.0.4, measured: `tests/measured.rs` in the native
    // bridge).
    let who = |w: Who| world.turtle_alive(w).then_some(w);
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.partial_cmp(y),
        (Value::String(x), Value::String(y)) => Some(x.cmp(y)),
        (Value::Turtle(x), Value::Turtle(y)) => Some(who(*x).cmp(&who(*y))),
        (Value::Patch(x), Value::Patch(y)) => Some(x.cmp(y)),
        (Value::Link(x), Value::Link(y)) => {
            let ends = |k: &LinkKey| (who(k.end1), who(k.end2), k.breed);
            Some(ends(x).cmp(&ends(y)))
        }
        _ => None,
    }
}

/// A value as the message of a failed `<`, `>`, `<=` or `>=` names it: by its type for
/// every kind of value, a dead agent by its kind too ("a number", NetLogo 7.0.4, measured:
/// `tests/measured.rs` in the native bridge), as [`crate::dump::describe`] words `nobody`.
fn comparison_type(world: &World, v: &Value) -> String {
    match v {
        Value::Anonymous(c) if c.lambda.is_reporter() => "an anonymous reporter".to_owned(),
        Value::Anonymous(_) => "an anonymous command".to_owned(),
        Value::Number(_) => "a number".to_owned(),
        Value::String(_) => "a string".to_owned(),
        Value::Boolean(_) => "a TRUE/FALSE".to_owned(),
        Value::List(_) => "a list".to_owned(),
        Value::Turtle(_) => "a turtle".to_owned(),
        Value::Patch(_) => "a patch".to_owned(),
        Value::Link(_) => "a link".to_owned(),
        Value::AgentSet(_) => "an agentset".to_owned(),
        _ if v.is_null() => "a null".to_owned(),
        _ => crate::dump::describe(world, v),
    }
}

/// `<`, `>`, `<=` or `>=` of two values. Two numbers compare as Java's doubles do: with NaN
/// (a `gis` raster's missing value), every comparison is false.
pub(crate) fn ordered(world: &World, prim: Prim, a: &Value, b: &Value) -> Result<bool> {
    if let (Value::Number(x), Value::Number(y)) = (a, b)
        && (x.is_nan() || y.is_nan())
    {
        return Ok(false);
    }
    let ord = compare(world, a, b).ok_or_else(|| {
        Error::runtime(format!(
            "The {} operator can only be used on two numbers, two strings, or two agents of the same type, but not on {} and {}.",
            prim.name(),
            comparison_type(world, a),
            comparison_type(world, b)
        ))
    })?;
    Ok(match prim {
        Prim::Lt => ord == Ordering::Less,
        Prim::Gt => ord == Ordering::Greater,
        Prim::Le => ord != Ordering::Greater,
        _ => ord != Ordering::Less,
    })
}

/// The size from which every double is a whole number.
const ALL_WHOLE: f64 = 4_503_599_627_370_496.0;

/// `x.trunc()`, bit for bit, without the call to the C library it is where the processor's
/// own rounding can't be counted on.
#[inline(always)]
pub(crate) fn trunc(x: f64) -> f64 {
    if x.abs() < ALL_WHOLE {
        (x as i64 as f64).copysign(x)
    } else {
        x.trunc()
    }
}

/// `x.floor()` as [`trunc`] is `x.trunc()`.
#[inline(always)]
pub(crate) fn floor(x: f64) -> f64 {
    if x.abs() < ALL_WHOLE {
        let t = x as i64 as f64;
        (if t > x { t - 1.0 } else { t }).copysign(x)
    } else {
        x.floor()
    }
}

/// NetLogo's `=`: numbers by value, lists item by item, agents by identity (a dead turtle or
/// link is `nobody`), agentsets by their members, anonymous procedures by identity.
#[inline]
pub(crate) fn equal(world: &World, a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y,
        (Value::Boolean(x), Value::Boolean(y)) => x == y,
        (Value::Nobody, Value::Nobody) => true,
        (Value::Patch(x), Value::Patch(y)) => x == y,
        // Two dead turtles are both `nobody`.
        (Value::Turtle(x), Value::Turtle(y)) => {
            x == y || (!world.turtle_alive(*x) && !world.turtle_alive(*y))
        }
        (Value::Nobody, Value::Turtle(w)) | (Value::Turtle(w), Value::Nobody) => {
            !world.turtle_alive(*w)
        }
        _ => equal_others(world, a, b),
    }
}

/// [`equal`] of the kinds of values it leaves.
fn equal_others(world: &World, a: &Value, b: &Value) -> bool {
    let nobody = |v: &Value| match v {
        Value::Nobody => true,
        Value::Turtle(w) => !world.turtle_alive(*w),
        Value::Link(k) => !world.link_alive(*k),
        _ => false,
    };
    match (a, b) {
        (Value::String(x), Value::String(y)) => x == y,
        (Value::List(x), Value::List(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| equal(world, p, q))
        }
        (Value::AgentSet(x), Value::AgentSet(y)) => same_members(world, x, y),
        (Value::Anonymous(x), Value::Anonymous(y)) => std::sync::Arc::ptr_eq(x, y),
        // An extension's values by the extension's own rule: a table or array by its contents.
        (Value::Ext(x), Value::Ext(y)) => x == y,
        (Value::Gis(x), Value::Gis(y)) => std::sync::Arc::ptr_eq(x, y),
        _ if nobody(a) || nobody(b) => nobody(a) && nobody(b),
        (Value::Link(x), Value::Link(y)) => world.current_link(*x) == world.current_link(*y),
        _ => false,
    }
}

fn same_members(world: &World, a: &AgentSet, b: &AgentSet) -> bool {
    if a == b {
        return true;
    }
    if a.kind() != b.kind() || world.count(a) != world.count(b) {
        return false;
    }
    // A turtle has one breed, so two breeds have no member in common, and a breed is all the
    // turtles only when it has every turtle (`breed = frogs` asks this of each turtle).
    match (a, b) {
        (AgentSet::TurtleBreed(_), AgentSet::TurtleBreed(_))
        | (AgentSet::LinkBreed(_), AgentSet::LinkBreed(_)) => return world.count(a) == 0,
        (AgentSet::Turtles, AgentSet::TurtleBreed(_))
        | (AgentSet::TurtleBreed(_), AgentSet::Turtles)
        | (AgentSet::Links, AgentSet::LinkBreed(_))
        | (AgentSet::LinkBreed(_), AgentSet::Links) => return true,
        _ => {}
    }
    let sorted = |s: &AgentSet| {
        let mut m: Vec<(u8, u64, u64, u16)> = world
            .members(s)
            .into_iter()
            .map(|agent| match agent {
                Agent::Turtle(w) => (0, u64::from(w.0), 0, 0),
                Agent::Patch(p) => (1, u64::from(p.0), 0, 0),
                Agent::Link(k) => (2, u64::from(k.end1.0), u64::from(k.end2.0), k.breed.0),
                Agent::Observer => (3, 0, 0, 0),
            })
            .collect();
        m.sort_unstable();
        m
    };
    sorted(a) == sorted(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A power kept from an earlier call answers for the same inputs alone.
    #[test]
    fn a_power_kept_is_the_one_worked_out() {
        let mut xs = vec![0.0, -0.0, 1.0, -1.0, 2.5, 2.0, 0.5, -3.0, 1e-200, 1e200];
        xs.extend([std::f64::consts::E, f64::INFINITY, f64::NAN]);
        xs.extend((0..40).map(|i| 0.1 + f64::from(i) * 0.37));
        for x in xs.clone() {
            for y in xs.clone() {
                for (x, y) in [(x, y), (x, y), (y, x), (x, y), (x, -y)] {
                    assert_eq!(
                        pow(x, y).to_bits(),
                        strict::pow(x, y).to_bits(),
                        "{x} ^ {y}"
                    );
                }
            }
        }
    }

    #[test]
    fn whole_parts_are_the_library_s() {
        let mut xs = vec![0.0, 0.5, 1.0, 1.5, 2.999, 1e9 + 0.5, ALL_WHOLE - 0.5];
        xs.extend([ALL_WHOLE, 1e300, f64::INFINITY, f64::NAN]);
        xs.extend([f64::MIN_POSITIVE, 0.999_999_999_999_999_9]);
        xs.extend((0..2000).map(|i| f64::from(i) * 0.37 - 1.0));
        for x in xs.into_iter().flat_map(|x: f64| [x, -x]) {
            assert_eq!(trunc(x).to_bits(), x.trunc().to_bits(), "{x}");
            assert_eq!(floor(x).to_bits(), x.floor().to_bits(), "{x}");
        }
    }

    #[test]
    fn two_to_a_whole_power_is_what_fdlibm_gives() {
        for n in -1022..=1023 {
            let want = strict::pow(2.0, f64::from(n));
            assert_eq!(pow(2.0, f64::from(n)).to_bits(), want.to_bits(), "2 ^ {n}");
        }
        for y in [-1023.0, 1024.0, 0.5, -0.5, 1e300, f64::NAN, f64::INFINITY] {
            assert_eq!(
                pow(2.0, y).to_bits(),
                strict::pow(2.0, y).to_bits(),
                "2 ^ {y}"
            );
        }
    }

    #[test]
    fn rounding_and_precision_go_up_at_halves() {
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(-2.6), -3.0);
        assert_eq!(round(0.49999999999999994), 0.0);
        assert_eq!(precision(1.23456, 2), 1.23);
        assert_eq!(precision(1.235, 1), 1.2);
        assert_eq!(precision(123.4, -1), 120.0);
        assert_eq!(precision(-1.25, 1), -1.2);
    }

    /// The shortcut gives what the exact rounding gives, bit for bit, or stands aside: random
    /// numbers of every size, and numbers a few units in the last place from a half after
    /// scaling, where the shortcut has to stand aside.
    #[test]
    fn precision_shortcut_is_exact() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let (mut taken, mut aside, mut in_integers) = (0u32, 0u32, 0u32);
        for i in 0..400_000u32 {
            let r = next();
            let places = (r % 31) as i32 - 6;
            let x = match i % 5 {
                // Any bit pattern of a finite number.
                // (An exponent field of 0 makes a subnormal, of either sign.)
                0 => f64::from_bits(next() & !(0x7ffu64 << 52) | ((next() % 2047) << 52)),
                // Numbers of everyday size with a few decimals.
                1 => (next() % 2_000_000_000) as f64 / 1e4 - 100_000.0,
                // A half after scaling, nudged a few units in the last place.
                2 | 3 => {
                    let k = (next() % 1_000_000) as f64 - 500_000.0;
                    let p = places.clamp(0, 12);
                    let base = (k + 0.5) / 10f64.powi(p);
                    let nudge = (next() % 9) as i64 - 4;
                    f64::from_bits((base.to_bits() as i64 + nudge) as u64)
                }
                // Any number below one, as `random-float 1` gives.
                4 => {
                    let below = (next() >> 11) as f64 / (1u64 << 53) as f64;
                    if next() % 2 == 0 { below } else { -below }
                }
                _ => unreachable!(),
            };
            if !x.is_finite() || x == 0.0 {
                continue;
            }
            let want = precision_exact(x, places);
            if let Some(got) = precision_in_integers(x, places) {
                assert_eq!(
                    got + 0.0,
                    want + 0.0,
                    "precision {x:e} {places} in integers"
                );
                in_integers += 1;
            }
            match precision_in_doubles(x, places) {
                Some(got) => {
                    assert_eq!(got.to_bits(), want.to_bits(), "precision {x:e} {places}");
                    taken += 1;
                }
                None => aside += 1,
            }
        }
        assert!(
            taken > 100_000 && aside > 10_000 && in_integers > 50_000,
            "taken {taken}, aside {aside}, in integers {in_integers}"
        );
    }

    #[test]
    fn headings_and_turns() {
        assert_eq!(heading_of(0.0, 1.0).unwrap(), 0.0);
        assert_eq!(heading_of(1.0, 0.0).unwrap(), 90.0);
        assert_eq!(heading_of(0.0, -2.0).unwrap(), 180.0);
        assert_eq!(heading_of(-1.0, 0.0).unwrap(), 270.0);
        assert!((heading_of(1.0, 1.0).unwrap() - 45.0).abs() < 1e-12);
        assert!((heading_of(-1.0, 1.0).unwrap() - 315.0).abs() < 1e-12);
        assert!(heading_of(0.0, 0.0).is_err());
        assert_eq!(subtract_headings(10.0, 350.0), 20.0);
        assert_eq!(subtract_headings(350.0, 10.0), -20.0);
        assert_eq!(subtract_headings(0.0, 180.0), 180.0);
        assert_eq!(subtract_headings(180.0, 0.0), 180.0);
    }

    #[test]
    fn scale_color_runs_from_the_darkest_to_the_lightest_shade() {
        assert_eq!(scale_color(15.0, 0.0, 0.0, 10.0), 10.0);
        assert_eq!(scale_color(15.0, 5.0, 0.0, 10.0), 15.0);
        assert_eq!(scale_color(15.0, 10.0, 0.0, 10.0), 19.9999);
        assert_eq!(scale_color(15.0, 20.0, 0.0, 10.0), 19.9999);
        assert_eq!(scale_color(55.0, 2.0, 10.0, 0.0), 58.0);
        assert_eq!(scale_color(-5.0, 0.0, 0.0, 1.0), 130.0);
    }

    /// `shade` is `floor` of the tens of the wrapped color, bit for bit, for colors in range,
    /// out of range, on the edges of each shade, and for values no color can be.
    #[test]
    fn shade_is_floor_of_the_tens() {
        let floor_of_tens = |c: f64| (modulo(c, 140.0) / 10.0).floor();
        let mut values = vec![
            0.0,
            -0.0,
            -1e-300,
            -1e-17,
            1e-300,
            9.999999999999998,
            10.0,
            139.99999999999997,
            140.0,
            -140.0,
            1e20,
            -1e20,
            f64::MAX,
            f64::MIN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        for i in -3000..3000 {
            let x = f64::from(i) * 0.1;
            values.extend([x, x.next_up(), x.next_down()]);
        }
        for c in values {
            let (want, got) = (floor_of_tens(c), shade(c));
            assert!(
                want.to_bits() == got.to_bits() || (want.is_nan() && got.is_nan()),
                "{c}: {want} {got}"
            );
        }
    }

    #[test]
    fn precision_with_places_out_of_any_range() {
        // `places as i32` saturates; the exact way works in 64 bits (no overflow, no wrap).
        assert_eq!(precision(1.5, i32::MIN).to_bits(), 0.0f64.to_bits());
        assert_eq!(precision(-1.5, i32::MIN).to_bits(), 0.0f64.to_bits());
        assert_eq!(
            precision(4.9e-324, -2_147_483_647).to_bits(),
            0.0f64.to_bits()
        );
        assert_eq!(precision(1.5, i32::MAX), 1.5);
        assert_eq!(precision(4.9e-324, i32::MAX), 4.9e-324);
        assert_eq!(precision(123.456, -22).to_bits(), 0.0f64.to_bits());
        assert_eq!(precision(1e-300, 22).to_bits(), 0.0f64.to_bits());
    }
}
