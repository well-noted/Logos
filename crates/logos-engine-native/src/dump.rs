//! Values as NetLogo prints them: `print` and `word` (plain), `show` and `write` (readable,
//! with strings quoted), and in error messages.

use crate::value::{AgentSet, Value};
use crate::world::World;

/// A number as NetLogo prints it: a whole number without a decimal point while it is exactly a
/// whole number of at most 2^53, otherwise as Java's `Double.toString` writes it.
pub fn number(n: f64) -> String {
    let mut out = String::new();
    push_number(&mut out, n);
    out
}

/// [`number`] written at the end of `out` (`word` builds its text so).
pub fn push_number(out: &mut String, n: f64) {
    const LIMIT: f64 = 9_007_199_254_740_992.0;
    if n.fract() == 0.0 && n.abs() <= LIMIT {
        push_whole(out, n as i64);
    } else if !push_short(out, n) {
        out.push_str(&java_double_by_digits(n));
    }
}

/// Writes a number of at most three decimal places from 0.001 up to 10 million, as
/// [`java_double`] does, and says whether it was one that isn't whole.
///
/// `thousandths / 1000` rounded to the nearest double is what the decimal reads back as, and no
/// other decimal of at most 15 digits reads back as the same double, so when that is `n` its
/// digits, without the zeros at the end, are the fewest that do.
fn push_short(out: &mut String, n: f64) -> bool {
    let abs = n.abs();
    if !(1e-3..1e7).contains(&abs) {
        return false;
    }
    let thousandths = (abs * 1000.0).round();
    if thousandths / 1000.0 != abs {
        return false;
    }
    let thousandths = thousandths as i64;
    let (whole, part) = (thousandths / 1000, (thousandths % 1000) as u32);
    if part == 0 {
        return false;
    }
    if n < 0.0 {
        out.push('-');
    }
    push_whole(out, whole);
    out.push('.');
    let digit = |d: u32| char::from(b'0' + d as u8);
    out.push(digit(part / 100));
    if part % 100 != 0 {
        out.push(digit(part / 10 % 10));
        if part % 10 != 0 {
            out.push(digit(part % 10));
        }
    }
    true
}

/// A whole number's decimal digits, with `-` before a negative one, as `{}` writes an `i64`.
fn push_whole(out: &mut String, n: i64) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut rest = n.unsigned_abs();
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if n < 0 {
        out.push('-');
    }
    out.push_str(std::str::from_utf8(&digits[at..]).expect("ASCII digits"));
}

/// Java's `Double.toString`: plain decimals from 10^-3 up to 10^7, scientific notation
/// (`1.0E10`, `1.5E-5`) outside that, with at least one digit after the point. The digits are
/// those of NetLogo 7.0.4's Java (measured on 40,000 numbers as a black box, `java_digits`).
pub fn java_double(d: f64) -> String {
    let mut out = String::new();
    if push_short(&mut out, d) {
        out
    } else {
        java_double_by_digits(d)
    }
}

/// [`java_double`] from the digits [`java_digits`] finds.
fn java_double_by_digits(d: f64) -> String {
    if d.is_nan() {
        return "NaN".into();
    }
    if d.is_infinite() {
        return if d > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if d == 0.0 {
        return if d.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let (digits, exp) = java_digits(d.abs());
    let sign = if d < 0.0 { "-" } else { "" };
    let abs = d.abs();
    if (1e-3..1e7).contains(&abs) {
        let point = exp + 1;
        let body = if point <= 0 {
            format!("0.{}{digits}", "0".repeat((-point) as usize))
        } else if point as usize >= digits.len() {
            format!("{digits}{}.0", "0".repeat(point as usize - digits.len()))
        } else {
            let (a, b) = digits.split_at(point as usize);
            format!("{a}.{b}")
        };
        format!("{sign}{body}")
    } else {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        format!("{sign}{first}.{rest}E{exp}")
    }
}

/// The significant digits Java's `Double.toString` writes for a positive finite `x`, with the
/// power of ten of the first, as NetLogo 7.0.4 shows them (measured as a black box on 40,000
/// numbers: random bit patterns, every power of two, the subnormals k × 2^-1074 for k up to
/// 2000, and d × 10^n; `tests/number_text.rs`):
///
/// - in general the fewest digits that read back as `x`, the nearest such, an exact tie to
///   even (141.20571899414062, not ...063);
/// - a whole number from 2^53 up to 2^63 is its exact digits rounded half up to drop 0, 1 or 2
///   digits by its binary exponent (5.7037124590350416E16, 1.07314630845787507E18);
/// - a normal power of two, whose gap below is half the gap above, takes enough digits to be
///   within a quarter of the gap above (2.8421709430404007E-14 for 2^-45).
///
/// - above 2^63, digits exactly halfway to the next double, which read back as `x`, are not
///   taken (4.729999999999999E21, 9.999999999999999E22), except digits above `x` when `x` is
///   at least 98774824465203191410065408 and the double's gap is smaller than the unit of the
///   last digit (8.388608E29, 1.024E26; see [`java_takes_halfway`]);
/// - from 2^84 up to 2^85, where 17 digits are needed and the nearest 17 digits are above `x`
///   by at most 52,633,088, the 17th digit is the one below (2.6046755652574405E25 for
///   2.60467556525744055...E25; see [`lower_17th_digit`]).
///
/// - a subnormal follows the same rules, with two more (measured on every k × 2^-1074 for k
///   up to 200,000, every power of two, and 2 million others): one with a single bit set is
///   a power of two as above (1.58E-322 for 2^-1069, not 1.6E-322), and below 10^-322 a
///   single digit must be within a twentieth of its unit (4.9E-324, 7.9E-323, but 4.0E-323).
///
/// The last two rules were measured on Java 17 itself (2026-12-01):
/// every short halfway decimal between 9.7E25 and 1E26 and from 2^70 to 2^132, and 2 million
/// numbers in each of the binades 2^83 to 2^85; the whole was checked against Java 17's
/// `Double.toString` on 105 million doubles (`examples/dtoa_check.rs`). Independent of the
/// JDK's source: black-box behavior only.
pub(crate) fn java_digits(x: f64) -> (String, i32) {
    const TWO_53: f64 = 9_007_199_254_740_992.0;
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    if x.fract() == 0.0 && (TWO_53..TWO_63).contains(&x) {
        let n = x as u64;
        let binary = ((x.to_bits() >> 52) & 0x7ff) as i32 - 1023 - 52;
        let drop = match binary {
            ..=5 => 0,
            6..=8 => 1,
            _ => 2,
        };
        let unit = 10u64.pow(drop);
        let (mut q, r) = (n / unit, n % unit);
        if drop > 0 && r * 2 >= unit {
            q += 1;
        }
        let text = (q * unit).to_string();
        let exp = text.len() as i32 - 1;
        return (text.trim_end_matches('0').to_owned(), exp);
    }
    // A subnormal with one bit set is treated as a power of two too, though its gaps are equal.
    let power_of_two = if x.is_normal() {
        x.to_bits() & ((1u64 << 52) - 1) == 0
    } else {
        x.to_bits().count_ones() == 1
    };
    // The shortest has as many digits as Rust's shortest form; the nearest of that length is
    // the correctly rounded one (Rust's shortest form may take the other side of a tie).
    let shortest = format!("{x:e}");
    if x.is_normal() && !power_of_two && x < TWO_53 && no_decimal_tie(x) {
        // Without a tie Rust's shortest form is the nearest of its length, which the loop
        // below would take first: it reads back, and none of the loop's exceptions apply.
        return shortest_parts(&shortest);
    }
    digits_by_length(x, &shortest, power_of_two)
}

/// The fewest digits, from the length of `shortest` (Rust's `{:e}` form of `x`) up, that read
/// back as `x` and are the nearest of their length, with Java's exceptions for powers of two
/// and for numbers past 2^63.
fn digits_by_length(x: f64, shortest: &str, power_of_two: bool) -> (String, i32) {
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    let fewest = shortest
        .split_once('e')
        .map_or(1, |(m, _)| m.bytes().filter(u8::is_ascii_digit).count());
    // Java also writes digits that lie exactly halfway above `x` (where `java_takes_halfway` says
    // so) when they read back as the double above, and so can write fewer digits than the
    // shortest that reads back as `x`: 6.74651315372032E29 for 0x462107d4fa03a7f1, whose
    // shortest digits are 6.746513153720319E29 (the same text Java writes for the double above).
    let first = if x >= TWO_63 { 1 } else { fewest };
    for n in first..=17 {
        let candidate = format!("{:.*e}", n - 1, x);
        if candidate.parse::<f64>() != Ok(x) {
            if x >= TWO_63
                && f64::from_bits(x.to_bits() + 1).is_finite()
                && halfway(&candidate, x)
                && java_takes_halfway(&candidate, x)
            {
                return shortest_parts(&candidate);
            }
            continue;
        }
        if power_of_two && !within_quarter_gap(&candidate, x) {
            continue;
        }
        // Below 10^-322 (the subnormals k × 2^-1074 for k below 20) a single digit is taken
        // only when it is within a twentieth of its own unit: 4.9E-324, 7.9E-323, but 4.0E-323.
        if n == 1 && x < 1e-322 && !within_twentieth_unit(&candidate, x) {
            continue;
        }
        // Past 2^63 the halfway point between two doubles can be a short decimal, which reads
        // back as the even one of them; Java takes only digits strictly nearer than halfway
        // (4.729999999999999E21, not 4.73E21), with the exception in `java_takes_halfway`.
        if x >= TWO_63 && halfway(&candidate, x) && !java_takes_halfway(&candidate, x) {
            continue;
        }
        if n == 17 {
            return shortest_parts(&lower_17th_digit(&candidate, x));
        }
        return shortest_parts(&candidate);
    }
    let (mantissa, exp) = shortest.split_once('e').expect("exponent notation");
    (
        mantissa.chars().filter(|c| c.is_ascii_digit()).collect(),
        exp.parse().expect("an exponent"),
    )
}

/// Whether Java 17 writes the decimal `candidate`, which lies exactly halfway between `x`
/// (past 2^63) and the double next to it, as `x`'s digits: only when it is above `x`, `x` is at
/// least 98774824465203191410065408, and the gap between doubles there is smaller than the unit
/// of the candidate's last digit. Measured as a black box on Java 17 (2026-12-01): every
/// short halfway decimal from 9.7E25 to 1E26, of which those just below that bound and above
/// it in the same binade decide it exactly (no other such decimal lies between them), and those
/// of up to 17 digits q × 2^k × 10^n from 2^70 to 2^132; a halfway decimal below `x` was never
/// taken. So 8.388608E29 and 1.024E26 are written short, 9.999999999999999E22 is not.
fn java_takes_halfway(candidate: &str, x: f64) -> bool {
    const FROM: u64 = 0x4554_6d18_7dab_a954; // 98774824465203191410065408
    if x < f64::from_bits(FROM) || less_decimal(&decimal(candidate), &exact_decimal(x)) {
        return false;
    }
    let (digits, exp) = shortest_parts(candidate);
    let last = exp - (digits.len() as i32 - 1);
    let gap_power = ((x.to_bits() >> 52) & 0x7ff) as i32 - 1023 - 52;
    // 2^gap_power < 10^last; the two are never equal.
    f64::from(gap_power) < f64::from(last) * std::f64::consts::LOG2_10
}

/// For `x` from 2^84 up to 2^85 and its nearest 17 significant digits `candidate` (Rust's
/// `{:e}` form), the digits Java 17 writes: the 17 digits one unit lower when `candidate` is
/// above `x` by at most 52,633,088 (a 17th-digit unit there is 10^9), else `candidate`.
/// Measured as a black box on Java 17 (2026-12-01): 571,287 numbers of that binade whose
/// nearest digits are above them split cleanly, the last lowered at 52,633,088 and the first
/// kept at 52,633,600 (the distances there come in steps of 512), and the neighboring binades
/// never lower.
fn lower_17th_digit(candidate: &str, x: f64) -> String {
    const LOW: f64 = 19_342_813_113_834_066_795_298_816.0; // 2^84
    const HIGH: f64 = 38_685_626_227_668_133_590_597_632.0; // 2^85
    if !(LOW..HIGH).contains(&x) {
        return candidate.to_owned();
    }
    let Some((mantissa, exp)) = candidate.split_once('e') else {
        return candidate.to_owned();
    };
    let Ok(exp) = exp.parse::<i32>() else {
        return candidate.to_owned();
    };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let (Ok(m), Some(unit)) = (
        digits.parse::<u128>(),
        u32::try_from(exp - (digits.len() as i32 - 1))
            .ok()
            .map(|p| 10u128.pow(p)),
    ) else {
        return candidate.to_owned();
    };
    let (value, exact) = (m * unit, x as u128);
    if value <= exact || value - exact > 52_633_088 {
        return candidate.to_owned();
    }
    let lower = (m - 1).to_string();
    format!("{}.{}e{exp}", &lower[..1], &lower[1..])
}

/// The digits and exponent of a number in Rust's `{:e}` form, trailing zeros dropped.
fn shortest_parts(shortest: &str) -> (String, i32) {
    let (mantissa, exp) = shortest.split_once('e').expect("exponent notation");
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    (digits.to_owned(), exp.parse().expect("an exponent"))
}

/// Whether no decimal of at most 17 significant digits can lie exactly halfway between two
/// decimals of one digit fewer around the normal `x`: true when `x`'s exact decimal value has
/// more than 18 significant digits. `x = m × 2^-k` with `m` odd is `m × 5^k / 10^k`, whose
/// significant digits are those of `m × 5^k` (odd, and no multiple of 5 when k is 0, so no
/// trailing zeros). Whole numbers (k ≤ 0) answer false and take the general way.
pub(crate) fn no_decimal_tie(x: f64) -> bool {
    let bits = x.to_bits();
    let m = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    let k = 1075 - ((bits >> 52) & 0x7ff) as i32 - m.trailing_zeros() as i32;
    if k <= 0 {
        return false;
    }
    let m = u128::from(m >> m.trailing_zeros());
    match 5u128.checked_pow(k as u32).and_then(|p| p.checked_mul(m)) {
        Some(exact) => exact >= 1_000_000_000_000_000_000,
        None => true,
    }
}

/// Whether the one-digit decimal `candidate` (Rust's `{:e}` form) is within a twentieth of a
/// unit of its digit from `x`, exactly.
fn within_twentieth_unit(candidate: &str, x: f64) -> bool {
    let (c, xs) = (decimal(candidate), exact_decimal(x));
    let unit = decimal(&format!(
        "1e{}",
        candidate.split_once('e').map_or("0", |(_, e)| e)
    ));
    let scale = c.1.min(xs.1).min(unit.1);
    let (c, xs, unit) = (c.at(scale), xs.at(scale), unit.at(scale));
    // 20 |c - x| < unit.
    let diff = if less(&c, &xs) {
        sub(&xs, &c)
    } else {
        sub(&c, &xs)
    };
    less(&times(&diff, 20), &unit)
}

/// Whether the decimal `candidate` (Rust's `{:e}` form) is within a quarter of the gap above
/// the normal power of two `x`, exactly: x and the gap are powers of two, whose decimals end.
fn within_quarter_gap(candidate: &str, x: f64) -> bool {
    let gap = f64::from_bits(x.to_bits() + 1) - x;
    let (c, xs, g) = (decimal(candidate), exact_decimal(x), exact_decimal(gap));
    let scale = c.1.min(xs.1).min(g.1);
    let (c, xs, g) = (c.at(scale), xs.at(scale), g.at(scale));
    // 4 |c - x| < gap.
    let diff = if less(&c, &xs) {
        sub(&xs, &c)
    } else {
        sub(&c, &xs)
    };
    less(&times4(&diff), &g)
}

/// Whether the decimal `candidate` is exactly halfway between `x` and the double next to it on
/// its side.
fn halfway(candidate: &str, x: f64) -> bool {
    let c = decimal(candidate);
    let xs = exact_decimal(x);
    let above = !less_decimal(&c, &xs);
    let next = if above {
        f64::from_bits(x.to_bits() + 1)
    } else {
        f64::from_bits(x.to_bits() - 1)
    };
    let gap = exact_decimal((next - x).abs());
    let scale = c.1.min(xs.1).min(gap.1);
    let (c, xs, gap) = (c.at(scale), xs.at(scale), gap.at(scale));
    let diff = if above { sub(&c, &xs) } else { sub(&xs, &c) };
    // 2 |c - x| == gap.
    let twice = sub(&times4(&diff), &diff);
    let twice = sub(&twice, &diff);
    !less(&twice, &gap) && !less(&gap, &twice)
}

/// Whether the decimal `a` < `b`.
fn less_decimal(a: &Decimal, b: &Decimal) -> bool {
    let scale = a.1.min(b.1);
    less(&a.at(scale), &b.at(scale))
}

/// A decimal as its digits (most significant first) and the power of ten of the last.
struct Decimal(Vec<u8>, i32);

impl Decimal {
    /// The digits at a lower last power, zeros appended.
    fn at(&self, scale: i32) -> Vec<u8> {
        let mut d = self.0.clone();
        d.extend(std::iter::repeat_n(0, (self.1 - scale) as usize));
        d
    }
}

/// `d.ddde±x` as a [`Decimal`].
fn decimal(text: &str) -> Decimal {
    let (mantissa, exp) = text.split_once('e').expect("exponent notation");
    let exp: i32 = exp.parse().expect("an exponent");
    let digits: Vec<u8> = mantissa
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    let last = exp - (digits.len() as i32 - 1);
    Decimal(digits, last)
}

/// A double's exact decimal (every double's decimal ends, within 767 digits).
fn exact_decimal(x: f64) -> Decimal {
    let text = format!("{x:.800e}");
    let (mantissa, exp) = text.split_once('e').expect("exponent notation");
    let decimal = decimal(&format!("{}e{exp}", mantissa.trim_end_matches('0')));
    if decimal.0.is_empty() {
        Decimal(vec![0], 0)
    } else {
        decimal
    }
}

/// Whether `a` < `b`, both digit lists at the same last power.
fn less(a: &[u8], b: &[u8]) -> bool {
    let trim = |d: &[u8]| d[d.iter().position(|x| *x != 0).unwrap_or(d.len())..].to_vec();
    let (a, b) = (trim(a), trim(b));
    a.len() < b.len() || (a.len() == b.len() && a < b)
}

/// `a - b` for `a` >= `b`, at the same last power.
fn sub(a: &[u8], b: &[u8]) -> Vec<u8> {
    let width = a.len().max(b.len());
    let pad = |d: &[u8]| {
        let mut v = vec![0; width - d.len()];
        v.extend_from_slice(d);
        v
    };
    let (a, b) = (pad(a), pad(b));
    let mut out = vec![0u8; width];
    let mut borrow = 0i8;
    for i in (0..width).rev() {
        let mut v = a[i] as i8 - b[i] as i8 - borrow;
        borrow = 0;
        if v < 0 {
            v += 10;
            borrow = 1;
        }
        out[i] = v as u8;
    }
    out
}

/// `4 a`.
fn times4(a: &[u8]) -> Vec<u8> {
    times(a, 4)
}

/// `k a`, for k up to 25.
fn times(a: &[u8], k: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(a.len() + 2);
    let mut carry = 0u8;
    for d in a.iter().rev() {
        let v = d * k + carry;
        out.push(v % 10);
        carry = v / 10;
    }
    while carry > 0 {
        out.push(carry % 10);
        carry /= 10;
    }
    out.reverse();
    out
}

/// A name in lower case as NetLogo 7.0.4 writes it (Java's `toUpperCase`, then `toLowerCase`),
/// which differs from
/// Rust's for a capital sigma: Σ is ς at the end of its word, after a cased letter in that word,
/// and σ elsewhere, a word being letters, digits and `_`, joined by a single `-`, `.` or `'`
/// (measured as a black box on 17 global names: `mutation-Σ` is `mutation-ς`, `a--Σ` is
/// `a--σ`, `a-Σ-b` is `a-σ-b`, `aΣ1` is `aς1`, `a?Σ` is `a?σ`; Anisogamy).
pub fn java_lowercase(s: &str) -> String {
    // NetLogo keeps names in upper case and writes them lowered, so a name's σ or ς is Σ again
    // before it is lowered (Anisogamy's slider `mutation-σ` is written `mutation-ς`).
    let upper = s.to_uppercase();
    let chars: Vec<char> = upper.chars().collect();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let joins = |c: char| matches!(c, '-' | '.' | '\'');
    let cased = |c: char| c.is_uppercase() || c.is_lowercase();
    let final_sigma = |i: usize| {
        let mut start = i;
        while start > 0 {
            let c = chars[start - 1];
            if word(c) {
                start -= 1;
            } else if joins(c) && start >= 2 && word(chars[start - 2]) {
                start -= 2;
            } else {
                break;
            }
        }
        let mut end = i + 1;
        while end < chars.len() {
            let c = chars[end];
            if word(c) {
                end += 1;
            } else if joins(c) && end + 1 < chars.len() && word(chars[end + 1]) {
                end += 2;
            } else {
                break;
            }
        }
        chars[start..i].iter().any(|c| cased(*c)) && !chars[i + 1..end].iter().any(|c| cased(*c))
    };
    let mut out = String::with_capacity(s.len());
    for (i, c) in chars.iter().enumerate() {
        if *c == 'Σ' {
            out.push(if final_sigma(i) { 'ς' } else { 'σ' });
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// A value as `print` (plain) or `show` (readable) writes it.
pub fn dump(world: &World, v: &Value, readable: bool) -> String {
    match v {
        Value::Number(n) => number(*n),
        Value::Boolean(b) => b.to_string(),
        Value::String(s) if readable => quote(s),
        Value::String(s) => s.to_string(),
        Value::List(items) => {
            let inner: Vec<String> = items.iter().map(|i| dump(world, i, readable)).collect();
            format!("[{}]", inner.join(" "))
        }
        Value::Nobody => "nobody".into(),
        Value::Turtle(w) => {
            if !world.turtle_alive(*w) {
                return "nobody".into();
            }
            let breed = world
                .turtle_breed(*w)
                .map(|b| world.layout().breed(b).singular.to_lowercase())
                .unwrap_or_else(|| "turtle".into());
            format!("({breed} {})", w.0)
        }
        Value::Patch(p) => {
            let (x, y) = world.topology().patch_coords(*p);
            format!("(patch {x} {y})")
        }
        Value::Link(k) => {
            if !world.link_alive(*k) {
                return "nobody".into();
            }
            let k = world.current_link(*k);
            let breed = world.layout().breed(k.breed).singular.to_lowercase();
            format!("({breed} {} {})", k.end1.0, k.end2.0)
        }
        Value::AgentSet(set) => agentset(world, set),
        Value::Anonymous(c) => format!(
            "(anonymous {}: {})",
            if c.lambda.is_reporter() {
                "reporter"
            } else {
                "command"
            },
            c.lambda.text
        ),
        Value::Gis(g) => g.display(),
        Value::Ext(e) => e.display(world.ticks().unwrap_or(-1.0), |item| {
            dump(world, item, true)
        }),
    }
}

fn agentset(world: &World, set: &AgentSet) -> String {
    match set {
        AgentSet::Turtles => "turtles".into(),
        AgentSet::Patches => "patches".into(),
        AgentSet::Links => "links".into(),
        AgentSet::TurtleBreed(b) | AgentSet::LinkBreed(b) => {
            java_lowercase(&world.layout().breed(*b).name)
        }
        _ => {
            let n = world.count(set);
            let kind = match set.kind() {
                crate::value::AgentKind::Patches => "patch",
                crate::value::AgentKind::Links => "link",
                _ => "turtle",
            };
            let plural = if n == 1 {
                kind.to_string()
            } else if kind == "patch" {
                "patches".into()
            } else {
                format!("{kind}s")
            };
            format!("(agentset, {n} {plural})")
        }
    }
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A value named with its type, as NetLogo's runtime errors name inputs: `the number 5`,
/// `the string "a"`, `NOBODY`.
pub fn describe(world: &World, v: &Value) -> String {
    let kind = match v {
        Value::Nobody => return "NOBODY".into(),
        Value::Turtle(w) if !world.turtle_alive(*w) => return "NOBODY".into(),
        Value::Number(_) => "number",
        Value::Boolean(_) => "TRUE/FALSE",
        Value::String(_) => "string",
        Value::List(_) => "list",
        Value::Turtle(_) => "turtle",
        Value::Patch(_) => "patch",
        Value::Link(_) => "link",
        Value::AgentSet(_) => "agentset",
        Value::Anonymous(c) if c.lambda.is_reporter() => "anonymous reporter",
        Value::Anonymous(_) => "anonymous command",
        Value::Gis(_) => "gis value",
        Value::Ext(e) => e.kind(),
    };
    format!("the {kind} {}", dump(world, v, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A short decimal, and the doubles beside it, are written as the general way writes them.
    #[test]
    fn short_decimals_are_written_as_by_digits() {
        let mut short = 0;
        let mut same = |x: f64| {
            let mut out = String::new();
            if push_short(&mut out, x) {
                short += 1;
                assert_eq!(out, java_double_by_digits(x));
            }
            assert_eq!(java_double(x), java_double_by_digits(x));
        };
        let thousandths = (0..60_000_i64).chain((0..60_000).map(|i| 9_999_999_999 - i * 166_661));
        for i in thousandths {
            let x = i as f64 / 1000.0;
            same(x);
            same(-x);
            same(x.next_up());
            same(x.next_down());
        }
        for power in -12..26 {
            same(2f64.powi(power));
        }
        assert!(short > 200_000, "{short} were short");
    }

    #[test]
    fn numbers_print_as_netlogo_prints_them() {
        assert_eq!(number(3.0), "3");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(1e10), "10000000000");
        assert_eq!(number(0.5), "0.5");
        assert_eq!(number(-2.25), "-2.25");
        assert_eq!(number(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(number(1e-4), "1.0E-4");
        assert_eq!(number(1.5e-7), "1.5E-7");
        assert_eq!(number(123456789.5), "1.234567895E8");
        assert_eq!(number(1e300), "1.0E300");
        assert_eq!(number(0.001), "0.001");
        assert_eq!(number(9999999.5), "9999999.5");
    }

    /// The shortcut in `java_digits` gives the loop's digits for every number it takes:
    /// random bit patterns, everyday decimals, and short exact binary fractions (ties).
    #[test]
    fn shortest_digits_shortcut_is_the_loops() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let (mut taken, mut aside) = (0u32, 0u32);
        for i in 0..300_000u32 {
            let x = match i % 3 {
                0 => f64::from_bits(next() >> 2),
                1 => (next() % 10_000_000_000) as f64 / 10f64.powi((next() % 12) as i32),
                _ => (next() % (1 << 30)) as f64 / (1u64 << (next() % 40)) as f64,
            };
            let x = x.abs();
            if !x.is_normal() || x >= 9_007_199_254_740_992.0 {
                continue;
            }
            let power_of_two = x.to_bits() & ((1u64 << 52) - 1) == 0;
            if power_of_two || !no_decimal_tie(x) {
                aside += 1;
                continue;
            }
            assert_eq!(
                java_digits(x),
                digits_by_length(x, &format!("{x:e}"), false),
                "{x:e}"
            );
            taken += 1;
        }
        assert!(
            taken > 150_000 && aside > 10_000,
            "taken {taken}, aside {aside}"
        );
        // A tie: 141.205718994140625 is exact, and Java writes ...062.
        assert!(!no_decimal_tie(141.205_718_994_140_62));
        assert_eq!(java_double(141.205_718_994_140_62), "141.20571899414062");
    }

    #[test]
    fn strings_are_quoted_only_when_readable() {
        assert_eq!(quote("a \"b\"\n"), "\"a \\\"b\\\"\\n\"");
    }
}
