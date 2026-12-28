//! MT19937, the Mersenne Twister of Matsumoto and Nishimura (1998), written from the published
//! algorithm, with the derived draws NetLogo takes from it; and for parallel runs
//! Philox4x32-10, a counter-based generator, with the streams agents draw from.
//!
//! NetLogo's generator is the 32-bit MT19937. A seed sets the state the way the published
//! `init_genrand` does, so only the seed's low 32 bits count. Integers and doubles are made from
//! the 32-bit outputs the way Java's `java.util.Random` documents `next(bits)`, `nextInt(bound)`,
//! `nextDouble()` and `nextGaussian()`; `nextLong(bound)` is made the same way from two outputs.
//! Which of these each NetLogo primitive uses is in [`crate::random`]. All of them match the
//! sequences recorded from NetLogo 7.0.4 (`tests/recorded.rs`).
//!
//! The derived draws are those of [`Draws`], so they are made the same way from any source of
//! 32-bit outputs. The world draws from a [`Generator`]: the Mersenne Twister, except while an
//! agent runs its commands in a parallel ask, when it draws from an [`AgentStream`] of its own
//! (`crate::parallel`).

const N: usize = 624;
const M: usize = 397;
const MATRIX_A: u32 = 0x9908_b0df;
const UPPER_MASK: u32 = 0x8000_0000;
const LOWER_MASK: u32 = 0x7fff_ffff;

/// The draws NetLogo makes from a generator of 32-bit outputs.
pub trait Draws {
    /// The next 32-bit output.
    fn next_u32(&mut self) -> u32;

    /// The second normal value of the last pair, and whether `next_gaussian` hasn't used it.
    fn kept_normal(&mut self) -> &mut KeptNormal;

    /// Java's `next(bits)`: the top `bits` bits of one output, for `bits` from 1 to 32.
    #[inline]
    fn next_bits(&mut self, bits: u32) -> u32 {
        debug_assert!((1..=32).contains(&bits));
        self.next_u32() >> (32 - bits)
    }

    /// Java's `nextInt(bound)`: a whole number from 0 to `bound - 1`. A power of two takes the
    /// top bits of one output; any other bound takes 31 bits and draws again when they fall in
    /// the incomplete last block of `bound` values, so the result is uniform.
    ///
    /// Panics when `bound` is not positive; callers check first, as NetLogo's primitives do.
    #[inline]
    fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "next_int needs a positive bound, not {bound}");
        if (bound as u32).is_power_of_two() {
            return ((i64::from(bound) * i64::from(self.next_bits(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next_bits(31) as i32;
            let val = bits % bound;
            // Java's test: the sum overflows an int when `bits` is in the last, incomplete block.
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }

    /// `nextLong(bound)`: a whole number from 0 to `bound - 1`, made from two outputs `y` and
    /// `z`: the 64 bits with `y` on top and `z` below, shifted right by one, so 63 bits. Draws
    /// again on the incomplete last block, as `next_int` does. NetLogo 7.0.4's recorded
    /// `random` values show the two halves joined this way, with no carry from `z`'s top bit.
    ///
    /// Panics when `bound` is not positive.
    fn next_long(&mut self, bound: i64) -> i64 {
        assert!(bound > 0, "next_long needs a positive bound, not {bound}");
        loop {
            let y = u64::from(self.next_u32());
            let z = u64::from(self.next_u32());
            let bits = (((y << 32) | z) >> 1) as i64;
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }

    /// Java's `nextDouble()`: 53 bits, the top 26 of one output above the top 27 of the next,
    /// divided by 2^53, so from 0 up to but not including 1.
    fn next_double(&mut self) -> f64 {
        let high = u64::from(self.next_u32() >> 6);
        let low = u64::from(self.next_u32() >> 5);
        ((high << 27) + low) as f64 / (1u64 << 53) as f64
    }

    /// Java's `nextGaussian()`: the polar method. Pairs of doubles in the square from -1 to 1
    /// are drawn until one falls inside the unit circle (and not at its center); that pair
    /// gives two normal values, and the second is kept for the next call. The logarithm is
    /// fdlibm's ([`crate::strict::log`]), as Java's `StrictMath.log` is, so the values match
    /// bit for bit.
    fn next_gaussian(&mut self) -> f64 {
        let kept = self.kept_normal();
        if kept.kept {
            kept.kept = false;
            return f64::from_bits(kept.bits);
        }
        loop {
            let v1 = 2.0 * self.next_double() - 1.0;
            let v2 = 2.0 * self.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                let multiplier = (-2.0 * crate::strict::log(s) / s).sqrt();
                *self.kept_normal() = KeptNormal {
                    bits: (v2 * multiplier).to_bits(),
                    kept: true,
                };
                return v1 * multiplier;
            }
        }
    }
}

/// The second normal value of the last pair `next_gaussian` made (its bits), and whether it is
/// still to be used. As in Java, the value stays when it has been used or the seed is set; a
/// world file writes it either way (`export-world`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeptNormal {
    pub bits: u64,
    pub kept: bool,
}

/// The generator's state: 624 words, the position of the next output, and the second normal
/// value of the last pair.
#[derive(Clone, PartialEq, Eq)]
pub struct MersenneTwister {
    mt: Box<[u32; N]>,
    index: usize,
    next_gaussian: KeptNormal,
}

impl std::fmt::Debug for MersenneTwister {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MersenneTwister")
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

impl MersenneTwister {
    pub fn new(seed: u32) -> MersenneTwister {
        let mut g = MersenneTwister {
            mt: Box::new([0; N]),
            index: N,
            next_gaussian: KeptNormal::default(),
        };
        g.set_seed(seed);
        g
    }

    /// `init_genrand`. Like Java's `setSeed`, it also drops a kept normal value, which a world
    /// file then shows as 0.0 (NetLogo 7.0.4, measured).
    pub fn set_seed(&mut self, seed: u32) {
        self.mt[0] = seed;
        for i in 1..N {
            let prev = self.mt[i - 1];
            self.mt[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.index = N;
        self.next_gaussian = KeptNormal::default();
    }

    /// The state a world file keeps (`export-world`'s RANDOM STATE section, as NetLogo 7.0.4
    /// and 3.1 write it; `tests/world_files.rs` in the native bridge): a 0, the two words the
    /// twist chooses between (0 and 0x9908b0df), the position of the next output, the kept
    /// normal value and whether it is kept, then the 624 words. `None` when the text is not
    /// that.
    pub fn from_saved(text: &str) -> Option<MersenneTwister> {
        let mut words = text.split_whitespace();
        words.next()?;
        let choices = (words.next()?, words.next()?);
        if choices.0.parse::<i32>().ok()? != 0 || choices.1.parse::<i32>().ok()? as u32 != MATRIX_A
        {
            return None;
        }
        let index: usize = words.next()?.parse().ok()?;
        let normal: f64 = words.next()?.parse().ok()?;
        let kept: bool = words.next()?.parse().ok()?;
        let mut mt = Box::new([0; N]);
        for w in mt.iter_mut() {
            *w = words.next()?.parse::<i32>().ok()? as u32;
        }
        if index > N || words.next().is_some() {
            return None;
        }
        Some(MersenneTwister {
            mt,
            index,
            next_gaussian: KeptNormal {
                bits: normal.to_bits(),
                kept,
            },
        })
    }

    /// The state as a world file keeps it ([`MersenneTwister::from_saved`] reads it back): as
    /// NetLogo 7.0.4 writes it, the normal value as Java writes a double.
    pub fn saved(&self) -> String {
        let mut out = format!(
            "0 0 {} {} {} {}",
            MATRIX_A as i32,
            self.index,
            crate::dump::java_double(f64::from_bits(self.next_gaussian.bits)),
            self.next_gaussian.kept
        );
        for w in self.mt.iter() {
            out.push(' ');
            out.push_str(&(*w as i32).to_string());
        }
        out
    }

    /// Makes the next 624 words. They are updated in place and in order, so for the last 397
    /// words the word 397 places on (counting around the end) is already the new one, as in
    /// the published code.
    fn twist(&mut self) {
        // Word `i` from words `i`, `i + 1` and `i + M`, counting around the end: in three runs,
        // so no word needs a remainder to find the others.
        let mix = |upper: u32, lower: u32, far: u32| {
            let y = (upper & UPPER_MASK) | (lower & LOWER_MASK);
            far ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 }
        };
        let mt = &mut self.mt;
        for i in 0..N - M {
            mt[i] = mix(mt[i], mt[i + 1], mt[i + M]);
        }
        for i in N - M..N - 1 {
            mt[i] = mix(mt[i], mt[i + 1], mt[i + M - N]);
        }
        mt[N - 1] = mix(mt[N - 1], mt[0], mt[M - 1]);
        self.index = 0;
    }
}

impl Draws for MersenneTwister {
    /// The next 32-bit output (`genrand_int32`).
    #[inline]
    fn next_u32(&mut self) -> u32 {
        if self.index >= N {
            self.twist();
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    fn kept_normal(&mut self) -> &mut KeptNormal {
        &mut self.next_gaussian
    }
}

/// Philox4x32-10, the counter-based generator of Salmon, Moraes, Dror and Shaw ("Parallel
/// random numbers: as easy as 1, 2, 3", SC 2011), written from the paper: ten rounds turn a
/// 128-bit counter and a 64-bit key into 128 random bits. Each round multiplies two of the
/// counter's words by fixed constants and mixes the high and low halves of the products with
/// the other two words and the key; the key grows by two other constants between rounds. Any
/// counter can be computed without the ones before it, which is what lets agents on different
/// threads draw the same numbers as on one.
pub fn philox(counter: [u32; 4], key: [u32; 2]) -> [u32; 4] {
    const M0: u32 = 0xD251_1F53;
    const M1: u32 = 0xCD9E_8D57;
    const W0: u32 = 0x9E37_79B9;
    const W1: u32 = 0xBB67_AE85;
    let (mut c, mut k) = (counter, key);
    for round in 0..10 {
        if round > 0 {
            k = [k[0].wrapping_add(W0), k[1].wrapping_add(W1)];
        }
        let p0 = u64::from(M0) * u64::from(c[0]);
        let p1 = u64::from(M1) * u64::from(c[2]);
        c = [
            (p1 >> 32) as u32 ^ c[1] ^ k[0],
            p1 as u32,
            (p0 >> 32) as u32 ^ c[3] ^ k[1],
            p0 as u32,
        ];
    }
    c
}

/// What one agent draws from while it runs its commands in a parallel ask: Philox's outputs
/// for the ask's key ([`Generator::next_ask`]) and the counters (0, the agent), (1, the
/// agent), and so on, four outputs from each. The agent is three words ([`crate::parallel`]
/// says which), so no two agents of an ask share a stream, and an agent's numbers don't
/// depend on which thread runs it or on what the other agents drew.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentStream {
    key: [u32; 2],
    agent: [u32; 3],
    /// The counter's first word for the next four outputs. After 2^32 of them (2^34 draws by
    /// one agent in one ask) the stream would start again.
    block: u32,
    outputs: [u32; 4],
    /// How many of `outputs` have been used; 4 when they all have.
    used: usize,
    kept: KeptNormal,
}

impl AgentStream {
    pub fn new(key: [u32; 2], agent: [u32; 3]) -> AgentStream {
        AgentStream {
            key,
            agent,
            block: 0,
            outputs: [0; 4],
            used: 4,
            kept: KeptNormal::default(),
        }
    }
}

impl Draws for AgentStream {
    fn next_u32(&mut self) -> u32 {
        if self.used == 4 {
            let [a, b, c] = self.agent;
            self.outputs = philox([self.block, a, b, c], self.key);
            self.block = self.block.wrapping_add(1);
            self.used = 0;
        }
        let v = self.outputs[self.used];
        self.used += 1;
        v
    }

    fn kept_normal(&mut self) -> &mut KeptNormal {
        &mut self.kept
    }
}

/// What the world's random primitives draw from: the Mersenne Twister, or while an agent runs
/// its commands in a parallel ask, that agent's [`AgentStream`]. It also keeps what the asks'
/// keys are made from: the seed the twister was last given, and how many parallel asks have
/// started since. Copying a generator and putting it back (`with-local-randomness`, and
/// measuring a run) puts all of this back, all but the count of draws for
/// `with-local-randomness`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generator {
    twister: MersenneTwister,
    seed: u32,
    asks: u64,
    agent: Option<AgentStream>,
    /// How many times anything has been drawn from it, counting what was drawn inside
    /// `with-local-randomness` ([`Generator::put_back`] keeps the count): parallel mode's
    /// check that an ask's agents drew nothing ([`crate::parallel`]).
    drawn: u64,
}

impl Generator {
    pub fn new(seed: u32) -> Generator {
        Generator {
            twister: MersenneTwister::new(seed),
            seed,
            asks: 0,
            agent: None,
            drawn: 0,
        }
    }

    /// Puts back a copy taken earlier (`with-local-randomness`), keeping the count of draws.
    pub(crate) fn put_back(&mut self, saved: Generator) {
        let drawn = self.drawn;
        *self = saved;
        self.drawn = drawn;
    }

    /// How many times anything has been drawn from it.
    pub(crate) fn drawn(&self) -> u64 {
        self.drawn
    }

    /// `random-seed`: the twister starts again from the seed, and so do the asks' keys.
    pub fn set_seed(&mut self, seed: u32) {
        self.twister.set_seed(seed);
        self.seed = seed;
        self.asks = 0;
    }

    /// `import-world`: the twister takes the state a world file kept
    /// ([`MersenneTwister::from_saved`]). The asks' keys go on from the seed the model last
    /// set.
    pub fn set_twister(&mut self, twister: MersenneTwister) {
        self.twister = twister;
    }

    /// The twister's state as a world file keeps it ([`MersenneTwister::saved`]).
    pub fn saved(&self) -> String {
        self.twister.saved()
    }

    /// The key of the next parallel ask: Philox's first two outputs for the counter (the
    /// number of asks before it since the seed was set, the tick counter's 64 bits, or all
    /// ones before `reset-ticks`) and the key (the seed, 0). So the key depends on the seed,
    /// the tick and the ask, by design, and only on what the model's code did before.
    pub(crate) fn next_ask(&mut self, ticks: Option<f64>) -> [u32; 2] {
        let n = self.asks;
        self.asks += 1;
        let tick = ticks.map_or(u64::MAX, f64::to_bits);
        let out = philox(
            [n as u32, (n >> 32) as u32, tick as u32, (tick >> 32) as u32],
            [self.seed, 0],
        );
        [out[0], out[1]]
    }

    /// Draws from this agent's stream until [`Generator::leave_agent`] gives back what was
    /// drawn from before.
    pub(crate) fn enter_agent(&mut self, stream: AgentStream) -> Option<AgentStream> {
        self.agent.replace(stream)
    }

    pub(crate) fn leave_agent(&mut self, before: Option<AgentStream>) {
        self.agent = before;
    }

    /// Whether an agent's stream is being drawn from: code is running inside a parallel ask.
    pub fn in_agent_stream(&self) -> bool {
        self.agent.is_some()
    }
}

impl Draws for Generator {
    #[inline]
    fn next_u32(&mut self) -> u32 {
        self.drawn += 1;
        match &mut self.agent {
            Some(stream) => stream.next_u32(),
            None => self.twister.next_u32(),
        }
    }

    // Taking the kept normal value draws too, without an output.
    fn kept_normal(&mut self) -> &mut KeptNormal {
        self.drawn += 1;
        match &mut self.agent {
            Some(stream) => stream.kept_normal(),
            None => self.twister.kept_normal(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reference values come from CPython's `random` module, a separate MT19937, with its state
    // set to what `init_genrand(seed)` gives and read with `getrandbits(32)`; the derived draws
    // were computed from those outputs with Python's integers. The first test is the check the
    // C++ standard gives for `std::mt19937` ([rand.predef]).

    #[test]
    fn ten_thousandth_output_for_the_default_seed() {
        let mut g = MersenneTwister::new(5489);
        for _ in 0..9999 {
            g.next_u32();
        }
        assert_eq!(g.next_u32(), 4_123_659_995);
    }

    #[test]
    fn first_outputs_for_several_seeds() {
        let cases: [(i64, [u32; 8]); 7] = [
            (
                5489,
                [
                    3499211612, 581869302, 3890346734, 3586334585, 545404204, 4161255391,
                    3922919429, 949333985,
                ],
            ),
            (
                0,
                [
                    2357136044, 2546248239, 3071714933, 3626093760, 2588848963, 3684848379,
                    2340255427, 3638918503,
                ],
            ),
            (
                1,
                [
                    1791095845, 4282876139, 3093770124, 4005303368, 491263, 550290313, 1298508491,
                    4290846341,
                ],
            ),
            (
                42,
                [
                    1608637542, 3421126067, 4083286876, 787846414, 3143890026, 3348747335,
                    2571218620, 2563451924,
                ],
            ),
            (
                -1,
                [
                    419326371, 479346978, 3918654476, 2416749639, 3388880820, 2260532800,
                    3350089942, 3309765114,
                ],
            ),
            (
                2_147_483_647,
                [
                    1689602031, 3831148394, 2820341149, 2744746572, 370616153, 3004629480,
                    4141996784, 3942456616,
                ],
            ),
            (
                -2_147_483_648,
                [
                    652847386, 1439962116, 3524204305, 1548966947, 3330739781, 696863241,
                    2323887284, 1716297117,
                ],
            ),
        ];
        for (seed, expected) in cases {
            let mut g = MersenneTwister::new(seed as i32 as u32);
            let got: Vec<u32> = (0..8).map(|_| g.next_u32()).collect();
            assert_eq!(got, expected, "seed {seed}");
        }
    }

    #[test]
    fn next_int_for_ordinary_and_power_of_two_bounds() {
        let mut g = MersenneTwister::new(42);
        let got: Vec<i32> = (0..20).map(|_| g.next_int(100)).collect();
        assert_eq!(
            got,
            [
                71, 33, 38, 7, 13, 67, 10, 62, 75, 56, 89, 7, 5, 77, 15, 86, 57, 47, 83, 53
            ]
        );
        let mut g = MersenneTwister::new(42);
        let got: Vec<i32> = (0..8).map(|_| g.next_int(64)).collect();
        assert_eq!(got, [23, 50, 60, 11, 46, 49, 38, 38]);
        // A bound of 1 is a power of two: the result is 0, but an output is still used.
        let mut g = MersenneTwister::new(42);
        assert_eq!(g.next_int(1), 0);
        assert_eq!(g.next_u32(), 3421126067);
    }

    #[test]
    fn next_int_draws_again_in_the_incomplete_block() {
        // With a bound just over 2^30, about half of the 31-bit draws are refused: these 12
        // values took 18 outputs.
        let mut g = MersenneTwister::new(7);
        let got: Vec<i32> = (0..12).map(|_| g.next_int((1 << 30) + 1)).collect();
        assert_eq!(
            got,
            [
                163870807, 488206946, 684987643, 941476641, 978361139, 661452380, 566658315,
                186280108, 154728631, 900594965, 576468333, 34167236
            ]
        );
        let mut counted = MersenneTwister::new(7);
        for _ in 0..18 {
            counted.next_u32();
        }
        assert_eq!(g.next_u32(), counted.next_u32());
    }

    #[test]
    fn next_long_joins_two_outputs_into_63_bits() {
        // The first 20 are also what NetLogo 7.0.4 recorded for `random 100` after
        // `random-seed 42`.
        let mut g = MersenneTwister::new(42);
        let got: Vec<i64> = (0..20).map(|_| g.next_long(100)).collect();
        assert_eq!(
            got,
            [
                49, 55, 15, 22, 56, 51, 57, 74, 67, 69, 90, 59, 58, 52, 85, 96, 64, 66, 60, 41
            ]
        );
        let mut g = MersenneTwister::new(3);
        let got: Vec<i64> = (0..10).map(|_| g.next_long((1 << 62) + 1)).collect();
        assert_eq!(
            got,
            [
                2683122677740712420,
                1158320091754095444,
                1911478172029472202,
                474701206904209107,
                4065753139241810762,
                275559424076774702,
                4213542772252183751,
                2568591828342063853,
                221193832455641408,
                2391181753243962804
            ]
        );
    }

    #[test]
    fn next_double_puts_the_shorter_part_first() {
        let mut g = MersenneTwister::new(42);
        let got: Vec<f64> = (0..6).map(|_| g.next_double()).collect();
        assert_eq!(
            got,
            [
                0.3745401173314896,
                0.9507143077766118,
                0.7319939401699751,
                0.5986584811933362,
                0.15601863631356883,
                0.1559945210810738
            ]
        );
    }

    #[test]
    fn next_gaussian_keeps_the_second_value_of_a_pair() {
        let mut g = MersenneTwister::new(42);
        let first = g.next_gaussian();
        let after_pair = g.clone();
        let second = g.next_gaussian();
        // The second value used no outputs.
        let mut a = after_pair;
        a.next_gaussian.kept = false;
        assert_eq!(a.next_u32(), g.clone().next_u32());
        // Both come from the first pair inside the unit circle.
        let mut h = MersenneTwister::new(42);
        let (v1, v2, s) = loop {
            let v1 = 2.0 * h.next_double() - 1.0;
            let v2 = 2.0 * h.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                break (v1, v2, s);
            }
        };
        let m = (-2.0 * crate::strict::log(s) / s).sqrt();
        assert_eq!(first.to_bits(), (v1 * m).to_bits());
        assert_eq!(second.to_bits(), (v2 * m).to_bits());
        // Setting the seed drops a kept value.
        g.set_seed(42);
        g.next_gaussian();
        g.set_seed(42);
        assert_eq!(g.next_gaussian().to_bits(), first.to_bits());
        // And leaves 0.0 for a world file to show.
        g.set_seed(42);
        assert!(g.saved().starts_with("0 0 -1727483681 624 0.0 false "));
    }

    #[test]
    fn set_seed_starts_the_sequence_again() {
        let mut g = MersenneTwister::new(9);
        let a: Vec<u32> = (0..700).map(|_| g.next_u32()).collect();
        g.set_seed(9);
        let b: Vec<u32> = (0..700).map(|_| g.next_u32()).collect();
        assert_eq!(a, b);
        assert_eq!(MersenneTwister::new(9), {
            let mut h = MersenneTwister::new(1);
            h.set_seed(9);
            h
        });
    }

    #[test]
    fn philox_gives_the_published_known_answers() {
        // The known-answer vectors the authors publish with their Random123 library for
        // Philox4x32 with 10 rounds: counter, key, output.
        let cases: [([u32; 4], [u32; 2], [u32; 4]); 3] = [
            (
                [0; 4],
                [0; 2],
                [0x6627e8d5, 0xe169c58d, 0xbc57ac4c, 0x9b00dbd8],
            ),
            (
                [u32::MAX; 4],
                [u32::MAX; 2],
                [0x408f276d, 0x41c83b0e, 0xa20bc7c6, 0x6d5451fd],
            ),
            (
                [0x243f6a88, 0x85a308d3, 0x13198a2e, 0x03707344],
                [0xa4093822, 0x299f31d0],
                [0xd16cfe09, 0x94fdcceb, 0x5001e420, 0x24126ea1],
            ),
        ];
        for (counter, key, expected) in cases {
            assert_eq!(philox(counter, key), expected, "{counter:x?} {key:x?}");
        }
    }

    #[test]
    fn an_agent_stream_takes_four_outputs_from_each_counter() {
        let mut s = AgentStream::new([7, 8], [1, 2, 3]);
        let got: Vec<u32> = (0..12).map(|_| s.next_u32()).collect();
        let expected: Vec<u32> = (0..3u32)
            .flat_map(|block| philox([block, 1, 2, 3], [7, 8]))
            .collect();
        assert_eq!(got, expected);
        // Another agent's stream is another sequence.
        let mut t = AgentStream::new([7, 8], [1, 2, 4]);
        assert_ne!(t.next_u32(), expected[0]);
    }

    #[test]
    fn the_generator_draws_from_an_agent_stream_while_one_is_entered() {
        let mut g = Generator::new(42);
        let mut twister = MersenneTwister::new(42);
        assert_eq!(g.next_u32(), twister.next_u32());
        let key = g.next_ask(Some(3.0));
        let mut stream = AgentStream::new(key, [0, 5, 0]);
        let before = g.enter_agent(AgentStream::new(key, [0, 5, 0]));
        assert!(g.in_agent_stream());
        assert_eq!(g.next_double().to_bits(), stream.next_double().to_bits());
        assert_eq!(
            g.next_gaussian().to_bits(),
            stream.next_gaussian().to_bits()
        );
        g.leave_agent(before);
        assert!(!g.in_agent_stream());
        // The twister went on from where it was.
        assert_eq!(g.next_u32(), twister.next_u32());
    }

    #[test]
    fn ask_keys_depend_on_the_seed_the_tick_and_the_ask() {
        let mut g = Generator::new(1);
        let first = g.next_ask(Some(0.0));
        let second = g.next_ask(Some(0.0));
        assert_ne!(first, second);
        assert_ne!(Generator::new(1).next_ask(Some(1.0)), first);
        assert_ne!(Generator::new(1).next_ask(None), first);
        assert_ne!(Generator::new(2).next_ask(Some(0.0)), first);
        // Setting the seed starts the keys again, as it starts the twister again.
        g.set_seed(1);
        assert_eq!(g.next_ask(Some(0.0)), first);
    }
}
