"""Fetch ERA5 hourly fields for the two windows from the Copernicus Climate Data Store (CC BY 4.0).
Needs the cdsapi package and the user's own CDS key in ~/.cdsapirc, which this script never reads
or prints itself.

The route used (2026-11-16): the point time-series dataset, reanalysis-era5-single-levels-timeseries,
as CSV, one request per ERA5 grid point and year (April 1 to August 31). The gridded dataset,
reanalysis-era5-single-levels, was tried first (--test): with data_format "netcdf" and
download_format "unarchived" it returns a zip of two NetCDF4/HDF5 files (instant and accumulated
variables), which nothing installed here reads (scipy.io.netcdf reads NetCDF3 only).

    python fetch_era5.py <raw folder>            the point series (skips files already there)
    python fetch_era5.py <raw folder> --test     the gridded one-day test

Files land in <raw folder>/era5-timeseries/era5-<lat>-<lon>-<year>.zip (one CSV inside).
"""
import pathlib
import sys

import cdsapi

VARIABLES = ["2m_temperature", "2m_dewpoint_temperature", "10m_u_component_of_wind",
             "10m_v_component_of_wind", "total_precipitation"]

# North, West, South, East: the windows' boxes padded by one 0.25-degree cell (design note, section 3;
# fire-spread-spec section 8). The data dictionaries repeat these.
AREAS = {
    "lytton": [50.75, -122.0, 49.75, -120.5],
    "north-shore": [49.75, -123.75, 49.0, -122.25],
}
MONTHS = {"04": 30, "05": 31, "06": 30, "07": 31, "08": 31}


def request(client, window, year, month, days, target):
    client.retrieve("reanalysis-era5-single-levels", {
        "product_type": ["reanalysis"],
        "variable": VARIABLES,
        "year": [year],
        "month": [month],
        "day": [f"{d:02d}" for d in days],
        "time": [f"{h:02d}:00" for h in range(24)],
        "area": AREAS[window],
        "data_format": "netcdf",
        "download_format": "unarchived",
    }, str(target))


# The ERA5 grid points (0.25 degrees) that bracket each window: latitudes and longitudes from the
# window's box rounded outward to the grid (prepare_world.py's WORLDS).
POINTS = {
    "lytton": [(la, lo) for la in (50.0, 50.25, 50.5) for lo in (-121.75, -121.5, -121.25, -121.0, -120.75)],
    "north-shore": [(la, lo) for la in (49.25, 49.5, 49.75) for lo in (-123.5, -123.25, -123.0, -122.75, -122.5)],
}


def request_point(client, lat, lon, year, target):
    client.retrieve("reanalysis-era5-single-levels-timeseries", {
        "variable": VARIABLES,
        "location": {"longitude": lon, "latitude": lat},
        "date": [f"{year}-04-01/{year}-08-31"],
        "data_format": "csv",
    }, str(target))


def main():
    client = cdsapi.Client(quiet=True)
    if "--test" in sys.argv:
        raw = pathlib.Path(sys.argv[1]) / "era5"
        raw.mkdir(parents=True, exist_ok=True)
        request(client, "lytton", "2021", "06", [29], raw / "test-lytton-2021-06-29.nc")
        return
    raw = pathlib.Path(sys.argv[1]) / "era5-timeseries"
    raw.mkdir(parents=True, exist_ok=True)
    for window, points in POINTS.items():
        for lat, lon in points:
            for year in ("1941", "2021"):
                target = raw / f"era5-{lat:.2f}-{lon:.2f}-{year}.zip"
                if target.exists():
                    continue
                request_point(client, lat, lon, year, target)
                print("wrote", target.name, target.stat().st_size, flush=True)


if __name__ == "__main__":
    main()
