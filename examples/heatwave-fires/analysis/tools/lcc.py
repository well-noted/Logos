"""NAD83 / Canada Atlas Lambert (EPSG:3978): Lambert conformal conic with two standard parallels,
49 and 77 N, origin 49 N, 95 W, on GRS 80 (Snyder 1987, Map Projections: A Working Manual,
USGS Professional Paper 1395, eqs. 15-1 to 15-11 and 7-9). NAD83 is taken as WGS 84 (they differ
by about a meter in British Columbia, a thirtieth of the fuel grid's cell). Data preparation only.
"""
import numpy as np

A = 6378137.0
F = 1 / 298.257222101
E = np.sqrt(F * (2 - F))
LAT1, LAT2, LAT0, LON0 = np.radians([49.0, 77.0, 49.0, -95.0])


def _m(phi):
    return np.cos(phi) / np.sqrt(1 - (E * np.sin(phi)) ** 2)


def _t(phi):
    es = E * np.sin(phi)
    return np.tan(np.pi / 4 - phi / 2) / ((1 - es) / (1 + es)) ** (E / 2)


N = (np.log(_m(LAT1)) - np.log(_m(LAT2))) / (np.log(_t(LAT1)) - np.log(_t(LAT2)))
FF = _m(LAT1) / (N * _t(LAT1) ** N)
RHO0 = A * FF * _t(LAT0) ** N


def forward(lat, lon):
    phi = np.radians(np.asarray(lat, dtype=float))
    lam = np.radians(np.asarray(lon, dtype=float))
    rho = A * FF * _t(phi) ** N
    theta = N * (lam - LON0)
    return rho * np.sin(theta), RHO0 - rho * np.cos(theta)


def inverse(x, y):
    x = np.asarray(x, dtype=float)
    y = np.asarray(y, dtype=float)
    rho = np.sqrt(x * x + (RHO0 - y) ** 2)
    t = (rho / (A * FF)) ** (1 / N)
    theta = np.arctan2(x, RHO0 - y)
    lam = theta / N + LON0
    phi = np.pi / 2 - 2 * np.arctan(t)
    for _ in range(8):
        es = E * np.sin(phi)
        phi = np.pi / 2 - 2 * np.arctan(t * ((1 - es) / (1 + es)) ** (E / 2))
    return np.degrees(phi), np.degrees(lam)
