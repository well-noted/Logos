use super::*;

fn dodge() -> Place {
    Place::new("Dodge City", 37.77, -99.97)
}

fn elkhart() -> Place {
    Place::new("Elkhart", 37.0, -101.9)
}

/// A series of daily records from 1 January of `year`: `speeds[i]` on day `i` of a year
/// of twelve 30-day months, with a direction that goes round.
fn daily(place: Place, year: i32, speeds: &[f64]) -> Series {
    let mut series = Series::new(place, 10.0);
    for (i, &speed) in speeds.iter().enumerate() {
        let (y, d) = (year + (i / 360) as i32, i % 360);
        let time = format!("{y}-{:02}-{:02}", d / 30 + 1, d % 30 + 1);
        let direction = (i as f64 * 37.0) % 360.0;
        series
            .records
            .push(Record::new(&time, Some(speed), Some(direction)).unwrap());
    }
    series
}

/// Numbers that look random and repeat exactly.
fn noise(n: usize, seed: u64) -> Vec<f64> {
    let mut state = seed;
    (0..n)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        })
        .collect()
}

#[test]
fn ranks_and_quantiles_undo_each_other() {
    let values = [1.0, 2.0, 4.0, 8.0, 16.0];
    for (i, &v) in values.iter().enumerate() {
        let p = rank(&values, v);
        assert_eq!(p, (i as f64 + 0.5) / 5.0);
        assert_eq!(quantile(&values, p), v);
    }
    // Between two values the quantile runs in a straight line.
    assert_eq!(quantile(&values, 0.4), 3.0);
    // Outside the record it is flat.
    assert_eq!(quantile(&values, 0.0), 1.0);
    assert_eq!(quantile(&values, 0.05), 1.0);
    assert_eq!(quantile(&values, 0.95), 16.0);
    assert_eq!(quantile(&values, 1.0), 16.0);
    // Ties share the middle of their ranks.
    assert_eq!(rank(&[3.0, 3.0, 3.0, 9.0], 3.0), 0.375);
    assert_eq!(rank(&values, 0.5), 0.0);
    assert_eq!(rank(&values, 100.0), 1.0);
    assert_eq!(quantile(&[7.0], 0.3), 7.0);
}

#[test]
fn a_quantile_map_has_the_references_distribution_and_the_sources_order() {
    // 360 days of a gentle source and 720 of a stronger, gustier reference.
    let source = daily(
        dodge(),
        1935,
        &noise(360, 1)
            .iter()
            .map(|u| 2.0 + 6.0 * u)
            .collect::<Vec<_>>(),
    );
    let strong: Vec<f64> = noise(720, 2).iter().map(|u| 12.0 * u * u + 1.0).collect();
    let reference = daily(elkhart(), 2013, &strong);
    let got = transfer(
        &source,
        &elkhart(),
        Some(&reference),
        &Recipe::default(),
        None,
    )
    .unwrap();
    assert_eq!(got.series.place, elkhart());
    assert_eq!(got.table.method, "quantile-map");
    assert_eq!(got.table.mapped, 360);
    for month in 1..=12u32 {
        let before = source.speeds_in(month);
        let after = got.series.speeds_in(month);
        let to = sorted(reference.speeds_in(month));
        // The order of the days is the source's.
        for i in 0..before.len() {
            for j in 0..before.len() {
                if before[i] < before[j] {
                    assert!(after[i] <= after[j]);
                }
            }
        }
        // The distribution is the reference's: every mapped value lies within its
        // record, and the mapped month's quantiles are the reference's, to the coarseness
        // of 30 values against 60.
        let mapped = sorted(after.clone());
        assert!(mapped[0] >= to[0] && mapped[mapped.len() - 1] <= to[to.len() - 1]);
        for p in [0.1, 0.25, 0.5, 0.75, 0.9] {
            let (a, b) = (quantile(&mapped, p), quantile(&to, p));
            let step =
                quantile(&to, (p + 1.0 / 30.0).min(1.0)) - quantile(&to, (p - 1.0 / 30.0).max(0.0));
            assert!(
                (a - b).abs() <= step.max(1e-9),
                "month {month}, rank {p}: {a} and {b}"
            );
        }
    }
    // With as many reference values as source values the mapped month is the reference's
    // values, to rounding, in the source's order.
    let twin = daily(elkhart(), 2013, &strong[..360]);
    let got = transfer(&source, &elkhart(), Some(&twin), &Recipe::default(), None).unwrap();
    for month in 1..=12u32 {
        let mapped = sorted(got.series.speeds_in(month));
        let wanted = sorted(twin.speeds_in(month));
        assert_eq!(mapped.len(), wanted.len());
        for (a, b) in mapped.iter().zip(&wanted) {
            assert!((a - b).abs() < 1e-12, "month {month}: {a} and {b}");
        }
    }
    // Mapping a record onto itself changes nothing.
    let same = transfer(&source, &dodge(), Some(&source), &Recipe::default(), None).unwrap();
    for (a, b) in same.series.records.iter().zip(&source.records) {
        assert!((a.speed.unwrap() - b.speed.unwrap()).abs() < 1e-12);
    }
    // The directions and times are untouched.
    for (a, b) in got.series.records.iter().zip(&source.records) {
        assert_eq!((&a.time, a.direction), (&b.time, b.direction));
    }
}

#[test]
fn the_tail_is_held_not_extrapolated() {
    // A source with far more values than the reference: its extremes rank beyond the
    // reference's last value, and are held at it.
    let source = daily(
        dodge(),
        1930,
        &noise(3600, 3).iter().map(|u| 30.0 * u).collect::<Vec<_>>(),
    );
    let reference = daily(
        elkhart(),
        2013,
        &noise(360, 4).iter().map(|u| 10.0 * u).collect::<Vec<_>>(),
    );
    let got = transfer(
        &source,
        &elkhart(),
        Some(&reference),
        &Recipe::default(),
        None,
    )
    .unwrap();
    let top = reference
        .records
        .iter()
        .filter_map(|r| r.speed)
        .fold(0.0, f64::max);
    let most = got
        .series
        .records
        .iter()
        .filter_map(|r| r.speed)
        .fold(0.0, f64::max);
    assert!(most <= top, "{most} past {top}");
    assert!(got.table.held_at_top > 0 && got.table.held_at_top < 200);
    assert!(
        got.notices
            .iter()
            .any(|n| n.contains("held at its strongest"))
    );
    // A missing speed stays missing.
    let mut gappy = source.clone();
    gappy.records[5].speed = None;
    let got = transfer(
        &gappy,
        &elkhart(),
        Some(&reference),
        &Recipe::default(),
        None,
    )
    .unwrap();
    assert_eq!(got.series.records[5].speed, None);
    assert_eq!(got.table.mapped, 3599);
}

#[test]
fn rescaling_gives_the_references_mean_and_keeps_the_shape() {
    let source = daily(
        dodge(),
        1935,
        &noise(720, 5)
            .iter()
            .map(|u| 3.0 + 4.0 * u)
            .collect::<Vec<_>>(),
    );
    let reference = daily(
        elkhart(),
        2013,
        &noise(720, 6)
            .iter()
            .map(|u| 5.0 + 9.0 * u)
            .collect::<Vec<_>>(),
    );
    let recipe = Recipe {
        speed: Speed::Rescale { by_month: true },
        ..Recipe::default()
    };
    let got = transfer(&source, &elkhart(), Some(&reference), &recipe, None).unwrap();
    let factors = got.table.factors.unwrap();
    for month in 1..=12u32 {
        let (after, to) = (got.series.speeds_in(month), reference.speeds_in(month));
        assert!((mean(&after) / mean(&to) - 1.0).abs() < 1e-12);
        // The shape is the source's: every speed by the same factor.
        let before = source.speeds_in(month);
        for (a, b) in after.iter().zip(&before) {
            assert!((a / b - factors[(month - 1) as usize]).abs() < 1e-12);
        }
    }
    // One factor for the whole record.
    let recipe = Recipe {
        speed: Speed::Rescale { by_month: false },
        ..Recipe::default()
    };
    let got = transfer(&source, &elkhart(), Some(&reference), &recipe, None).unwrap();
    let factors = got.table.factors.unwrap();
    assert!(factors.iter().all(|f| *f == factors[0]));
    let all = |s: &Series| s.records.iter().filter_map(|r| r.speed).collect::<Vec<_>>();
    assert!((mean(&all(&got.series)) / mean(&all(&reference)) - 1.0).abs() < 1e-12);
    assert!(!got.table.by_month);
}

#[test]
fn directions_are_kept_turned_or_mapped() {
    let source = daily(dodge(), 1935, &noise(360, 7));
    let raw = Recipe {
        speed: Speed::Raw,
        ..Recipe::default()
    };
    // A raw copy with kept directions needs no reference and changes nothing but the place.
    let got = transfer(&source, &elkhart(), None, &raw, None).unwrap();
    assert_eq!(got.series.records, source.records);
    assert_eq!((got.table.method, got.table.direction), ("raw", "kept"));
    assert_eq!(got.table.reference, None);
    // Turned by an angle, through north.
    let turned = Recipe {
        direction: Direction::Rotated { degrees: -45.0 },
        ..raw
    };
    let got = transfer(&source, &elkhart(), None, &turned, None).unwrap();
    for (a, b) in got.series.records.iter().zip(&source.records) {
        let want = (b.direction.unwrap() - 45.0).rem_euclid(360.0);
        assert_eq!(a.direction, Some(want));
        assert!((0.0..360.0).contains(&a.direction.unwrap()));
    }
    assert!(
        got.notices
            .iter()
            .any(|n| n.contains("turned by -45 degrees"))
    );
    // Mapped onto a reference whose winds are all from the south-west quarter.
    let mut reference = daily(elkhart(), 2013, &noise(720, 8));
    for (i, record) in reference.records.iter_mut().enumerate() {
        record.direction = Some(180.0 + (i % 90) as f64);
    }
    let mapped = Recipe {
        direction: Direction::RoseMapped,
        ..raw
    };
    let got = transfer(&source, &elkhart(), Some(&reference), &mapped, None).unwrap();
    assert!(
        got.series
            .records
            .iter()
            .all(|r| (180.0..270.0).contains(&r.direction.unwrap()))
    );
    assert!(got.notices.iter().any(|n| n.contains("what-if")));
    assert_eq!(got.table.reference, Some(elkhart()));
}

#[test]
fn what_a_transfer_needs_and_refuses() {
    let source = daily(dodge(), 1935, &noise(360, 9));
    let message = |reference: Option<&Series>, recipe: &Recipe| {
        transfer(&source, &elkhart(), reference, recipe, None)
            .unwrap_err()
            .to_string()
    };
    assert!(message(None, &Recipe::default()).contains("near the target"));
    // Twenty values a month are too few to stand for a distribution.
    let mut thin = daily(elkhart(), 2013, &noise(360, 10));
    let mut day = 0;
    thin.records.retain(|_| {
        day += 1;
        (day - 1) % 30 < 20
    });
    let text = message(Some(&thin), &Recipe::default());
    assert!(
        text.contains("January") && text.contains("at least 30"),
        "{text}"
    );
    let empty = Series::new(dodge(), 10.0);
    assert!(transfer(&empty, &elkhart(), None, &Recipe::default(), None).is_err());
    let wild = Recipe {
        speed: Speed::Raw,
        direction: Direction::Rotated { degrees: f64::NAN },
        ..Recipe::default()
    };
    assert!(message(None, &wild).contains("degrees"));
}

#[test]
fn the_notices_say_what_was_done_in_plain_words() {
    let source = daily(dodge(), 1935, &noise(720, 11));
    let reference = daily(elkhart(), 2013, &noise(3600, 12));
    let got = transfer(
        &source,
        &elkhart(),
        Some(&reference),
        &Recipe::default(),
        None,
    )
    .unwrap();
    assert_eq!(got.notices.len(), 2, "{:#?}", got.notices);
    assert!(got.notices[0].starts_with("Dodge City's winds, reshaped to match"));
    assert_eq!(
        got.notices[1],
        "Not a record of this place: Dodge City is about 190 km (120 miles) from Elkhart; its \
             winds are those of 1935 to 1936, matched to the record of 2013 to 2022 at Elkhart."
    );
    let raw = Recipe {
        speed: Speed::Raw,
        ..Recipe::default()
    };
    let got = transfer(&source, &elkhart(), None, &raw, None).unwrap();
    assert!(got.notices[0].contains("not what it did here"));
    // Far apart, and across a range.
    let denver = Place::new("Denver", 39.74, -104.99);
    let ground = [760.0, 900.0, 1500.0, 2400.0, 1700.0, 1610.0];
    let got = transfer(&source, &denver, None, &raw, Some(&ground)).unwrap();
    assert!(got.table.distance_km > 300.0);
    assert!(
        got.notices
            .iter()
            .any(|n| n.contains("more than 300 km apart"))
    );
    assert!(got.notices.iter().any(|n| n.contains("790 m higher")));
    // Level ground between brings no ridge warning.
    let got = transfer(
        &source,
        &elkhart(),
        None,
        &raw,
        Some(&[760.0, 900.0, 1100.0]),
    )
    .unwrap();
    assert_eq!(got.table.ridge_m, Some(0.0));
    assert!(!got.notices.iter().any(|n| n.contains("higher than both")));
    assert_eq!(distance_text(4.4), "about 4 km (3 miles)");
    assert_eq!(distance_text(1234.0), "about 1200 km (770 miles)");
}

#[test]
fn the_table_goes_into_the_dictionary() {
    let source = daily(dodge(), 1935, &noise(360, 13));
    let reference = daily(elkhart(), 2013, &noise(720, 14));
    let recipe = Recipe {
        speed: Speed::Rescale { by_month: true },
        direction: Direction::Rotated { degrees: 22.5 },
        ..Recipe::default()
    };
    let got = transfer(&source, &elkhart(), Some(&reference), &recipe, None).unwrap();
    let text = got.table.to_toml();
    assert!(text.starts_with("[transfer]\nmethod = \"rescale\"\nby_month = true\n"));
    for line in [
        "direction = \"rotated\"",
        "rotated_degrees = 22.5",
        "source = \"Dodge City\"",
        "source_latitude = 37.77",
        "source_years = [1935, 1935]",
        "target = \"Elkhart\"",
        "target_longitude = -101.9",
        "reference = \"Elkhart\"",
        "reference_years = [2013, 2014]",
        "mapped = 360",
        "held_at_top = 0",
        "not_a_record_of_this_place = true",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in\n{text}"
        );
    }
    assert!(
        text.lines()
            .any(|l| l.starts_with("factors = [") && l.matches(',').count() == 11)
    );
    assert!(text.lines().any(|l| l.starts_with("distance_km = 19")));
    // Every line is `key = value`, and strings are escaped.
    assert!(text.lines().skip(1).all(|l| l.contains(" = ")));
    assert_eq!(toml_string("a \"b\"\\\n"), "\"a \\\"b\\\"\\\\\\n\"");
    assert_eq!(toml_float(3.0), "3.0");
    assert_eq!(toml_float(-0.25), "-0.25");
    assert_eq!(with_speed(&source.records[0], 4.0).speed, Some(4.0));
}
