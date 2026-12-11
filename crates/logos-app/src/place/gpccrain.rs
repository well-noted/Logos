//! Real places: the GPCC half of the rain. A rain source beside CHIRPS
//! (`realrain.rs`); `realrain::press` and `realrain::run` hand `want.rain.source == "gpcc"` to
//! this file. It writes the same series files as CHIRPS (`data/series/rain-monthly.csv` and its
//! dictionary), so the model reads one format. The reading is `logos_geo::place::gpcc`'s.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use logos_geo::Envelope;
use logos_geo::place::chirps::{
    Clock, DICTIONARY_FILE, Pace, Progress, RainError, SERIES_DIR, SERIES_FILE,
};
use logos_geo::place::fetch::Transport;
use logos_geo::place::gpcc::{self, Grid};
use logos_geo::wind::dictionary::date_from_unix;

use crate::place::realrain::{RainEvent, RainPress, RainResult, RainWant, refuse, write_credit};

/// The id the page uses (`catalog.json`, `want.rain.source`).
pub const ID: &str = gpcc::ID;

static CACHE_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Where finished GPCC files are kept between presses (the real-places cache, in the app's own
/// folder; set once by `real_places_import`).
pub fn set_cache_dir(dir: std::path::PathBuf) {
    let _ = CACHE_DIR.set(dir);
}

fn check_years(want: &RainWant) -> Result<(), String> {
    if want.from > want.to {
        return Err("The rain's first year is after its last.".to_string());
    }
    if want.from < gpcc::FIRST_YEAR {
        return Err(format!(
            "GPCC starts in {}; the first year asked for is {}.",
            gpcc::FIRST_YEAR,
            want.from
        ));
    }
    if want.to > gpcc::LAST_YEAR {
        return Err(format!(
            "The rain's last year is {}; {} is the latest year accepted.",
            want.to,
            gpcc::LAST_YEAR
        ));
    }
    Ok(())
}

/// What the press says for `want`. Arithmetic only; nothing is asked of the network.
pub fn press(want: &RainWant, _area: Envelope) -> Result<RainPress, String> {
    check_years(want)?;
    let est = gpcc::estimate(Grid::Deg1, want.years());
    Ok(RainPress {
        source: want.source.clone(),
        title: gpcc::NAME.to_string(),
        license: gpcc::LICENSE.to_string(),
        bytes: Some((est.bytes_low + est.bytes_high) / 2),
        estimate: true,
        size: est.text(),
        host: gpcc::HOST.to_string(),
        credit: gpcc::CREDIT.to_string(),
        license_url: gpcc::LICENSE_URL.to_string(),
        note: Some(
            "Rain-gauge analysis on a 1.0 degree grid (about 100 km): a small place is one cell, so \
             the model gets one value of rain for the whole place (the mean of the cells in the \
             box; nothing is interpolated). Choose a box of 3 by 2 degrees or more for rain that \
             varies. Before about 1900 few stations reported. The files are whole 5-year files, \
             kept on this computer after the first press."
                .to_string(),
        ),
        files: est.files,
        requests: est.files,
        whole_files: true,
        seconds: est.seconds,
    })
}

/// Fetches the rain of `want` for `area` into `folder`, reporting through `emit`. Ends with
/// exactly one event whose state is `done`, `failed` or `cancelled`. A stopped fetch starts over.
#[allow(clippy::too_many_arguments)]
pub fn run(
    job: u64,
    cancel: &AtomicBool,
    want: &RainWant,
    area: Envelope,
    folder: &Path,
    transport: &dyn Transport,
    clock: &dyn Clock,
    pace: Pace,
    mut emit: impl FnMut(RainEvent),
) -> RainResult {
    let item = want.source.as_str();
    let total = ((i64::from(want.to) - i64::from(want.from) + 1).clamp(0, 10_000) as usize) * 12;
    if let Err(e) = check_years(want) {
        return refuse(job, item, total, e, &mut emit);
    }
    emit(RainEvent::new(job, item, 0, total, "running"));
    let outcome = gpcc::fetch_series(
        transport,
        clock,
        &gpcc::Job {
            cache_dir: CACHE_DIR.get().cloned(),
            grid: Grid::Deg1,
            area,
            years: want.years(),
            pace,
        },
        cancel,
        &mut |p: &Progress| match (p.waiting_secs, p.try_n) {
            (Some(secs), Some(n)) => {
                let mut e = RainEvent::new(job, item, p.done, p.of, "waiting");
                e.http = p.http;
                e.wait_s = Some(secs.ceil() as u32);
                e.try_n = Some(n);
                e.try_of = Some(p.tries);
                emit(e);
            }
            (Some(_), None) => {}
            (None, _) => emit(RainEvent::new(job, item, p.done, p.of, "running")),
        },
    );
    match outcome {
        Ok(series) => {
            let today = date_from_unix(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            );
            if let Err(e) = gpcc::write_series(folder, &series, &today) {
                return refuse(job, item, total, e.to_string(), &mut emit);
            }
            let credit = gpcc::attribution_line(&today);
            if let Err(e) = write_credit(folder, gpcc::SOURCE_ID, &credit, gpcc::CITATION) {
                return refuse(job, item, total, e, &mut emit);
            }
            // The model reads the rain through a layer of its world, as for CHIRPS.
            let read_note = crate::place::rainlayer::register(folder, &today).err();
            emit(RainEvent::new(job, item, total, total, "done"));
            RainResult {
                source: want.source.clone(),
                ok: true,
                cancelled: false,
                error: None,
                files: vec![
                    format!("{SERIES_DIR}/{SERIES_FILE}"),
                    format!("{SERIES_DIR}/{DICTIONARY_FILE}"),
                ],
                credit: Some(credit),
                months: series.months.len(),
                missing_months: series.months.iter().filter(|m| m.mean.is_none()).count(),
                requests: series.counts.requests,
                bytes: series.counts.bytes,
                years: Some([want.from, want.to]),
                layer: read_note.is_none(),
                wired: false,
                read_note,
            }
        }
        Err(RainError::Cancelled { done, of }) => {
            emit(RainEvent::new(job, item, done, of, "cancelled"));
            RainResult::failed(
                &want.source,
                "Stopped. The next press starts the GPCC rain over (nothing was written)."
                    .to_string(),
                true,
            )
        }
        Err(e) => {
            let mut ev = RainEvent::new(job, item, 0, total, "failed");
            ev.http = matches!(e, RainError::Busy(_)).then_some(429);
            ev.reason = Some(e.to_string());
            emit(ev);
            RainResult::failed(&want.source, e.to_string(), false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(from: i32, to: i32) -> RainWant {
        RainWant {
            source: "gpcc".into(),
            from,
            to,
        }
    }

    #[test]
    fn the_press_says_whole_files_and_the_license_to_verify() {
        let p = press(&want(1891, 1920), Envelope::new(2.2, 2.5, 48.8, 49.0)).unwrap();
        assert_eq!((p.source.as_str(), p.files), ("gpcc", 6));
        assert!(p.whole_files && p.estimate);
        assert!(p.license.contains("to verify"));
        assert!(p.credit.contains("10.5676/DWD_GPCC/MONTHLY_V2025_100"));
        assert!(p.size.contains("6 whole files"), "{}", p.size);
        assert!(
            p.note
                .unwrap()
                .contains("one value of rain for the whole place")
        );
    }

    #[test]
    fn years_before_1891_are_refused_in_words() {
        let e = press(&want(1850, 1900), Envelope::new(0.0, 1.0, 0.0, 1.0)).unwrap_err();
        assert!(e.contains("starts in 1891"), "{e}");
    }

    #[test]
    fn the_realrain_press_hands_gpcc_over() {
        let p = crate::place::realrain::press(&want(1951, 1960), Envelope::new(0.0, 1.0, 0.0, 1.0))
            .unwrap();
        assert_eq!(p.source, "gpcc");
        // and still refuses an id that is not a rain source
        let other = RainWant {
            source: "nope".into(),
            from: 1991,
            to: 2000,
        };
        assert!(crate::place::realrain::press(&other, Envelope::new(0.0, 1.0, 0.0, 1.0)).is_err());
    }

    #[test]
    fn a_failed_start_is_one_failed_event() {
        let mut events = Vec::new();
        let r = crate::place::realrain::run(
            1,
            &AtomicBool::new(false),
            &want(1850, 1900),
            Envelope::new(0.0, 1.0, 0.0, 1.0),
            Path::new("."),
            &Never,
            &NoClock,
            Pace::default(),
            |e| events.push(e),
        );
        assert!(!r.ok);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].state, "failed");
    }

    struct Never;
    impl Transport for Never {
        fn head(&self, _: &str) -> Result<Option<u64>, logos_geo::place::fetch::FetchError> {
            panic!("no network")
        }
        fn get(&self, _: &str) -> Result<Vec<u8>, logos_geo::place::fetch::FetchError> {
            panic!("no network")
        }
        fn post(
            &self,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<Vec<u8>, logos_geo::place::fetch::FetchError> {
            panic!("no network")
        }
    }
    struct NoClock;
    impl Clock for NoClock {
        fn now(&self) -> std::time::Duration {
            std::time::Duration::ZERO
        }
        fn sleep(&self, _: std::time::Duration) {}
    }
}
