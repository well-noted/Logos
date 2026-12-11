//! Aoristic sums: spreading each site's possible date range evenly over time bins and adding the
//! probability that falls in each bin (`aoristic_sum`).
//!
//! A site dated only to a range (say 500 to 700) contributes one unit of probability, spread
//! evenly over the range, so a bin that holds a quarter of the range gets a quarter. Summing
//! over sites gives the expected number of sites in each bin. The inputs are checked and a bad
//! one gives `None` rather than a wrong sum. The page for users is `docs/aoristic-analysis.md`.

/// A possible date range for one site, expressed in the same continuous time units as the bins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DateRange {
    pub start: f64,
    pub end: f64,
}

/// A time bin in which to accumulate aoristic probability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeBin {
    pub start: f64,
    pub end: f64,
}

/// Distributes one unit of probability for each date range over its possible dates and sums the
/// probability falling in each time bin.
///
/// Each site's contribution to a bin is `overlap(range, bin) / (end - start)` (Ratcliffe 2000,
/// *International Journal of Geographical Information Science* 14(7); Crema 2012, *Journal of
/// Archaeological Method and Theory* 19).
///
/// Ranges are uniform and continuous. A range with equal endpoints is treated as an exact date
/// and contributes one to the bin containing that date. Bins are half-open `[start, end)`; only
/// the last bin's end is inclusive, for exact dates. The bins must be sorted and must not
/// overlap (gaps are allowed), so no site is counted twice and the last bin's end is the
/// largest endpoint; otherwise `None` is returned. Probability lying outside every bin is
/// discarded, so the total can be less than `ranges.len()`. `None` is also returned for
/// non-finite bounds, an inverted range, or a width too large to represent.
pub fn aoristic_sum(ranges: &[DateRange], bins: &[TimeBin]) -> Option<Vec<f64>> {
    if ranges
        .iter()
        .any(|range| !valid_range(range.start, range.end))
        || bins.iter().any(|bin| !valid_bin(bin.start, bin.end))
        || bins.windows(2).any(|pair| pair[0].end > pair[1].start)
    {
        return None;
    }

    let mut sums = vec![0.0; bins.len()];
    for range in ranges {
        if range.start == range.end {
            if let Some((index, _)) = bins.iter().enumerate().find(|&(index, bin)| {
                (range.start >= bin.start && range.start < bin.end)
                    || (index + 1 == bins.len() && range.start == bin.end)
            }) {
                sums[index] += 1.0;
            }
            continue;
        }

        let width = range.end - range.start;
        for (index, bin) in bins.iter().enumerate() {
            let overlap = (range.end.min(bin.end) - range.start.max(bin.start)).max(0.0);
            sums[index] += overlap / width;
        }
    }
    Some(sums)
}

fn valid_range(start: f64, end: f64) -> bool {
    start.is_finite() && end.is_finite() && start <= end && (end - start).is_finite()
}

fn valid_bin(start: f64, end: f64) -> bool {
    start.is_finite() && end.is_finite() && start < end && (end - start).is_finite()
}

#[cfg(test)]
mod tests {
    use super::{DateRange, TimeBin, aoristic_sum};

    #[test]
    fn sums_hand_computed_uniform_overlaps() {
        // Aoristic sum as defined by Ratcliffe (2000). For [0, 10], [2, 6] and [8, 12] in bins
        // [0, 5], [5, 10], [10, 15], the overlap fractions are (5/10, 5/10, 0), (3/4, 1/4, 0)
        // and (0, 2/4, 2/4), which sum to (1.25, 1.25, 0.5).
        let ranges = [
            DateRange {
                start: 0.0,
                end: 10.0,
            },
            DateRange {
                start: 2.0,
                end: 6.0,
            },
            DateRange {
                start: 8.0,
                end: 12.0,
            },
        ];
        let bins = [
            TimeBin {
                start: 0.0,
                end: 5.0,
            },
            TimeBin {
                start: 5.0,
                end: 10.0,
            },
            TimeBin {
                start: 10.0,
                end: 15.0,
            },
        ];

        let sums = aoristic_sum(&ranges, &bins).unwrap();
        assert_eq!(sums, vec![1.25, 1.25, 0.5]);
    }

    #[test]
    fn exact_dates_are_assigned_once() {
        // The date 10 is the start of the second bin and the (excluded) end of the first.
        let range = [DateRange {
            start: 10.0,
            end: 10.0,
        }];
        let bins = [
            TimeBin {
                start: 0.0,
                end: 10.0,
            },
            TimeBin {
                start: 10.0,
                end: 20.0,
            },
        ];

        assert_eq!(aoristic_sum(&range, &bins), Some(vec![0.0, 1.0]));
    }

    #[test]
    fn mass_outside_the_bins_is_discarded_and_edges_are_handled() {
        let bins = [
            TimeBin {
                start: 0.0,
                end: 10.0,
            },
            TimeBin {
                start: 10.0,
                end: 20.0,
            },
        ];
        // [-5, 5] is uniform over width 10; half of it (-5 to 0) lies before the first bin.
        let partly_outside = [DateRange {
            start: -5.0,
            end: 5.0,
        }];
        assert_eq!(aoristic_sum(&partly_outside, &bins), Some(vec![0.5, 0.0]));
        // An exact date on the last bin's upper edge is counted in that bin; one outside every
        // bin is not counted at all.
        let on_the_edge = [DateRange {
            start: 20.0,
            end: 20.0,
        }];
        assert_eq!(aoristic_sum(&on_the_edge, &bins), Some(vec![0.0, 1.0]));
        let beyond = [DateRange {
            start: 25.0,
            end: 25.0,
        }];
        assert_eq!(aoristic_sum(&beyond, &bins), Some(vec![0.0, 0.0]));
        // One range, one bin: the whole range sits inside it.
        let one = [DateRange {
            start: 2.0,
            end: 4.0,
        }];
        assert_eq!(aoristic_sum(&one, &bins[..1]), Some(vec![1.0]));
    }

    #[test]
    fn unsorted_overlapping_or_huge_input_is_refused() {
        let range = [DateRange {
            start: 1.0,
            end: 2.0,
        }];
        let bin = |start: f64, end: f64| TimeBin { start, end };
        // Out of order, and overlapping.
        assert!(aoristic_sum(&range, &[bin(10.0, 20.0), bin(0.0, 10.0)]).is_none());
        assert!(aoristic_sum(&range, &[bin(0.0, 10.0), bin(5.0, 15.0)]).is_none());
        // A gap between bins is allowed.
        assert_eq!(
            aoristic_sum(&range, &[bin(0.0, 10.0), bin(20.0, 30.0)]),
            Some(vec![1.0, 0.0])
        );
        // A width that overflows would give inf / inf.
        let huge = [DateRange {
            start: -1.0e308,
            end: 1.0e308,
        }];
        assert!(aoristic_sum(&huge, &[bin(0.0, 10.0)]).is_none());
    }

    #[test]
    fn rejects_invalid_bounds() {
        assert!(
            aoristic_sum(
                &[DateRange {
                    start: 2.0,
                    end: 1.0,
                }],
                &[]
            )
            .is_none()
        );
        assert!(
            aoristic_sum(
                &[],
                &[TimeBin {
                    start: 1.0,
                    end: f64::NAN,
                }]
            )
            .is_none()
        );
    }
}
