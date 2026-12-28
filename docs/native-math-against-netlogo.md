# The native engine's math against NetLogo 7.0.4

The rule: *Logos is a scientific tool and numbers must match.* Every
number the native engine's math primitives give must be NetLogo 7.0.4's, to the last bit, and the
tree interpreter's, the closures', and the machine code's must be the same. This note records how
each function was checked, what is exact, and the one place where the last places can't be
pinned (the matrix forecasts, below).

## How it is checked

- **Java 17's `StrictMath`**, which NetLogo's primitives use, is fdlibm 5.3. The engine has Rust
  ports of the fdlibm functions (`crates/logos-engine-native/src/strict.rs`, with
  `strict_pio2.rs` and `strict_funcs.rs`; `logos-landscape` includes the same file by path, so
  the two can't differ). Sun's notice is kept in each (`THIRD-PARTY-NOTICES.md`); no JDK source
  was read.
- **`tools/java-trig/Trig.java` and `Funcs.java`** are small Java programs that write
  `StrictMath`'s results as hex bits: 886,850 values of `sin` and `cos` (whole and fractional
  degrees, arguments up to 1e300, arguments next to multiples of pi/2) and 997,532 of `tan`,
  `asin`, `acos`, and `pow` (including `pow`'s special cases). The tests
  `java_trig_matches_bit_for_bit` and `java_math_matches_bit_for_bit` (`strict.rs`) compare
  every one. CI makes the files with Java 17 and sets `LOGOS_JAVA_TRIG` and `LOGOS_JAVA_MATH`
  (the Linux CI workflows); a run without Java says it skipped them and passes.
- **`crates/logos-native-bridge/tests/math_audit.rs`** records 5,085 reporters from real NetLogo
  7.0.4 (`tests/data/math_audit.json`) and compares the engine's answers with them: `tan`,
  `asin`, `acos`, `^`, `exp`, `ln`, `log`, `atan`, `sin`, `cos`, `sqrt`, `mod`, `/`, and the matrix
  forecasts. To record again: `cargo test -p logos-native-bridge --test math_audit -- --ignored
  record` (needs NetLogo 7.0.4 and the bridge jar).
- **`tests/bitmap.rs`**, case `gamma`: every gray value of a gray picture and 4,096 colors made
  gray, byte for byte.

## Every function

| Function | Status |
| --- | --- |
| `+ - * /`, `mod`, `remainder`, `abs`, `floor`, `ceiling`, `int`, `round`, `precision` | IEEE or exact arithmetic; `/` and `mod` audited (200 each) |
| `sqrt`, `distance` | IEEE `sqrt`; audited |
| `^` | `strict::pow`, fdlibm's `e_pow.c` with Java's two special cases (a NaN exponent gives NaN even for base 1; base 1 or -1 with an infinite exponent gives NaN). The platform's `pow` is not used: it differs in about 10% of results and returns -0 for `(-0) ^ 0.5` |
| `ln`, `log` (two inputs) | `strict::log`; audited |
| `sin`, `cos` | `strict::sin`, `strict::cos`; Java check over 886,850 values. The long argument reduction past 2^19 pi/2 is needed because the platform's functions are one place off there |
| `tan` | `strict::tan`, plus NetLogo's own rule, measured: exactly 0 at multiples of 180 degrees, the "too large" error at 90 modulo 180 |
| `asin`, `acos` | `strict::asin`, `strict::acos` (were the platform's) |
| `atan` (two inputs), `towards` | `strict::atan2`; audited |
| `exp` | `strict::exp` (NetLogo's is `StrictMath.exp`; the platform's `exp` differed from it in 17 of 200 audited values); audited identical |
| `random-normal`, `-exponential`, `-gamma`, `-poisson` | `strict::log` and `strict::exp` |
| bitmap and image gamma | byte for byte NetLogo's (the `gamma` case) |
| plot auto-scale (`log10`, `powf` in `plots.rs`) | platform functions; they choose axis steps, no model number |
| matrix forecasts | not bit-exact; see below |

## The matrix forecasts

`matrix:forecast-compound-growth` and `matrix:forecast-continuous-growth` take the logarithms of
the data, fit a line, and take an exponential and a power of the fit. NetLogo's matrix
extension does this with something other than `StrictMath`: the engine's fdlibm ports miss 87 of 300
recorded forecasts (29%), the platform's `log`, `exp`, and `pow` miss 4 of 300 (1.3%), always in the
last places (the biggest in the recorded set is under 2,000 steps of the number format, usually
one or two). The extension seems to call `java.lang.Math`, whose `log`, `exp`, and `pow` the
HotSpot JVM replaces with its own routines (Intel's libm in assembly) where the processor has
what they need. Those routines are not fdlibm: on random inputs `Math.exp` differs from
`StrictMath.exp` for 9.7% of arguments (measured, Java 17, 3 million values), and which routine
runs depends on the processor's features and on whether the call is interpreted or compiled. So
NetLogo's own forecasts need not be the same bits on two machines, and the engine can't pin
them from the platform's functions. What the engine matches: the platform's functions (correctly
rounded in nearly every case), which agree with NetLogo's recorded forecasts exactly in 98.7%
of them and to within a few steps in the rest. `math_audit.rs` keeps that share (at least 95%
exact, every value within 2,000 steps) so a change that makes it worse shows.

Reproducing HotSpot's routines bit for bit would mean porting Intel's algorithms for each
processor feature set; it was not attempted.

## When a new function is added

Check it against Java (`Funcs.java`) if `StrictMath` has it, and against NetLogo over a spread of
inputs (`math_audit.rs`), before trusting the platform's. Never assume that the platform's
function, or `java.lang.Math`'s, gives `StrictMath`'s bits: they differ in one result of ten.
