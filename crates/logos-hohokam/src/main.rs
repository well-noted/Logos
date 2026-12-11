//! `logos-hohokam derive`: a candidate canal layer from a region's elevation grid.
//!
//!     logos-hohokam derive --elevation data/elevation.asc --out data/canals.geojson
//!         [--intake X,Y | auto] [--length-km 20] [--slope 0.001] [--river-km2 5]
//!         [--forbid data/landcover.asc --forbid-values 50,80] [--id derived-1]
//!
//! X and Y are in the grid's projection (meters, from its `.prj`). The layer is written in the
//! same projection, and the elevation's `.prj` is copied beside it as `canals.prj`.

use logos_hohokam::asc::GeoGrid;
use logos_hohokam::derive::{self, Params};
use logos_hohokam::geojson;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("logos-hohokam: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("derive") => {}
        _ => {
            return Err(
                "usage: logos-hohokam derive --elevation FILE.asc --out canals.geojson [options]"
                    .into(),
            );
        }
    }
    let mut opt: HashMap<String, String> = HashMap::new();
    while let Some(k) = args.next() {
        let key = k
            .strip_prefix("--")
            .ok_or_else(|| format!("unexpected argument {k}"))?
            .to_string();
        opt.insert(
            key,
            args.next().ok_or_else(|| format!("--{k} needs a value"))?,
        );
    }
    let need = |k: &str| {
        opt.get(k)
            .cloned()
            .ok_or_else(|| format!("--{k} is required"))
    };
    let num = |k: &str, d: f64| -> Result<f64, String> {
        opt.get(k).map_or(Ok(d), |v| {
            v.parse::<f64>()
                .map_err(|_| format!("--{k} is not a number"))
        })
    };
    let elevation_path = need("elevation")?;
    let out = need("out")?;
    let text = fs::read_to_string(&elevation_path)
        .map_err(|e| format!("can't read {elevation_path}: {e}"))?;
    let geo = GeoGrid::parse(&text)?;
    let mut params = Params::default();
    params.length_m = num("length-km", params.length_m / 1000.0)? * 1000.0;
    params.design_slope = num("slope", params.design_slope)?;
    params.river_area_m2 = num("river-km2", params.river_area_m2 / 1.0e6)? * 1.0e6;
    let forbid = match opt.get("forbid") {
        Some(path) => {
            let values: Vec<f64> = opt
                .get("forbid-values")
                .ok_or("--forbid needs --forbid-values")?
                .split(',')
                .map(|v| {
                    v.trim()
                        .parse::<f64>()
                        .map_err(|_| "--forbid-values is a comma list of numbers".to_string())
                })
                .collect::<Result<_, _>>()?;
            let g = GeoGrid::parse(
                &fs::read_to_string(path).map_err(|e| format!("can't read {path}: {e}"))?,
            )?;
            if g.values.len() != geo.values.len() {
                return Err("the forbid grid must have the elevation's size".into());
            }
            Some(
                g.values
                    .iter()
                    .map(|v| values.contains(v))
                    .collect::<Vec<bool>>(),
            )
        }
        None => None,
    };
    let intake = match opt.get("intake").map(String::as_str) {
        None | Some("auto") => derive::auto_intake(&geo.grid, &geo.values, &params)
            .map_err(|e| e.to_string())?
            .ok_or("no river with a valley floor was found; give --intake X,Y")?,
        Some(xy) => {
            let (x, y) = xy.split_once(',').ok_or("--intake is X,Y or auto")?;
            let (x, y): (f64, f64) = (
                x.trim().parse().map_err(|_| "bad X")?,
                y.trim().parse().map_err(|_| "bad Y")?,
            );
            geo.cell_at(x, y).ok_or("the intake is outside the grid")?
        }
    };
    let derived = derive::derive_canal(
        &geo.grid,
        &geo.values,
        forbid.as_deref(),
        intake,
        None,
        &params,
    )
    .map_err(|e| e.to_string())?
    .ok_or("no canal could be derived from that intake")?;
    let id = opt
        .get("id")
        .cloned()
        .unwrap_or_else(|| "derived-1".to_string());
    let feature = derive::feature(
        |c| geo.center(c),
        &derived,
        &params,
        &id,
        geo.grid.cell_size(),
    );
    fs::write(&out, geojson::write(&[feature])).map_err(|e| format!("can't write {out}: {e}"))?;
    let prj = Path::new(&elevation_path).with_extension("prj");
    if prj.exists() {
        fs::copy(&prj, Path::new(&out).with_extension("prj"))
            .map_err(|e| format!("can't copy the .prj: {e}"))?;
    }
    eprintln!(
        "wrote {out}: {:.1} km, confidence {:.2} ({:.0}% on cut, {:.0}% on fill)",
        derived.length_m / 1000.0,
        derived.confidence,
        derived.cut_share * 100.0,
        derived.fill_share * 100.0
    );
    Ok(())
}
