//! The draws NetLogo's random primitives take from the generator, and their order.
//!
//! The arithmetic of each draw is in [`crate::rng`]. Which draws a primitive makes is taken
//! from NetLogo's documentation where it says, and otherwise from research into how NetLogo
//! behaves. `tests/recorded.rs` checks these functions against the sequences
//! recorded from NetLogo 7.0.4; every recorded sequence they cover matches bit for bit.

use crate::rng::Draws;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RandomError {
    #[error(
        "{} is not in the allowable range for random seeds (-2147483648 to 2147483647)",
        crate::dump::number(*.0)
    )]
    SeedOutOfRange(f64),
    /// A number past 2^53 where NetLogo wants a whole number: the number as NetLogo writes it.
    #[error("{0} is too large to be represented exactly as an integer in NetLogo")]
    TooLarge(String),
    /// `n-of` or `up-to-n-of` (the name in capitals) was given a negative count.
    #[error("First input to {0} can't be negative.")]
    NegativeCount(&'static str),
    #[error("random-normal's second input can't be negative.")]
    NegativeSd,
    #[error("requested {requested} random items from only {available}")]
    TooFewItems { requested: usize, available: usize },
    #[error("Both inputs to RANDOM-GAMMA must be positive.")]
    GammaInputs,
}

/// The seed `random-seed` sets: the integer part of the number, which must fit a 32-bit
/// signed integer (NetLogo's dictionary), as the generator's 32 bits.
pub fn seed(number: f64) -> Result<u32, RandomError> {
    let whole = number.trunc();
    if !(-2_147_483_648.0..=2_147_483_647.0).contains(&whole) {
        return Err(RandomError::SeedOutOfRange(number));
    }
    Ok(whole as i32 as u32)
}

/// `random n`: a whole number from 0 up to but not including `n`; for a negative `n`, from 0
/// down to but not including `n`; 0 for 0 (NetLogo's dictionary). A fractional `n` is rounded
/// away from 0 to give the bound, so `random 2.5` reports 0, 1 or 2 and `random 0.5` draws
/// (as in NetLogo 7.0.4). One `nextLong` draw gives the result, with no draw
/// when the bound is 0. This matches the recorded values for bounds 100, 7, 2^31, 10^12 and
/// -50; the recordings have no fractional bound.
pub fn random(rng: &mut impl Draws, n: f64) -> Result<f64, RandomError> {
    let bound = random_bound(n)?;
    Ok(match bound.signum() {
        1 => rng.next_long(bound) as f64,
        -1 => (-rng.next_long(-bound)) as f64,
        _ => 0.0,
    })
}

/// The bound `random n` draws below, or NetLogo 7.0.4's error, which comes before any draw: a
/// number beyond 2^53 either way is too large to be an exact integer (measured: 2^53 and
/// 9007199254740991.5 draw, 1e16 and -1e16 fail with `1.0E16 is too large to be represented
/// exactly as an integer in NetLogo`). A fractional `n` is rounded away
/// from 0.
pub fn random_bound(n: f64) -> Result<i64, RandomError> {
    const TWO_53: f64 = 9_007_199_254_740_992.0;
    if n.abs() > TWO_53 {
        return Err(RandomError::TooLarge(crate::dump::number(n)));
    }
    let whole = crate::prims::math::trunc(n);
    let mut bound = whole as i64;
    if n != whole {
        bound += if n > 0.0 { 1 } else { -1 };
    }
    Ok(bound)
}

/// The count `n-of` or `up-to-n-of` (`up_to`) takes from its first input: its whole part,
/// which must not be below 0; the error comes before any draw and before the second input's
/// length is looked at (NetLogo 7.0.4, measured: `n-of -1 []`, `n-of -1 no-turtles` and
/// `up-to-n-of -1 patches` fail, `n-of -0.5 [1 2]` is `[]`).
pub fn n_of_count(n: f64, up_to: bool) -> Result<usize, RandomError> {
    if n.trunc() < 0.0 {
        return Err(RandomError::NegativeCount(if up_to {
            "UP-TO-N-OF"
        } else {
            "N-OF"
        }));
    }
    Ok(n as usize)
}

/// `random-normal`'s check of its standard deviation, made after both inputs are worked out
/// and before any draw: below 0 is an error; -0.0 is not below 0 (NetLogo 7.0.4, measured).
pub fn normal_sd(sd: f64) -> Result<(), RandomError> {
    if sd < 0.0 {
        Err(RandomError::NegativeSd)
    } else {
        Ok(())
    }
}

/// `random-float n`: one `nextDouble` times `n`, so from 0 up to but not including `n`.
pub fn random_float(rng: &mut impl Draws, n: f64) -> f64 {
    rng.next_double() * n
}

/// `random-exponential mean`: `-mean * ln(nextDouble())`, with fdlibm's logarithm (Java's
/// `StrictMath.log`). This matches the recorded 1000 values for a mean of 2.
pub fn random_exponential(rng: &mut impl Draws, mean: f64) -> f64 {
    -mean * crate::strict::log(rng.next_double())
}

/// `random-poisson mean`: how many times `-ln(1 - nextDouble())` can be added before the sum
/// passes `mean` (exponential waiting times; the first draw is always made). This matches
/// the recorded 1000 values for a mean of 3.5.
pub fn random_poisson(rng: &mut impl Draws, mean: f64) -> f64 {
    let mut count = 0.0;
    let mut sum = -crate::strict::log(1.0 - rng.next_double());
    while sum <= mean {
        count += 1.0;
        sum -= crate::strict::log(1.0 - rng.next_double());
    }
    count
}

/// `random-normal mean sd`: `mean + sd * nextGaussian()`. A call that uses the kept second
/// value of a pair makes no draw.
pub fn random_normal(rng: &mut impl Draws, mean: f64, sd: f64) -> Result<f64, RandomError> {
    normal_sd(sd)?;
    Ok(mean + sd * rng.next_gaussian())
}

/// `random-gamma alpha lambda`: a gamma deviate of shape `alpha` and rate `lambda` (mean
/// `alpha / lambda`, NetLogo's dictionary), made for rate 1 and divided by `lambda`. Both must
/// be above 0, or nothing is drawn and the result is an error. In NetLogo 7.0.4 it
/// takes the deviate from the Colt library, which uses Ahrens and Dieter's published
/// algorithms: GS (1974) for `alpha` below 1 and GD (1982) from 1 up. The draws and their
/// order follow those publications; where a constant or a step could be read more than one
/// way, the reading here is the one NetLogo 7.0.4's recorded values show (`random.json`'s
/// `random-gamma` sequences). Logarithms and exponentials are fdlibm's.
pub fn random_gamma(rng: &mut impl Draws, alpha: f64, lambda: f64) -> Result<f64, RandomError> {
    if !(alpha > 0.0 && lambda > 0.0) {
        return Err(RandomError::GammaInputs);
    }
    let deviate = if alpha < 1.0 {
        gamma_below_one(rng, alpha)
    } else {
        gamma_from_one(rng, alpha)
    };
    Ok(deviate / lambda)
}

/// Algorithm GS, for `0 < alpha < 1`: a candidate from `b * u` with `b = 1 + alpha / e`, its
/// power `1 / alpha` below 1 and a logarithmic tail above, kept when a second uniform passes
/// the matching test; otherwise both draws are made again.
fn gamma_below_one(rng: &mut impl Draws, alpha: f64) -> f64 {
    use crate::strict::{exp, log};
    let b = 1.0 + 0.367_887_944_12 * alpha;
    loop {
        let p = b * rng.next_double();
        if p <= 1.0 {
            let x = exp(log(p) / alpha);
            if log(rng.next_double()) <= -x {
                return x;
            }
        } else {
            let x = -log((b - p) / alpha);
            if log(rng.next_double()) <= (alpha - 1.0) * log(x) {
                return x;
            }
        }
    }
}

/// Algorithm GD, for `alpha >= 1`: `x = (s + t/2)^2` with `s^2 = alpha - 1/2` and `t` a
/// standard normal deviate, accepted at once when `t >= 0` (the normal deviate is made by the
/// polar method, and only its first value is used: nothing is kept for `random-normal`), else
/// by a squeeze on a uniform, else by a quotient test on the same uniform; failing those, `t`
/// comes from a double exponential (an exponential deviate and a uniform for its sign) until
/// one passes a rejection test.
fn gamma_from_one(rng: &mut impl Draws, alpha: f64) -> f64 {
    use crate::strict::{exp, log};
    let s2 = alpha - 0.5;
    let s = s2.sqrt();
    let d = 32f64.sqrt() - 12.0 * s;

    let t = loop {
        let v1 = 2.0 * rng.next_double() - 1.0;
        let v2 = 2.0 * rng.next_double() - 1.0;
        let r = v1 * v1 + v2 * v2;
        if r <= 1.0 {
            break v1 * (-2.0 * log(r) / r).sqrt();
        }
    };
    let x = s + 0.5 * t;
    if t >= 0.0 {
        return x * x;
    }
    let u = rng.next_double();
    if d * u <= t * t * t {
        return x * x;
    }

    let gd = GdConstants::new(alpha, s, s2);
    if x > 0.0 && log(1.0 - u) <= gd.q(t) {
        return x * x;
    }
    loop {
        let e = -log(rng.next_double());
        let sign = 2.0 * rng.next_double() - 1.0;
        let t = if sign > 0.0 {
            gd.b + gd.si * e
        } else {
            gd.b - gd.si * e
        };
        if t <= -0.718_744_837_717_19 {
            continue;
        }
        let q = gd.q(t);
        if q <= 0.0 {
            continue;
        }
        let w = exp(q) - 1.0;
        if gd.c * sign.abs() <= w * exp(e - 0.5 * t * t) {
            let x = s + 0.5 * t;
            return x * x;
        }
    }
}

/// GD's constants for one `alpha`: `q0` from a polynomial in `1 / alpha`, and the double
/// exponential's centre `b`, spread `si` and bound `c` for the three ranges of `alpha`. Of
/// these, `b` and `c` in the lowest range are as NetLogo's recorded values show
/// (`0.463 + s - 0.178 s^2` and `0.195 / s - 0.079 + 0.016 s`).
struct GdConstants {
    s: f64,
    s2: f64,
    q0: f64,
    b: f64,
    si: f64,
    c: f64,
}

impl GdConstants {
    const Q: [f64; 7] = [
        0.041_666_69,
        0.020_831_48,
        0.008_011_91,
        0.001_441_21,
        -7.388e-5,
        2.4511e-4,
        2.424e-4,
    ];
    const A: [f64; 7] = [
        0.333_333_3,
        -0.250_003,
        0.200_006_2,
        -0.166_292_1,
        0.142_365_7,
        -0.136_717_7,
        0.123_379_5,
    ];

    fn new(alpha: f64, s: f64, s2: f64) -> GdConstants {
        let q0 = horner(&Self::Q, 1.0 / alpha);
        let (b, si, c) = if alpha <= 3.686 {
            (0.463 + s - 0.178 * s2, 1.235, 0.195 / s - 0.079 + 0.016 * s)
        } else if alpha <= 13.022 {
            (1.654 + 0.0076 * s2, 1.68 / s + 0.275, 0.062 / s + 0.024)
        } else {
            (1.77, 0.75, 0.1515 / s)
        };
        GdConstants {
            s,
            s2,
            q0,
            b,
            si,
            c,
        }
    }

    /// `ln(f(t) / g(t))` for the candidate `t`: a polynomial in `v = t / 2s` when `|v|` is at
    /// most 1/4, else the logarithm itself.
    fn q(&self, t: f64) -> f64 {
        let v = t / (self.s + self.s);
        if v.abs() <= 0.25 {
            self.q0 + 0.5 * t * t * horner(&Self::A, v)
        } else {
            self.q0 - self.s * t + 0.25 * t * t + (self.s2 + self.s2) * crate::strict::log(1.0 + v)
        }
    }
}

/// `c[0] x + c[1] x^2 + ...`, evaluated from the highest power down.
fn horner(c: &[f64], x: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, &k| acc * x + k) * x
}

/// `one-of`: the position of the chosen item among `len` items in their order (the agentset's
/// order, or the list's), from one `nextInt(len)`; `None`, with no draw, when there are none.
pub fn one_of(rng: &mut impl Draws, len: usize) -> Option<usize> {
    (len > 0).then(|| rng.next_int(bound(len)) as usize)
}

/// `n-of n`: the positions of `n` items chosen from `len`, in their order (NetLogo's dictionary
/// says a list's result keeps the input's order). Each item in turn is taken when
/// `nextInt(items left) < items still needed`, which is selection sampling (Knuth, The Art of
/// Computer Programming, Algorithm 3.4.2 S); the draws stop once `n` are taken. This matches
/// the recorded `n-of 3` from a list of 10 and `n-of 5` from 20 turtles. Choosing all the
/// items draws too, one `nextInt` per item (NetLogo 7.0.4's `n-of` of a whole agentset, measured
/// for 1 to 10 turtles, 3 dogs, 9 links and 6 patches: as many draws as members, the members in
/// their order); the callers make no draws where NetLogo makes none (a whole list, `up-to-n-of`
/// of at least the agentset's count).
pub fn n_of(rng: &mut impl Draws, n: usize, len: usize) -> Result<Vec<usize>, RandomError> {
    if n > len {
        return Err(RandomError::TooFewItems {
            requested: n,
            available: len,
        });
    }
    let mut chosen = Vec::with_capacity(n);
    let mut i = 0;
    while chosen.len() < n {
        if (rng.next_int(bound(len - i)) as usize) < n - chosen.len() {
            chosen.push(i);
        }
        i += 1;
    }
    Ok(chosen)
}

/// `n-of n` of an agentset of `len` members: the positions chosen, in the agentset's order.
/// One or two members are drawn directly, as NetLogo 7.0.4 draws them (measured on turtles,
/// a breed, links, patches and filtered sets of 1 to 37 members): one is `nextInt(len)`; two
/// are `nextInt(len)` and then `nextInt(len - 1)`, the second counted past the first. Three or
/// more are chosen as [`n_of`] chooses them (selection sampling), as lists are for any number.
pub fn n_of_agents(rng: &mut impl Draws, n: usize, len: usize) -> Result<Vec<usize>, RandomError> {
    if n > len {
        return Err(RandomError::TooFewItems {
            requested: n,
            available: len,
        });
    }
    match n {
        1 => Ok(vec![rng.next_int(bound(len)) as usize]),
        2 => {
            let first = rng.next_int(bound(len)) as usize;
            let mut second = rng.next_int(bound(len - 1)) as usize;
            if second >= first {
                second += 1;
            }
            Ok(if first < second {
                vec![first, second]
            } else {
                vec![second, first]
            })
        }
        _ => n_of(rng, n, len),
    }
}

/// The color and heading `create-turtles` and `sprout` give each new turtle: "random integer
/// headings and the color is randomly selected from the 14 primary colors" (NetLogo's
/// dictionary). The color is `5 + 10 * nextInt(14)`, then the heading `nextInt(360)`, which
/// matches the recorded `create-turtles 20`.
pub fn new_turtle_color_and_heading(rng: &mut impl Draws) -> (f64, f64) {
    let color = 5.0 + 10.0 * f64::from(rng.next_int(14));
    let heading = f64::from(rng.next_int(360));
    (color, heading)
}

/// The order in which `ask` and `of` visit an agentset's members: a Fisher-Yates shuffle made
/// one step at a time, so the draws come between the agents' own draws. Each step picks one
/// of the members not yet visited with `nextInt(members left)` and moves it to the front of
/// the rest; the last member needs no draw. The next member is fetched as soon as the current
/// one is handed out (before the current one runs). The order matches the recorded `ask` and
/// `of` orders of turtles and the `of` order of patches.
///
/// When an agent kills a member the walk hasn't visited yet, NetLogo 7.0.4 goes on in one of
/// two ways, as recorded in `tests/ask_deaths.rs`:
///
/// - **A set made for the occasion** (`with`, `turtle-set`, `n-of`, new agents; [`new`]): the
///   fetch steps past members already dead, so all those steps come before the current
///   member runs.
/// - **All turtles, all links, or a breed** ([`live`]): the fetch takes one step whatever the
///   member is; a dead member is passed over when its turn comes, with the step for the one
///   after it, so after the draws of the agent that ran before it.
///
/// [`new`]: ShuffledOrder::new
/// [`live`]: ShuffledOrder::live
#[derive(Debug, Clone)]
pub struct ShuffledOrder<T> {
    members: Vec<T>,
    position: usize,
    fetched: Option<T>,
    /// Whether the members are a whole kind of agent or a breed (passed over at their turn).
    live: bool,
}

impl<T: Copy> ShuffledOrder<T> {
    /// Starts the order of a set made for the occasion and fetches its first living member,
    /// which may draw.
    pub fn new(
        members: Vec<T>,
        rng: &mut impl Draws,
        alive: impl FnMut(T) -> bool,
    ) -> ShuffledOrder<T> {
        let mut order = ShuffledOrder {
            members,
            position: 0,
            fetched: None,
            live: false,
        };
        order.fetch_living(rng, alive);
        order
    }

    /// Starts the order of all turtles, all links or a breed, and fetches its first member,
    /// which may draw (every member is alive when the walk starts).
    pub fn live(members: Vec<T>, rng: &mut impl Draws) -> ShuffledOrder<T> {
        let mut order = ShuffledOrder {
            members,
            position: 0,
            fetched: None,
            live: true,
        };
        order.step(rng);
        order
    }

    /// How many members the order started with.
    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// The next member to visit, after which the one after it is fetched. In a [`live`]
    /// order a fetched member that has died is passed over here, each with the step for the
    /// one after it.
    ///
    /// [`live`]: ShuffledOrder::live
    #[inline(always)]
    pub fn next(&mut self, rng: &mut impl Draws, mut alive: impl FnMut(T) -> bool) -> Option<T> {
        if !self.live {
            let current = self.fetched.take()?;
            self.fetch_living(rng, alive);
            return Some(current);
        }
        loop {
            let current = self.fetched.take()?;
            self.step(rng);
            if alive(current) {
                return Some(current);
            }
        }
    }

    /// Steps until a living member is fetched, or none is left.
    #[inline(always)]
    fn fetch_living(&mut self, rng: &mut impl Draws, mut alive: impl FnMut(T) -> bool) {
        while self.position < self.members.len() {
            self.step(rng);
            if self.fetched.is_some_and(&mut alive) {
                return;
            }
            self.fetched = None;
        }
    }

    /// One step of the shuffle: the next member, from those not yet fetched (no draw for the
    /// last), alive or not.
    #[inline(always)]
    fn step(&mut self, rng: &mut impl Draws) {
        let len = self.members.len();
        let i = self.position;
        if i < len {
            if i + 1 < len {
                let pick = i + rng.next_int(bound(len - i)) as usize;
                self.members.swap(i, pick);
            }
            self.position += 1;
            self.fetched = Some(self.members[i]);
        }
    }
}

/// The draws of a [`ShuffledOrder`] of `n` members that visits them all, with no order made.
pub fn pass_over(rng: &mut impl Draws, n: usize) {
    for left in (2..=n).rev() {
        rng.next_int(bound(left));
    }
}

/// The whole order at once, for code that runs nothing between the members.
pub fn shuffled<T: Copy>(rng: &mut impl Draws, members: Vec<T>) -> Vec<T> {
    let mut order = ShuffledOrder::new(members, rng, |_| true);
    let mut out = Vec::new();
    while let Some(m) = order.next(rng, |_| true) {
        out.push(m);
    }
    out
}

fn bound(len: usize) -> i32 {
    i32::try_from(len).expect("more than 2^31 - 1 items")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::MersenneTwister;

    /// NetLogo 7.0.4's errors for `random`, `n-of`, `up-to-n-of` and `random-normal`, and that
    /// none of them draws before failing (measured).
    #[test]
    fn checks_fail_as_netlogo_does_before_any_draw() {
        let mut a = MersenneTwister::new(5);
        let text = |e: RandomError| e.to_string();
        assert_eq!(
            text(random(&mut a, 1e16).unwrap_err()),
            "1.0E16 is too large to be represented exactly as an integer in NetLogo"
        );
        assert_eq!(
            text(random(&mut a, -1e16).unwrap_err()),
            "-1.0E16 is too large to be represented exactly as an integer in NetLogo"
        );
        assert_eq!(
            text(random(&mut a, 1e300).unwrap_err()),
            "1.0E300 is too large to be represented exactly as an integer in NetLogo"
        );
        assert_eq!(
            text(random(&mut a, 1.7014208963629522e16).unwrap_err()),
            "1.7014208963629522E16 is too large to be represented exactly as an integer in NetLogo"
        );
        assert_eq!(
            text(random_normal(&mut a, 0.0, -1.0).unwrap_err()),
            "random-normal's second input can't be negative."
        );
        assert_eq!(
            text(random_normal(&mut a, 0.0, -1e-300).unwrap_err()),
            "random-normal's second input can't be negative."
        );
        assert_eq!(
            text(n_of_count(-1.0, false).unwrap_err()),
            "First input to N-OF can't be negative."
        );
        assert_eq!(
            text(n_of_count(-1.0, true).unwrap_err()),
            "First input to UP-TO-N-OF can't be negative."
        );
        // No draw was made by any of them.
        let mut b = MersenneTwister::new(5);
        assert_eq!(a.next_u32(), b.next_u32());
        // The edges that work: 2^53 either way, a fraction just below it, -0.0 as a deviation,
        // and a count above -1.
        let mut a = MersenneTwister::new(5);
        assert!(random(&mut a, 9_007_199_254_740_992.0).is_ok());
        assert!(random(&mut a, -9_007_199_254_740_992.0).is_ok());
        assert!(random(&mut a, 9_007_199_254_740_991.5).is_ok());
        assert_eq!(random_normal(&mut a, 0.0, -0.0).unwrap(), 0.0);
        assert_eq!(n_of_count(-0.5, false).unwrap(), 0);
        assert_eq!(n_of_count(1.5, true).unwrap(), 1);
    }

    #[test]
    fn seeds_take_the_integer_part_in_the_32_bit_range() {
        assert_eq!(seed(42.9), Ok(42));
        assert_eq!(seed(-1.5), Ok(u32::MAX));
        assert_eq!(seed(2_147_483_647.0), Ok(0x7fff_ffff));
        assert_eq!(seed(-2_147_483_648.0), Ok(0x8000_0000));
        assert!(seed(2_147_483_648.0).is_err());
        assert!(seed(-2_147_483_649.0).is_err());
    }

    #[test]
    fn random_uses_next_long_and_keeps_the_sign() {
        let mut a = MersenneTwister::new(42);
        let mut b = MersenneTwister::new(42);
        for _ in 0..50 {
            assert_eq!(random(&mut a, 100.0).unwrap(), b.next_long(100) as f64);
        }
        // A fractional bound is rounded away from 0: -10.7 allows 0 down to -10.
        let mut a = MersenneTwister::new(1);
        let mut b = MersenneTwister::new(1);
        for _ in 0..50 {
            let r = random(&mut a, -10.7).unwrap();
            assert_eq!(r, -(b.next_long(11) as f64));
            assert!(r <= 0.0 && r > -10.7 && r.to_bits() != (-0.0f64).to_bits());
        }
        // `random 0.9` can only report 0 but draws; `random 0` doesn't draw.
        let mut a = MersenneTwister::new(5);
        let mut b = MersenneTwister::new(5);
        assert_eq!(random(&mut a, 0.9).unwrap(), 0.0);
        b.next_long(1);
        assert_eq!(a.next_u32(), b.next_u32());
        let mut a = MersenneTwister::new(5);
        assert_eq!(random(&mut a, 0.0).unwrap(), 0.0);
        assert_eq!(a.next_u32(), MersenneTwister::new(5).next_u32());
        assert!(random(&mut a, 1e19).is_err());
    }

    #[test]
    fn random_float_and_normal_scale_one_draw() {
        let mut a = MersenneTwister::new(42);
        let mut b = MersenneTwister::new(42);
        assert_eq!(random_float(&mut a, 10.0), b.next_double() * 10.0);
        assert_eq!(
            random_normal(&mut a, 3.0, 2.0).unwrap(),
            3.0 + 2.0 * b.next_gaussian()
        );
        assert_eq!(
            random_normal(&mut a, 3.0, 2.0).unwrap(),
            3.0 + 2.0 * b.next_gaussian()
        );
        assert_eq!(a.next_u32(), b.next_u32());
    }

    #[test]
    fn gamma_refuses_inputs_at_or_below_zero_without_drawing() {
        let mut a = MersenneTwister::new(42);
        for (alpha, lambda) in [
            (0.0, 1.0),
            (1.0, 0.0),
            (-1.0, 1.0),
            (1.0, -2.0),
            (f64::NAN, 1.0),
        ] {
            assert_eq!(
                random_gamma(&mut a, alpha, lambda),
                Err(RandomError::GammaInputs)
            );
        }
        assert_eq!(a.next_u32(), MersenneTwister::new(42).next_u32());
    }

    #[test]
    fn gamma_has_the_mean_and_variance_of_its_shape_and_rate() {
        let mut rng = MersenneTwister::new(3);
        for (alpha, lambda) in [(0.3, 1.0), (1.0, 2.0), (2.5, 0.5), (8.0, 1.0), (40.0, 4.0)] {
            let n = 40_000;
            let xs: Vec<f64> = (0..n)
                .map(|_| random_gamma(&mut rng, alpha, lambda).unwrap())
                .collect();
            let mean = xs.iter().sum::<f64>() / n as f64;
            let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
            let (m, v) = (alpha / lambda, alpha / (lambda * lambda));
            assert!(
                (mean - m).abs() < 0.03 * m,
                "mean {mean} for {alpha}, {lambda}"
            );
            assert!(
                (var - v).abs() < 0.08 * v,
                "variance {var} for {alpha}, {lambda}"
            );
            assert!(xs.iter().all(|&x| x >= 0.0));
        }
    }

    #[test]
    fn gamma_keeps_no_normal_value_for_random_normal() {
        // Its normal deviate uses the first value of a pair and keeps nothing.
        let mut a = MersenneTwister::new(42);
        for _ in 0..100 {
            random_gamma(&mut a, 5.0, 1.0).unwrap();
        }
        assert!(!a.kept_normal().kept);
    }

    #[test]
    fn one_of_draws_only_when_there_is_something_to_choose() {
        let mut a = MersenneTwister::new(42);
        assert_eq!(one_of(&mut a, 0), None);
        assert_eq!(one_of(&mut a, 100), Some(71));
        assert_eq!(one_of(&mut a, 1), Some(0));
    }

    #[test]
    fn n_of_keeps_the_input_order_and_stops_drawing_when_done() {
        let mut a = MersenneTwister::new(42);
        let picked = n_of(&mut a, 3, 10).unwrap();
        assert_eq!(picked.len(), 3);
        assert!(picked.windows(2).all(|w| w[0] < w[1]) && picked[2] < 10);
        // The same choice made by hand: one draw per item looked at, up to the last one taken.
        let mut b = MersenneTwister::new(42);
        let mut by_hand = Vec::new();
        let mut i = 0;
        while by_hand.len() < 3 {
            if (b.next_int(10 - i as i32) as usize) < 3 - by_hand.len() {
                by_hand.push(i);
            }
            i += 1;
        }
        assert_eq!(picked, by_hand);
        assert_eq!(a.next_u32(), b.next_u32());
        // All of them: one draw per item, as NetLogo's n-of of a whole agentset; none of them:
        // no draw.
        let mut c = MersenneTwister::new(42);
        assert_eq!(n_of(&mut c, 4, 4).unwrap(), [0, 1, 2, 3]);
        assert_eq!(n_of(&mut c, 0, 4).unwrap(), Vec::<usize>::new());
        let mut d = MersenneTwister::new(42);
        for left in (1..=4).rev() {
            d.next_int(left);
        }
        assert_eq!(c.next_u32(), d.next_u32());
        assert!(n_of(&mut c, 5, 4).is_err());
    }

    #[test]
    fn one_or_two_agents_are_drawn_directly() {
        for len in 1..=14usize {
            for seed in 0..20 {
                let mut a = MersenneTwister::new(seed);
                let mut b = MersenneTwister::new(seed);
                assert_eq!(
                    n_of_agents(&mut a, 1, len).unwrap(),
                    [b.next_int(len as i32) as usize]
                );
                assert_eq!(a.next_u32(), b.next_u32());
                if len >= 2 {
                    let (mut a, mut b) = (MersenneTwister::new(seed), MersenneTwister::new(seed));
                    let picked = n_of_agents(&mut a, 2, len).unwrap();
                    let first = b.next_int(len as i32) as usize;
                    let mut second = b.next_int(len as i32 - 1) as usize;
                    if second >= first {
                        second += 1;
                    }
                    let mut want = vec![first, second];
                    want.sort_unstable();
                    assert_eq!(picked, want);
                    assert_eq!(a.next_u32(), b.next_u32());
                }
                if len >= 3 {
                    let (mut a, mut b) = (MersenneTwister::new(seed), MersenneTwister::new(seed));
                    assert_eq!(
                        n_of_agents(&mut a, 3, len).unwrap(),
                        n_of(&mut b, 3, len).unwrap()
                    );
                    assert_eq!(a.next_u32(), b.next_u32());
                }
            }
        }
        let mut a = MersenneTwister::new(1);
        assert_eq!(n_of_agents(&mut a, 0, 5).unwrap(), Vec::<usize>::new());
        assert_eq!(a.next_u32(), MersenneTwister::new(1).next_u32());
        assert!(n_of_agents(&mut a, 3, 2).is_err());
    }

    #[test]
    fn n_of_is_uniform_over_subsets() {
        // Every 2 of 4 is chosen about equally often.
        let mut rng = MersenneTwister::new(11);
        let mut counts = std::collections::BTreeMap::new();
        for _ in 0..60_000 {
            *counts.entry(n_of(&mut rng, 2, 4).unwrap()).or_insert(0) += 1;
        }
        assert_eq!(counts.len(), 6);
        assert!(
            counts.values().all(|&c| (9_500..10_500).contains(&c)),
            "{counts:?}"
        );
    }

    #[test]
    fn shuffled_order_draws_one_step_ahead_and_skips_the_dead() {
        // Four members: draws nextInt(4), nextInt(3), nextInt(2), and none for the last.
        let mut a = MersenneTwister::new(42);
        let order = shuffled(&mut a, vec![10, 11, 12, 13]);
        let mut b = MersenneTwister::new(42);
        let mut members = vec![10, 11, 12, 13];
        for i in 0..3 {
            let pick = i + b.next_int(4 - i as i32) as usize;
            members.swap(i, pick);
        }
        assert_eq!(order, members);
        assert_eq!(a.next_u32(), b.next_u32());

        // The second member is fetched (and drawn for) before the first is visited.
        let mut a = MersenneTwister::new(42);
        let mut order = ShuffledOrder::new(vec![1, 2, 3], &mut a, |_| true);
        let first = order.next(&mut a, |_| true).unwrap();
        let mut b = MersenneTwister::new(42);
        b.next_int(3);
        b.next_int(2);
        assert_eq!(a.clone().next_u32(), b.next_u32());
        // A member that died before it was fetched is passed over.
        let dead = order.members[2];
        let mut rest = Vec::new();
        while let Some(m) = order.next(&mut a, |m| m != dead) {
            rest.push(m);
        }
        assert!(!rest.contains(&dead) && !rest.contains(&first));
        assert_eq!(rest.len(), 1);
    }

    #[test]
    fn a_dead_member_of_a_live_order_is_passed_over_when_its_turn_comes() {
        // All turtles, five of them; the second fetched dies while the first runs, and the
        // first then draws once. The step past the dead one comes after that draw.
        let mut a = MersenneTwister::new(9);
        let mut order = ShuffledOrder::live(vec![0, 1, 2, 3, 4], &mut a);
        let first = order.next(&mut a, |_| true).unwrap();
        let dead = order.fetched.unwrap();
        let body = a.next_int(100);
        let second = order.next(&mut a, |m| m != dead).unwrap();
        let after = a.next_u32();

        let mut b = MersenneTwister::new(9);
        let mut members = [0, 1, 2, 3, 4];
        for i in 0..2 {
            let pick = i + b.next_int(5 - i as i32) as usize;
            members.swap(i, pick);
        }
        assert_eq!((first, dead), (members[0], members[1]));
        assert_eq!(body, b.next_int(100));
        for i in 2..4 {
            let pick = i + b.next_int(5 - i as i32) as usize;
            members.swap(i, pick);
        }
        assert_eq!(second, members[2]);
        assert_eq!(after, b.next_u32());
    }

    #[test]
    fn new_turtles_get_a_base_color_then_a_heading() {
        let mut a = MersenneTwister::new(42);
        let mut b = MersenneTwister::new(42);
        let (color, heading) = new_turtle_color_and_heading(&mut a);
        assert_eq!(color, 5.0 + 10.0 * f64::from(b.next_int(14)));
        assert_eq!(heading, f64::from(b.next_int(360)));
        assert!((5.0..=135.0).contains(&color) && color % 10.0 == 5.0);
    }

    /// How long a shuffled walk takes per member, as `ask` makes it (run by hand:
    /// `cargo test --release --lib shuffle_cost -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn shuffle_cost() {
        use crate::value::Agent;
        use crate::value::PatchId;
        let mut rng = crate::rng::Generator::new(1);
        for kind in ["agents", "ids"] {
            let start = crate::platform::Instant::now();
            let mut sum = 0u64;
            let rounds = 20_000;
            for _ in 0..rounds {
                if kind == "agents" {
                    let members: Vec<Agent> = (0..1089).map(|i| Agent::Patch(PatchId(i))).collect();
                    let mut order = ShuffledOrder::new(members, &mut rng, |_| true);
                    while let Some(Agent::Patch(p)) = order.next(&mut rng, |_| true) {
                        sum += u64::from(p.0);
                    }
                } else {
                    let members: Vec<u32> = (0..1089).collect();
                    let mut order = ShuffledOrder::new(members, &mut rng, |_| true);
                    while let Some(p) = order.next(&mut rng, |_| true) {
                        sum += u64::from(p);
                    }
                }
            }
            let ns = start.elapsed().as_nanos() as f64 / (rounds as f64 * 1089.0);
            println!("{kind}: {ns:.1} ns per member ({sum})");
        }
        // The draws alone: one output each, and one `next_int` with the shuffle's bounds.
        let rounds = 20_000;
        let start = crate::platform::Instant::now();
        let mut sum = 0u64;
        for _ in 0..rounds {
            for _ in 0..1089 {
                sum += u64::from(rng.next_u32());
            }
        }
        let ns = start.elapsed().as_nanos() as f64 / (rounds as f64 * 1089.0);
        println!("outputs: {ns:.1} ns each ({sum})");
        let start = crate::platform::Instant::now();
        let mut sum = 0u64;
        for _ in 0..rounds {
            for left in (2..=1089).rev() {
                sum += rng.next_int(left) as u64;
            }
        }
        let ns = start.elapsed().as_nanos() as f64 / (rounds as f64 * 1088.0);
        println!("next_int: {ns:.1} ns each ({sum})");
    }
}
