"""WGS 84 to UTM (northern zones), by Krüger's series to third order in n (Karney 2011, eqs. 7 to 9,
35), accurate to well under a millimeter inside a zone. Vectorized with numpy. Data preparation only:
nothing in the model depends on these bits.
"""
import numpy as np

A_AXIS = 6378137.0
F = 1 / 298.257223563
K0 = 0.9996
N = F / (2 - F)
E = np.sqrt(F * (2 - F))
A_RECT = A_AXIS / (1 + N) * (1 + N ** 2 / 4 + N ** 4 / 64)
ALPHA = (N / 2 - 2 * N ** 2 / 3 + 5 * N ** 3 / 16, 13 * N ** 2 / 48 - 3 * N ** 3 / 5, 61 * N ** 3 / 240)


def central_meridian(zone):
    return -183.0 + 6.0 * zone


def forward(lat, lon, zone):
    """Easting and northing (m) of latitude and longitude (degrees) in the given northern zone."""
    phi = np.radians(np.asarray(lat, dtype=float))
    lam = np.radians(np.asarray(lon, dtype=float) - central_meridian(zone))
    t = np.sinh(np.arctanh(np.sin(phi)) - E * np.arctanh(E * np.sin(phi)))
    xi = np.arctan2(t, np.cos(lam))
    eta = np.arctanh(np.sin(lam) / np.sqrt(1 + t * t))
    x, y = eta.copy(), xi.copy()
    for j, a in enumerate(ALPHA, start=1):
        x = x + a * np.cos(2 * j * xi) * np.sinh(2 * j * eta)
        y = y + a * np.sin(2 * j * xi) * np.cosh(2 * j * eta)
    return 500000.0 + K0 * A_RECT * x, K0 * A_RECT * y


def inverse(easting, northing, zone, iterations=8):
    """Latitude and longitude (degrees) by Newton's method on `forward` (few points only)."""
    lat = np.full_like(np.asarray(easting, dtype=float), 49.5)
    lon = np.full_like(lat, central_meridian(zone))
    for _ in range(iterations):
        e0, n0 = forward(lat, lon, zone)
        h = 1e-6
        e1, n1 = forward(lat + h, lon, zone)
        e2, n2 = forward(lat, lon + h, zone)
        j11, j12, j21, j22 = (e1 - e0) / h, (e2 - e0) / h, (n1 - n0) / h, (n2 - n0) / h
        de, dn = easting - e0, northing - n0
        det = j11 * j22 - j12 * j21
        lat = lat + (j22 * de - j12 * dn) / det
        lon = lon + (-j21 * de + j11 * dn) / det
    return lat, lon
