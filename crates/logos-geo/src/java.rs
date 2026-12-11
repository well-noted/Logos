//! Numbers and maps as Java writes and orders them, for the files and requests the gis
//! extension makes, which are to match NetLogo's to the byte: its writers use Java's
//! `DecimalFormat`, `Double.toString` and `java.util.HashMap` (research into its source: 
//! the facts, no code).

/// Java's `String.hashCode`: over the UTF-16 units, times 31 at each step, wrapping.
pub fn string_hash(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(i32::from(u)))
}

/// The order in which a `java.util.HashMap` made with its defaults gives back its keys after
/// they were put in this order, as places in `keys` (a key put again keeps its first place):
/// by the bucket of the key's spread hash in the final table, and within a bucket in the order
/// put. The table starts with 16 buckets and doubles whenever it holds more than three
/// quarters of that; a bucket of eight keys or more, which Java turns into a tree, isn't
/// modeled.
pub fn hash_map_order<S: AsRef<str>>(keys: &[S]) -> Vec<usize> {
    let mut first: Vec<usize> = Vec::new();
    for (i, k) in keys.iter().enumerate() {
        if !first.iter().any(|&j| keys[j].as_ref() == k.as_ref()) {
            first.push(i);
        }
    }
    let mut buckets = 16usize;
    while first.len() > buckets / 4 * 3 {
        buckets *= 2;
    }
    let bucket = |i: usize| {
        let h = string_hash(keys[i].as_ref()) as u32;
        (h ^ (h >> 16)) as usize & (buckets - 1)
    };
    // A stable sort keeps the order put within a bucket.
    first.sort_by_key(|&i| bucket(i));
    first
}

/// `Double.toString`: a decimal point always, and the exponent form below 10^-3 and from 10^7,
/// from the shortest digits that read back as the number.
pub fn double_to_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    if (1e-3..1e7).contains(&x.abs()) {
        let s = format!("{x}");
        return if s.contains('.') { s } else { format!("{s}.0") };
    }
    let e = format!("{x:e}");
    let (mantissa, exponent) = e.split_once('e').unwrap_or((&e, "0"));
    let mantissa = if mantissa.contains('.') {
        mantissa.to_string()
    } else {
        format!("{mantissa}.0")
    };
    format!("{mantissa}E{exponent}")
}

/// A `DecimalFormat` of `#` digits with at most `max` decimals (`#0.#####` and the like): the
/// shortest digits that read back as the number, rounded half to even past `max` decimals,
/// without trailing zeros.
pub fn decimal(x: f64, max: usize) -> String {
    let text = fixed_or_shorter(x, max);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

/// A `DecimalFormat` with exactly `decimals` decimals (`0.00` and the like): the shortest
/// digits that read back as the number, padded with zeros or rounded half to even.
pub fn fixed(x: f64, decimals: usize) -> String {
    let text = fixed_or_shorter(x, decimals);
    if !x.is_finite() || decimals == 0 {
        return text;
    }
    let places = text.split_once('.').map_or(0, |(_, f)| f.len());
    let mut text = if places == 0 {
        format!("{text}.")
    } else {
        text
    };
    text.extend(std::iter::repeat_n('0', decimals - places));
    text
}

/// The shortest digits when they have at most `decimals` decimals, else the number rounded to
/// `decimals`. Java rounds the shortest digits, but where they stop exactly half way it looks
/// at the number itself, which comes to rounding the number: the shortest digits can't be
/// nearer to a rounding boundary than the number is without being that boundary.
fn fixed_or_shorter(x: f64, decimals: usize) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "\u{221e}" } else { "-\u{221e}" }.into();
    }
    let shortest = format!("{x}");
    let places = shortest.split_once('.').map_or(0, |(_, f)| f.len());
    if places <= decimals {
        shortest
    } else {
        format!("{x:.decimals$}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_as_java() {
        assert_eq!(string_hash(""), 0);
        assert_eq!(string_hash("a"), 97);
        assert_eq!(string_hash("type"), 3_575_610);
        // Wraps past i32.
        assert_eq!(string_hash("FeatureCollection"), -1_377_727_980);
    }

    #[test]
    fn hash_map_order_of_the_extension_s_files() {
        // NetLogo 7.0.4's recorded GeoJSON: the root's, a feature's and a geometry's keys, and
        // a point dataset's properties.
        assert_eq!(hash_map_order(&["type", "features"]), [1, 0]);
        assert_eq!(
            hash_map_order(&["type", "geometry", "properties"]),
            [1, 0, 2]
        );
        assert_eq!(hash_map_order(&["type", "coordinates"]), [1, 0]);
        assert_eq!(hash_map_order(&["NAME", "VALUE", "CLASS"]), [1, 2, 0]);
        assert_eq!(hash_map_order(&["ID", "ZONE", "AREA_HA"]), [1, 2, 0]);
        // A key put again keeps its place.
        assert_eq!(hash_map_order(&["type", "features", "type"]), [1, 0]);
        // The WMS request's query, with a parameter of the server's address put first.
        let query = [
            "map",
            "Service",
            "Version",
            "Request",
            "SRS",
            "Layers",
            "BBOX",
            "Width",
            "Height",
            "Format",
            "Styles",
            "Transparent",
        ];
        assert_eq!(
            hash_map_order(&query),
            [9, 11, 2, 4, 6, 3, 1, 8, 0, 5, 7, 10]
        );
    }

    #[test]
    fn numbers_as_java_writes_them() {
        assert_eq!(double_to_string(5.0), "5.0");
        assert_eq!(double_to_string(1e7), "1.0E7");
        assert_eq!(double_to_string(1.5e-5), "1.5E-5");
        assert_eq!(double_to_string(123.25), "123.25");
        assert_eq!(decimal(0.1, 18), "0.1");
        assert_eq!(decimal(5.0, 18), "5");
        assert_eq!(decimal(-0.0, 6), "-0");
        assert_eq!(decimal(1.23456789, 6), "1.234568");
        assert_eq!(decimal(1e-20, 18), "0");
        assert_eq!(fixed(80.5, 2), "80.50");
        assert_eq!(fixed(900.0, 1), "900.0");
        assert_eq!(fixed(3.0, 0), "3");
        // More decimals than the shortest digits have: zeros, not the binary expansion.
        assert_eq!(fixed(-18.898420479046, 16), "-18.8984204790460000");
        assert_eq!(fixed(0.125, 2), "0.12");
    }
}
