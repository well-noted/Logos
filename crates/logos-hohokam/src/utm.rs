//! WGS 84 longitude and latitude to UTM and back, by Krueger's series (the form of Karney 2011,
//! "Transverse Mercator with an accuracy of a few nanometers", to the fourth order, which is
//! good to a millimeter inside a zone).

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const K0: f64 = 0.9996;
const FALSE_EASTING: f64 = 500_000.0;
const FALSE_NORTHING_SOUTH: f64 = 10_000_000.0;

/// The UTM zone (1 to 60) of a longitude in degrees.
pub fn zone_of(lon: f64) -> u8 {
    (((lon + 180.0) / 6.0).floor() as i64).rem_euclid(60) as u8 + 1
}

/// The central meridian of a zone, in degrees.
pub fn central_meridian(zone: u8) -> f64 {
    f64::from(zone) * 6.0 - 183.0
}

struct Series {
    big_a: f64,
    alpha: [f64; 4],
    beta: [f64; 4],
    n: f64,
}

fn series() -> Series {
    let n = F / (2.0 - F);
    let (n2, n3, n4) = (n * n, n * n * n, n * n * n * n);
    let big_a = A / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0);
    let alpha = [
        n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0,
        13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0,
        61.0 * n3 / 240.0 - 103.0 * n4 / 140.0,
        49_561.0 * n4 / 161_280.0,
    ];
    let beta = [
        n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0 - n4 / 360.0,
        n2 / 48.0 + n3 / 15.0 - 437.0 * n4 / 1440.0,
        17.0 * n3 / 480.0 - 37.0 * n4 / 840.0,
        4397.0 * n4 / 161_280.0,
    ];
    Series {
        big_a,
        alpha,
        beta,
        n,
    }
}

/// Longitude and latitude in degrees to (easting, northing) in meters in `zone`.
pub fn forward(lon: f64, lat: f64, zone: u8) -> (f64, f64) {
    let s = series();
    let phi = lat.to_radians();
    let lambda = (lon - central_meridian(zone)).to_radians();
    let e = (F * (2.0 - F)).sqrt();
    let t = (phi.sin().atanh() - e * (e * phi.sin()).atanh()).sinh();
    let xi_p = (t / lambda.cos()).atan();
    let eta_p = (lambda.sin() / (1.0 + t * t).sqrt()).atanh();
    let mut xi = xi_p;
    let mut eta = eta_p;
    for (j, a) in s.alpha.iter().enumerate() {
        let k = 2.0 * (j as f64 + 1.0);
        xi += a * (k * xi_p).sin() * (k * eta_p).cosh();
        eta += a * (k * xi_p).cos() * (k * eta_p).sinh();
    }
    let easting = FALSE_EASTING + K0 * s.big_a * eta;
    let mut northing = K0 * s.big_a * xi;
    if lat < 0.0 {
        northing += FALSE_NORTHING_SOUTH;
    }
    (easting, northing)
}

/// (easting, northing) in meters in `zone` to longitude and latitude in degrees. `south` says the
/// northing has the southern hemisphere's false northing.
pub fn inverse(easting: f64, northing: f64, zone: u8, south: bool) -> (f64, f64) {
    let s = series();
    let y = if south {
        northing - FALSE_NORTHING_SOUTH
    } else {
        northing
    };
    let xi = y / (K0 * s.big_a);
    let eta = (easting - FALSE_EASTING) / (K0 * s.big_a);
    let mut xi_p = xi;
    let mut eta_p = eta;
    for (j, b) in s.beta.iter().enumerate() {
        let k = 2.0 * (j as f64 + 1.0);
        xi_p -= b * (k * xi).sin() * (k * eta).cosh();
        eta_p -= b * (k * xi).cos() * (k * eta).sinh();
    }
    let chi = (xi_p.sin() / eta_p.cosh()).asin();
    // latitude from the conformal latitude, by the series in n
    let n = s.n;
    let (n2, n3, n4) = (n * n, n * n * n, n * n * n * n);
    let delta = [
        2.0 * n - 2.0 * n2 / 3.0 - 2.0 * n3 + 116.0 * n4 / 45.0,
        7.0 * n2 / 3.0 - 8.0 * n3 / 5.0 - 227.0 * n4 / 45.0,
        56.0 * n3 / 15.0 - 136.0 * n4 / 35.0,
        4279.0 * n4 / 630.0,
    ];
    let mut phi = chi;
    for (j, d) in delta.iter().enumerate() {
        phi += d * (2.0 * (j as f64 + 1.0) * chi).sin();
    }
    let lambda = eta_p.sinh().atan2(xi_p.cos());
    (
        central_meridian(zone) + lambda.to_degrees(),
        phi.to_degrees(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zone_of_a_longitude() {
        assert_eq!(zone_of(-112.07), 12);
        assert_eq!(zone_of(9.0), 32);
        assert_eq!(zone_of(-177.0), 1);
        assert_eq!(central_meridian(12), -111.0);
    }

    #[test]
    fn the_central_meridian_has_the_false_easting_and_the_scaled_meridian_arc() {
        // On the central meridian x = 500000, and y = k0 times the meridian arc: 4,984,944.378 m
        // at 45 degrees (a standard value), so 4,982,950.40 m.
        let (e, n) = forward(9.0, 45.0, 32);
        assert!((e - 500_000.0).abs() < 1e-6, "{e}");
        assert!((n - 4_982_950.40).abs() < 0.01, "{n}");
        let (e0, n0) = forward(9.0, 0.0, 32);
        assert!((e0 - 500_000.0).abs() < 1e-6 && n0.abs() < 1e-6);
    }

    #[test]
    fn east_of_the_central_meridian_is_east_and_north_is_north() {
        let (e1, n1) = forward(-110.5, 33.4, 12);
        let (e2, n2) = forward(-110.4, 33.5, 12);
        assert!(e2 > e1 && n2 > n1);
        // 0.1 degree of longitude at 33.4 N is about 9.3 km, of latitude about 11.1 km
        assert!((e2 - e1 - 9_300.0).abs() < 100.0, "{}", e2 - e1);
        assert!((n2 - n1 - 11_080.0).abs() < 100.0, "{}", n2 - n1);
    }

    #[test]
    fn forward_then_inverse_returns_the_point_to_a_millimeter() {
        for &(lon, lat, zone, south) in &[
            (-112.07, 33.45, 12, false),
            (-111.2, 33.0, 12, false),
            (9.0, 45.0, 32, false),
            (-70.0, -33.5, 19, true),
            (151.2, -33.9, 56, true),
        ] {
            let (e, n) = forward(lon, lat, zone);
            let (lo, la) = inverse(e, n, zone, south);
            // a millimeter is about 9e-9 degrees
            assert!(
                (lo - lon).abs() < 2e-8 && (la - lat).abs() < 2e-8,
                "{lon},{lat} -> {lo},{la}"
            );
        }
    }
}
