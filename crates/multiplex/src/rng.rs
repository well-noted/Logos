//! The random draws the experiments make, and a generator to make them from a seed.
//!
//! A random removal shuffles its units as NetLogo's `shuffle` shuffles a list, with the
//! model's generator, so a run repeats with its seed and the NetLogo extension draws the same.
//! The engine hands its own generator in as a [`Draws`]. [`MersenneTwister`] is here for
//! what runs without the engine (the tests and the replication): it is MT19937 (Matsumoto and
//! Nishimura 1998) with whole numbers made as Java's `nextInt(bound)` documents, the same as
//! `logos-engine-native`'s `rng.rs`, which is checked against sequences recorded from NetLogo
//! 7.0.4.

/// The draws an experiment makes.
pub trait Draws {
    /// A whole number from 0 to `bound - 1` (Java's `nextInt(bound)`).
    fn next_int(&mut self, bound: i32) -> i32;
}

/// Shuffles a list as NetLogo's `shuffle` does: from the last place down to the second, each
/// swaps with a place drawn from those up to and including it, one draw each.
pub fn shuffle<T>(items: &mut [T], rng: &mut dyn Draws) {
    for place in (1..items.len()).rev() {
        let pick = rng.next_int((place + 1) as i32) as usize;
        items.swap(place, pick);
    }
}

const N: usize = 624;
const M: usize = 397;

/// MT19937, seeded as the published `init_genrand` seeds it, which is what NetLogo's
/// `random-seed` does with the seed's low 32 bits.
#[derive(Clone)]
pub struct MersenneTwister {
    state: Box<[u32; N]>,
    next: usize,
}

impl MersenneTwister {
    pub fn new(seed: u32) -> MersenneTwister {
        let mut state = Box::new([0u32; N]);
        state[0] = seed;
        for i in 1..N {
            let before = state[i - 1];
            state[i] = 1_812_433_253u32
                .wrapping_mul(before ^ (before >> 30))
                .wrapping_add(i as u32);
        }
        MersenneTwister { state, next: N }
    }

    /// The next 32-bit output (`genrand_int32`).
    pub fn next_u32(&mut self) -> u32 {
        if self.next >= N {
            self.twist();
        }
        let mut y = self.state[self.next];
        self.next += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// Makes the next 624 words: word `i` from words `i`, `i + 1` and `i + 397`, counting
    /// around the end.
    fn twist(&mut self) {
        for i in 0..N {
            let y = (self.state[i] & 0x8000_0000) | (self.state[(i + 1) % N] & 0x7fff_ffff);
            let mut word = self.state[(i + M) % N] ^ (y >> 1);
            if y & 1 != 0 {
                word ^= 0x9908_b0df;
            }
            self.state[i] = word;
        }
        self.next = 0;
    }
}

impl Draws for MersenneTwister {
    /// Java's `nextInt(bound)`: a power of two takes the top bits of one output; any other
    /// bound takes 31 bits and draws again when they fall in the incomplete last block of
    /// `bound` values.
    fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "next_int needs a positive bound, not {bound}");
        if (bound as u32).is_power_of_two() {
            return ((i64::from(bound) * i64::from(self.next_u32() >> 1)) >> 31) as i32;
        }
        loop {
            let bits = (self.next_u32() >> 1) as i32;
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generator_gives_the_published_outputs() {
        // The first outputs of the reference implementation for its default seed, 5489, and
        // the 10,000th, which the C++ standard quotes for `std::mt19937`.
        let mut g = MersenneTwister::new(5489);
        assert_eq!(g.next_u32(), 3_499_211_612);
        assert_eq!(g.next_u32(), 581_869_302);
        assert_eq!(g.next_u32(), 3_890_346_734);
        for _ in 3..9_999 {
            g.next_u32();
        }
        assert_eq!(g.next_u32(), 4_123_659_995);
    }

    #[test]
    fn whole_numbers_stay_below_their_bound() {
        let mut g = MersenneTwister::new(42);
        for bound in [1, 2, 3, 7, 8, 100, 1 << 20, i32::MAX] {
            for _ in 0..200 {
                let value = g.next_int(bound);
                assert!((0..bound).contains(&value), "{value} for {bound}");
            }
        }
    }

    #[test]
    fn a_shuffle_draws_once_for_each_place_but_the_first() {
        struct Counting(Vec<i32>);
        impl Draws for Counting {
            fn next_int(&mut self, bound: i32) -> i32 {
                self.0.push(bound);
                0
            }
        }
        let mut items = vec!['a', 'b', 'c', 'd'];
        let mut rng = Counting(Vec::new());
        shuffle(&mut items, &mut rng);
        assert_eq!(rng.0, [4, 3, 2]);
        // Each place swaps with the first, from the last down: d c b a, then c b d a, then
        // b c d a.
        assert_eq!(items, ['b', 'c', 'd', 'a']);
        let mut same = vec![1, 2, 3, 4, 5, 6];
        let mut again = same.clone();
        shuffle(&mut same, &mut MersenneTwister::new(7));
        shuffle(&mut again, &mut MersenneTwister::new(7));
        assert_eq!(same, again);
        let mut sorted = same.clone();
        sorted.sort();
        assert_eq!(sorted, [1, 2, 3, 4, 5, 6]);
    }
}
