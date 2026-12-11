//! The orders of Java's and Scala's hash maps, and the hashes they use, which some of the
//! extension's results follow: which turtles a small world links, the order in which new
//! turtles run their commands, the order of a community's arcs in Louvain's merged graph. And
//! numbers as Java writes them, as the network files hold them.

/// Java's `Double.toString`: plain decimals from 10^-3 up to 10^7, scientific notation
/// (`1.0E10`, `1.5E-5`) outside that, with at least one digit after the point; the digits are
/// the shortest that read back as the same number.
pub fn double_to_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    decimal(
        &format!("{:e}", x.abs()),
        x.is_sign_negative(),
        x.abs(),
        x == 0.0,
    )
}

/// Java's `Float.toString`, by the same rules for a 32-bit number.
pub fn float_to_string(x: f32) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    decimal(
        &format!("{:e}", x.abs()),
        x.is_sign_negative(),
        f64::from(x.abs()),
        x == 0.0,
    )
}

/// A number from its shortest digits in exponent form (`d.ddde±n`), written as Java writes it.
fn decimal(exponent_form: &str, negative: bool, abs: f64, zero: bool) -> String {
    let sign = if negative { "-" } else { "" };
    if zero {
        return format!("{sign}0.0");
    }
    let (mantissa, exp) = exponent_form.split_once('e').expect("exponent notation");
    let exp: i32 = exp.parse().expect("an exponent");
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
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

/// Java's `String.hashCode`.
pub(crate) fn string_hash(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(i32::from(u)))
}

/// MurmurHash3's mixing step, as Scala's hashes use it.
fn mix(hash: i32, data: i32) -> i32 {
    let k = data
        .wrapping_mul(0xcc9e_2d51_u32 as i32)
        .rotate_left(15)
        .wrapping_mul(0x1b87_3593);
    (hash ^ k)
        .rotate_left(13)
        .wrapping_mul(5)
        .wrapping_add(0xe654_6b64_u32 as i32)
}

/// MurmurHash3's last step.
fn finalize(hash: i32, length: i32) -> i32 {
    let mut h = (hash ^ length) as u32;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h as i32
}

/// The hash of the library's vertex numbered `n`: Scala's hash of a case class `Vertex` with
/// one `Long`, its name mixed in.
pub fn vertex_hash(n: u64) -> i32 {
    let value = if n <= i32::MAX as u64 {
        n as i32
    } else {
        (n ^ (n >> 32)) as i32
    };
    let h = mix(0xcafe_babe_u32 as i32, string_hash("Vertex"));
    finalize(mix(h, value), 1)
}

/// The order a `java.util.HashMap` made with its defaults gives its keys, by their hashes, when
/// they were put in this order: by bucket of the spread hash in the final table (16 buckets,
/// doubled whenever more than three quarters full), and in each bucket in the order put.
/// Buckets of eight keys or more, which Java turns into trees, aren't modeled.
pub fn java_hash_map_order(hashes: &[i32]) -> Vec<usize> {
    let mut buckets = 16usize;
    while hashes.len() > buckets / 4 * 3 {
        buckets *= 2;
    }
    let bucket = |h: i32| {
        let h = h as u32;
        (h ^ (h >> 16)) as usize & (buckets - 1)
    };
    let mut order: Vec<usize> = (0..hashes.len()).collect();
    order.sort_by_key(|&i| bucket(hashes[i]));
    order
}

/// The order Scala's immutable `HashMap` gives keys with these hashes (`##`): a trie on the
/// improved hash, five bits a level from the lowest, each node's own keys first by their five
/// bits, then its branches in the same order. Keys with the same improved hash keep the order
/// given.
pub fn scala_hash_map_order(hashes: &[i32]) -> Vec<usize> {
    fn improve(h: i32) -> u32 {
        let mut h = h.wrapping_add(!(h << 9));
        h ^= ((h as u32) >> 14) as i32;
        h = h.wrapping_add(h << 4);
        (h ^ ((h as u32) >> 10) as i32) as u32
    }
    fn walk(items: &[(u32, usize)], shift: u32, out: &mut Vec<usize>) {
        if shift >= 32 {
            out.extend(items.iter().map(|(_, i)| *i));
            return;
        }
        let part = |h: u32| (h >> shift) & 31;
        let at = |slot: u32| -> Vec<(u32, usize)> {
            items
                .iter()
                .copied()
                .filter(|(h, _)| part(*h) == slot)
                .collect()
        };
        let mut shared = Vec::new();
        for slot in 0..32 {
            match at(slot).as_slice() {
                [] => {}
                [(_, i)] => out.push(*i),
                _ => shared.push(slot),
            }
        }
        for slot in shared {
            walk(&at(slot), shift + 5, out);
        }
    }
    let items: Vec<(u32, usize)> = hashes.iter().map(|&h| improve(h)).zip(0..).collect();
    let mut out = Vec::with_capacity(hashes.len());
    walk(&items, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_as_the_jvm() {
        assert_eq!(string_hash("Vertex"), -1_736_073_788);
        // Every key once.
        let mut order = scala_hash_map_order(&[5, 1, 9, 3, 7, 2]);
        order.sort_unstable();
        assert_eq!(order, (0..6).collect::<Vec<_>>());
        let mut order = java_hash_map_order(&(0..20).map(vertex_hash).collect::<Vec<_>>());
        order.sort_unstable();
        assert_eq!(order, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn numbers_as_java_writes_them() {
        assert_eq!(double_to_string(2.0), "2.0");
        assert_eq!(double_to_string(9.9), "9.9");
        assert_eq!(double_to_string(-0.0), "-0.0");
        assert_eq!(double_to_string(1e7), "1.0E7");
        assert_eq!(double_to_string(1.5e-5), "1.5E-5");
        assert_eq!(double_to_string(0.001), "0.001");
        assert_eq!(float_to_string(128.0 / 255.0), "0.5019608");
        assert_eq!(float_to_string(100.0 / 255.0), "0.39215687");
        assert_eq!(float_to_string(0.0), "0.0");
    }
}
