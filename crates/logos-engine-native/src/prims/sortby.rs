//! `sort-by`, in the order NetLogo 7.0.4 calls the user's predicate.
//!
//! A `sort-by` predicate is user code: it can draw random numbers, change variables or count its
//! calls, so a run only repeats NetLogo's seed for seed if the predicate is called in the same
//! places, the same number of times. NetLogo's `sort-by` is a stable merge sort of the family
//! Tim Peters described for Python (`listsort.txt`: runs found and, if short, extended by binary
//! insertion; runs merged by a stack rule with galloping), and builds its comparison from the
//! predicate `before` as
//!
//! ```text
//! compare(x, y) = if before(y, x) { 1 } else if before(x, y) { -1 } else { 0 }
//! ```
//!
//! (so the first call is `before(y, x)`, and a pair that is not ordered costs two calls). This
//! module is written from that published description and checked against what NetLogo 7.0.4
//! does: `tests/data/sort_by_recorded.json` holds the exact sequence of `before(a, b)` calls it
//! made for 95 lists (2 to 500 items, random, with ties, and in runs) and three predicates
//! (`<`, `>`, `<=`), and `tests/sort_by.rs` replays them. No NetLogo or JDK source was read.
//!
//! A merge sort that made one call per comparison, or a different number of them, would move the
//! random stream of any model whose predicate draws numbers (the Dust Bowl sister model's
//! `quarter-distance` takes the mean of an agentset, which draws).

use crate::eval::{Error, Machine, Result};

const MIN_MERGE: usize = 32;
const MIN_GALLOP: usize = 7;

/// The predicate: does `a` come before `b`?
pub(crate) type Before<'a, T> = &'a mut dyn FnMut(&T, &T, &mut Machine) -> Result<bool>;

/// The comparison NetLogo builds from the predicate, counting nothing and keeping no state.
struct Compare<'a, 'm, 'p, T> {
    machine: &'m mut Machine<'p>,
    before: Before<'a, T>,
}

impl<T> Compare<'_, '_, '_, T> {
    fn c(&mut self, x: &T, y: &T) -> Result<i32> {
        if (self.before)(y, x, self.machine)? {
            Ok(1)
        } else if (self.before)(x, y, self.machine)? {
            Ok(-1)
        } else {
            Ok(0)
        }
    }
}

/// `items` sorted by `before`, stably, calling it as NetLogo does.
pub(crate) fn sort_by<T: Clone>(
    machine: &mut Machine,
    items: Vec<T>,
    before: Before<'_, T>,
) -> Result<Vec<T>> {
    let n = items.len();
    if n < 2 {
        return Ok(items);
    }
    let mut cmp = Compare { machine, before };
    let mut s = Sorter {
        a: items,
        min_gallop: MIN_GALLOP,
        runs: Vec::new(),
    };
    if n < MIN_MERGE {
        let run = s.count_run(&mut cmp, 0, n)?;
        s.binary_sort(&mut cmp, 0, n, run)?;
        return Ok(s.a);
    }
    let min_run = min_run_length(n);
    let (mut lo, mut remaining) = (0usize, n);
    while remaining != 0 {
        let mut run = s.count_run(&mut cmp, lo, n)?;
        if run < min_run {
            let force = remaining.min(min_run);
            s.binary_sort(&mut cmp, lo, lo + force, lo + run)?;
            run = force;
        }
        s.runs.push((lo, run));
        s.merge_collapse(&mut cmp)?;
        lo += run;
        remaining -= run;
    }
    s.merge_force_collapse(&mut cmp)?;
    Ok(s.a)
}

fn min_run_length(mut n: usize) -> usize {
    let mut r = 0;
    while n >= MIN_MERGE {
        r |= n & 1;
        n >>= 1;
    }
    n + r
}

struct Sorter<T> {
    a: Vec<T>,
    min_gallop: usize,
    /// The stack of runs: where each starts and how long it is.
    runs: Vec<(usize, usize)>,
}

impl<T: Clone> Sorter<T> {
    /// The length of the run at `lo`, made ascending (a strictly descending run is reversed).
    fn count_run(
        &mut self,
        cmp: &mut Compare<'_, '_, '_, T>,
        lo: usize,
        hi: usize,
    ) -> Result<usize> {
        let mut run_hi = lo + 1;
        if run_hi == hi {
            return Ok(1);
        }
        let first = cmp.c(&self.a[run_hi], &self.a[lo])?;
        run_hi += 1;
        if first < 0 {
            while run_hi < hi && cmp.c(&self.a[run_hi], &self.a[run_hi - 1])? < 0 {
                run_hi += 1;
            }
            self.a[lo..run_hi].reverse();
        } else {
            while run_hi < hi && cmp.c(&self.a[run_hi], &self.a[run_hi - 1])? >= 0 {
                run_hi += 1;
            }
        }
        Ok(run_hi - lo)
    }

    /// Sorts `lo..hi` by binary insertion, `lo..start` being sorted already.
    fn binary_sort(
        &mut self,
        cmp: &mut Compare<'_, '_, '_, T>,
        lo: usize,
        hi: usize,
        mut start: usize,
    ) -> Result<()> {
        if start == lo {
            start += 1;
        }
        while start < hi {
            let pivot = self.a[start].clone();
            let (mut left, mut right) = (lo, start);
            while left < right {
                let mid = (left + right) >> 1;
                if cmp.c(&pivot, &self.a[mid])? < 0 {
                    right = mid;
                } else {
                    left = mid + 1;
                }
            }
            self.a[left..=start].rotate_right(1);
            self.a[left] = pivot;
            start += 1;
        }
        Ok(())
    }

    fn merge_collapse(&mut self, cmp: &mut Compare<'_, '_, '_, T>) -> Result<()> {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() as isize - 2;
            let len = |runs: &[(usize, usize)], k: isize| runs[k as usize].1;
            let r = &self.runs;
            if (n > 0 && len(r, n - 1) <= len(r, n) + len(r, n + 1))
                || (n > 1 && len(r, n - 2) <= len(r, n) + len(r, n - 1))
            {
                if len(r, n - 1) < len(r, n + 1) {
                    n -= 1;
                }
            } else if n < 0 || len(r, n) > len(r, n + 1) {
                break;
            }
            self.merge_at(cmp, n as usize)?;
        }
        Ok(())
    }

    fn merge_force_collapse(&mut self, cmp: &mut Compare<'_, '_, '_, T>) -> Result<()> {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() - 2;
            if n > 0 && self.runs[n - 1].1 < self.runs[n + 1].1 {
                n -= 1;
            }
            self.merge_at(cmp, n)?;
        }
        Ok(())
    }

    /// Merges the runs `i` and `i + 1`.
    fn merge_at(&mut self, cmp: &mut Compare<'_, '_, '_, T>, i: usize) -> Result<()> {
        let (mut base1, mut len1) = self.runs[i];
        let (base2, mut len2) = self.runs[i + 1];
        self.runs[i].1 = len1 + len2;
        if i + 3 == self.runs.len() {
            self.runs[i + 1] = self.runs[i + 2];
        }
        self.runs.pop();
        // Where the second run's first item goes in the first run: what is before it is in
        // place already.
        let key = self.a[base2].clone();
        let k = gallop_right(cmp, &key, &self.a, base1, len1, 0)?;
        base1 += k;
        len1 -= k;
        if len1 == 0 {
            return Ok(());
        }
        // And where the first run's last item goes in the second: what is after it is in place.
        let key = self.a[base1 + len1 - 1].clone();
        len2 = gallop_left(cmp, &key, &self.a, base2, len2, len2 - 1)?;
        if len2 == 0 {
            return Ok(());
        }
        if len1 <= len2 {
            self.merge_lo(cmp, base1, len1, base2, len2)
        } else {
            self.merge_hi(cmp, base1, len1, base2, len2)
        }
    }

    /// Merges two runs, the first no longer than the second, from the low end.
    fn merge_lo(
        &mut self,
        cmp: &mut Compare<'_, '_, '_, T>,
        base1: usize,
        mut len1: usize,
        base2: usize,
        mut len2: usize,
    ) -> Result<()> {
        let tmp: Vec<T> = self.a[base1..base1 + len1].to_vec();
        let (mut c1, mut c2, mut dest) = (0usize, base2, base1);
        self.a[dest] = self.a[c2].clone();
        dest += 1;
        c2 += 1;
        len2 -= 1;
        if len2 == 0 {
            self.a[dest..dest + len1].clone_from_slice(&tmp[c1..c1 + len1]);
            return Ok(());
        }
        if len1 == 1 {
            for k in 0..len2 {
                self.a[dest + k] = self.a[c2 + k].clone();
            }
            self.a[dest + len2] = tmp[c1].clone();
            return Ok(());
        }
        let mut min_gallop = self.min_gallop;
        'outer: loop {
            let (mut count1, mut count2) = (0usize, 0usize);
            loop {
                if cmp.c(&self.a[c2], &tmp[c1])? < 0 {
                    self.a[dest] = self.a[c2].clone();
                    dest += 1;
                    c2 += 1;
                    count2 += 1;
                    count1 = 0;
                    len2 -= 1;
                    if len2 == 0 {
                        break 'outer;
                    }
                } else {
                    self.a[dest] = tmp[c1].clone();
                    dest += 1;
                    c1 += 1;
                    count1 += 1;
                    count2 = 0;
                    len1 -= 1;
                    if len1 == 1 {
                        break 'outer;
                    }
                }
                if (count1 | count2) >= min_gallop {
                    break;
                }
            }
            loop {
                let key = self.a[c2].clone();
                count1 = gallop_right(cmp, &key, &tmp, c1, len1, 0)?;
                if count1 != 0 {
                    self.a[dest..dest + count1].clone_from_slice(&tmp[c1..c1 + count1]);
                    dest += count1;
                    c1 += count1;
                    len1 -= count1;
                    if len1 <= 1 {
                        break 'outer;
                    }
                }
                self.a[dest] = self.a[c2].clone();
                dest += 1;
                c2 += 1;
                len2 -= 1;
                if len2 == 0 {
                    break 'outer;
                }
                count2 = gallop_left(cmp, &tmp[c1], &self.a, c2, len2, 0)?;
                if count2 != 0 {
                    for k in 0..count2 {
                        self.a[dest + k] = self.a[c2 + k].clone();
                    }
                    dest += count2;
                    c2 += count2;
                    len2 -= count2;
                    if len2 == 0 {
                        break 'outer;
                    }
                }
                self.a[dest] = tmp[c1].clone();
                dest += 1;
                c1 += 1;
                len1 -= 1;
                if len1 == 1 {
                    break 'outer;
                }
                min_gallop = min_gallop.saturating_sub(1);
                if count1 < MIN_GALLOP && count2 < MIN_GALLOP {
                    break;
                }
            }
            min_gallop += 2;
        }
        self.min_gallop = min_gallop.max(1);
        if len1 == 1 {
            for k in 0..len2 {
                self.a[dest + k] = self.a[c2 + k].clone();
            }
            self.a[dest + len2] = tmp[c1].clone();
        } else if len1 == 0 {
            return Err(inconsistent());
        } else {
            self.a[dest..dest + len1].clone_from_slice(&tmp[c1..c1 + len1]);
        }
        Ok(())
    }

    /// Merges two runs, the first longer than the second, from the high end.
    fn merge_hi(
        &mut self,
        cmp: &mut Compare<'_, '_, '_, T>,
        base1: usize,
        mut len1: usize,
        base2: usize,
        mut len2: usize,
    ) -> Result<()> {
        let tmp: Vec<T> = self.a[base2..base2 + len2].to_vec();
        let mut c1 = (base1 + len1 - 1) as isize;
        let mut c2 = len2 as isize - 1;
        let mut dest = (base2 + len2 - 1) as isize;
        self.a[dest as usize] = self.a[c1 as usize].clone();
        dest -= 1;
        c1 -= 1;
        len1 -= 1;
        if len1 == 0 {
            let from = (dest - (len2 as isize - 1)) as usize;
            self.a[from..from + len2].clone_from_slice(&tmp[0..len2]);
            return Ok(());
        }
        if len2 == 1 {
            dest -= len1 as isize;
            c1 -= len1 as isize;
            for k in (0..len1).rev() {
                self.a[(dest + 1) as usize + k] = self.a[(c1 + 1) as usize + k].clone();
            }
            self.a[dest as usize] = tmp[c2 as usize].clone();
            return Ok(());
        }
        let mut min_gallop = self.min_gallop;
        'outer: loop {
            let (mut count1, mut count2) = (0usize, 0usize);
            loop {
                if cmp.c(&tmp[c2 as usize], &self.a[c1 as usize])? < 0 {
                    self.a[dest as usize] = self.a[c1 as usize].clone();
                    dest -= 1;
                    c1 -= 1;
                    count1 += 1;
                    count2 = 0;
                    len1 -= 1;
                    if len1 == 0 {
                        break 'outer;
                    }
                } else {
                    self.a[dest as usize] = tmp[c2 as usize].clone();
                    dest -= 1;
                    c2 -= 1;
                    count2 += 1;
                    count1 = 0;
                    len2 -= 1;
                    if len2 == 1 {
                        break 'outer;
                    }
                }
                if (count1 | count2) >= min_gallop {
                    break;
                }
            }
            loop {
                let key = tmp[c2 as usize].clone();
                count1 = len1 - gallop_right(cmp, &key, &self.a, base1, len1, len1 - 1)?;
                if count1 != 0 {
                    dest -= count1 as isize;
                    c1 -= count1 as isize;
                    len1 -= count1;
                    for k in (0..count1).rev() {
                        self.a[(dest + 1) as usize + k] = self.a[(c1 + 1) as usize + k].clone();
                    }
                    if len1 == 0 {
                        break 'outer;
                    }
                }
                self.a[dest as usize] = tmp[c2 as usize].clone();
                dest -= 1;
                c2 -= 1;
                len2 -= 1;
                if len2 == 1 {
                    break 'outer;
                }
                let key = self.a[c1 as usize].clone();
                count2 = len2 - gallop_left(cmp, &key, &tmp, 0, len2, len2 - 1)?;
                if count2 != 0 {
                    dest -= count2 as isize;
                    c2 -= count2 as isize;
                    len2 -= count2;
                    for k in 0..count2 {
                        self.a[(dest + 1) as usize + k] = tmp[(c2 + 1) as usize + k].clone();
                    }
                    if len2 <= 1 {
                        break 'outer;
                    }
                }
                self.a[dest as usize] = self.a[c1 as usize].clone();
                dest -= 1;
                c1 -= 1;
                len1 -= 1;
                if len1 == 0 {
                    break 'outer;
                }
                min_gallop = min_gallop.saturating_sub(1);
                if count1 < MIN_GALLOP && count2 < MIN_GALLOP {
                    break;
                }
            }
            min_gallop += 2;
        }
        self.min_gallop = min_gallop.max(1);
        if len2 == 1 {
            dest -= len1 as isize;
            c1 -= len1 as isize;
            for k in (0..len1).rev() {
                self.a[(dest + 1) as usize + k] = self.a[(c1 + 1) as usize + k].clone();
            }
            self.a[dest as usize] = tmp[c2 as usize].clone();
        } else if len2 == 0 {
            return Err(inconsistent());
        } else {
            let from = (dest - (len2 as isize - 1)) as usize;
            self.a[from..from + len2].clone_from_slice(&tmp[0..len2]);
        }
        Ok(())
    }
}

/// Where `key` goes among `arr[base..base + len]` (sorted): before the first item that is not
/// before it, found by galloping out from `hint`.
fn gallop_left<T: Clone>(
    cmp: &mut Compare<'_, '_, '_, T>,
    key: &T,
    arr: &[T],
    base: usize,
    len: usize,
    hint: usize,
) -> Result<usize> {
    let (len, hint) = (len as isize, hint as isize);
    let at = |k: isize| &arr[(base as isize + k) as usize];
    let (mut last_ofs, mut ofs) = (0isize, 1isize);
    if cmp.c(key, at(hint))? > 0 {
        let max_ofs = len - hint;
        while ofs < max_ofs && cmp.c(key, at(hint + ofs))? > 0 {
            last_ofs = ofs;
            ofs = (ofs << 1) + 1;
        }
        ofs = ofs.min(max_ofs);
        last_ofs += hint;
        ofs += hint;
    } else {
        let max_ofs = hint + 1;
        while ofs < max_ofs && cmp.c(key, at(hint - ofs))? <= 0 {
            last_ofs = ofs;
            ofs = (ofs << 1) + 1;
        }
        ofs = ofs.min(max_ofs);
        let tmp = last_ofs;
        last_ofs = hint - ofs;
        ofs = hint - tmp;
    }
    last_ofs += 1;
    while last_ofs < ofs {
        let m = last_ofs + ((ofs - last_ofs) >> 1);
        if cmp.c(key, at(m))? > 0 {
            last_ofs = m + 1;
        } else {
            ofs = m;
        }
    }
    Ok(ofs as usize)
}

/// Where `key` goes among `arr[base..base + len]` (sorted): after the last item that is not
/// after it, found by galloping out from `hint`.
fn gallop_right<T: Clone>(
    cmp: &mut Compare<'_, '_, '_, T>,
    key: &T,
    arr: &[T],
    base: usize,
    len: usize,
    hint: usize,
) -> Result<usize> {
    let (len, hint) = (len as isize, hint as isize);
    let at = |k: isize| &arr[(base as isize + k) as usize];
    let (mut last_ofs, mut ofs) = (0isize, 1isize);
    if cmp.c(key, at(hint))? < 0 {
        let max_ofs = hint + 1;
        while ofs < max_ofs && cmp.c(key, at(hint - ofs))? < 0 {
            last_ofs = ofs;
            ofs = (ofs << 1) + 1;
        }
        ofs = ofs.min(max_ofs);
        let tmp = last_ofs;
        last_ofs = hint - ofs;
        ofs = hint - tmp;
    } else {
        let max_ofs = len - hint;
        while ofs < max_ofs && cmp.c(key, at(hint + ofs))? >= 0 {
            last_ofs = ofs;
            ofs = (ofs << 1) + 1;
        }
        ofs = ofs.min(max_ofs);
        last_ofs += hint;
        ofs += hint;
    }
    last_ofs += 1;
    while last_ofs < ofs {
        let m = last_ofs + ((ofs - last_ofs) >> 1);
        if cmp.c(key, at(m))? < 0 {
            ofs = m;
        } else {
            last_ofs = m + 1;
        }
    }
    Ok(ofs as usize)
}

/// What NetLogo 7.0.4 reports when a merge finds the predicate has no consistent order: its sort
/// notices that a run it was sure had an item left has none (a `<=` predicate on a list of 32 or
/// more items with the biggest value repeated shows it). Recorded from NetLogo; the error can be
/// caught with `carefully`.
fn inconsistent() -> Error {
    Error::runtime("predicate is not a strictly-less-than or strictly-greater than relation")
}
