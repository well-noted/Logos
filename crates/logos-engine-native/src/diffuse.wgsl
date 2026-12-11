// `diffuse` and `diffuse4` (see diffusion.rs), one patch per invocation.
//
// The values are IEEE 754 doubles, each held as two 32-bit words (low word, high word),
// and all arithmetic on them is done here with 32-bit integers: GPUs without 64-bit floats
// can run it, and no compiler can fuse a multiply and an add or flush small numbers to zero,
// so every result is the correctly rounded one (round to nearest, ties to even) the CPU gives.
// Addition and multiplication follow the algorithms of Berkeley SoftFloat 3 (John Hauser),
// limited to what diffusion needs: the CPU side sends only finite values under 2^1020 in
// size, so no result here can overflow, and no infinity or NaN can appear.
//
// Unsigned 64-bit numbers are vec2<u32> too, (low, high).

struct Params {
    count: u32,
    // 1 for `diffuse` (eight neighbors), 0 for `diffuse4`.
    eight: u32,
    // Invocations in one row of the dispatch, which can have several rows.
    row: u32,
    pad: u32,
    amount: vec2<u32>,
    // 1/8 or 1/4: x * (1/8) rounds to the same double as x / 8.
    scale: vec2<u32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> old: array<vec2<u32>>;
// Eight patch numbers per patch: north, east, south, west, then north-east, south-east,
// south-west, north-west.
@group(0) @binding(2) var<storage, read> neighbors: array<u32>;
@group(0) @binding(3) var<storage, read_write> new_values: array<vec2<u32>>;

const ZERO: vec2<u32> = vec2<u32>(0u, 0u);
// 2^53, 2^61, 2^62 and 2^52 as 64-bit numbers.
const BIT53: vec2<u32> = vec2<u32>(0u, 0x00200000u);
const BIT61: vec2<u32> = vec2<u32>(0u, 0x20000000u);
const BIT62: vec2<u32> = vec2<u32>(0u, 0x40000000u);
const BIT52: vec2<u32> = vec2<u32>(0u, 0x00100000u);

fn add64(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let lo = a.x + b.x;
    return vec2<u32>(lo, a.y + b.y + select(0u, 1u, lo < a.x));
}

fn sub64(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    return vec2<u32>(a.x - b.x, a.y - b.y - select(0u, 1u, a.x < b.x));
}

fn lt64(a: vec2<u32>, b: vec2<u32>) -> bool {
    return a.y < b.y || (a.y == b.y && a.x < b.x);
}

fn is_zero64(a: vec2<u32>) -> bool {
    return (a.x | a.y) == 0u;
}

fn shl64(a: vec2<u32>, n: u32) -> vec2<u32> {
    if n == 0u {
        return a;
    }
    if n >= 64u {
        return ZERO;
    }
    if n >= 32u {
        return vec2<u32>(0u, a.x << (n - 32u));
    }
    return vec2<u32>(a.x << n, (a.y << n) | (a.x >> (32u - n)));
}

fn shr64(a: vec2<u32>, n: u32) -> vec2<u32> {
    if n == 0u {
        return a;
    }
    if n >= 64u {
        return ZERO;
    }
    if n >= 32u {
        return vec2<u32>(a.y >> (n - 32u), 0u);
    }
    return vec2<u32>((a.x >> n) | (a.y << (32u - n)), a.y >> n);
}

// Shifted right by n, with the lowest bit set when any bit shifted out was set
// (SoftFloat's shiftRightJam64).
fn shr_jam64(a: vec2<u32>, n: u32) -> vec2<u32> {
    if n == 0u {
        return a;
    }
    if n >= 64u {
        return vec2<u32>(select(0u, 1u, !is_zero64(a)), 0u);
    }
    let shifted = shr64(a, n);
    let lost = !is_zero64(sub64(a, shl64(shifted, n)));
    return vec2<u32>(shifted.x | select(0u, 1u, lost), shifted.y);
}

fn clz64(a: vec2<u32>) -> u32 {
    if a.y != 0u {
        return countLeadingZeros(a.y);
    }
    return 32u + countLeadingZeros(a.x);
}

// 32 x 32 -> 64 bits, from 16-bit halves.
fn mul32(a: u32, b: u32) -> vec2<u32> {
    let a0 = a & 0xFFFFu;
    let a1 = a >> 16u;
    let b0 = b & 0xFFFFu;
    let b1 = b >> 16u;
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = p01 + (p00 >> 16u);
    let mid2 = (mid & 0xFFFFu) + p10;
    return vec2<u32>((mid2 << 16u) | (p00 & 0xFFFFu), p11 + (mid >> 16u) + (mid2 >> 16u));
}

// The high 64 bits of a 64 x 64 -> 128-bit product, with the lowest bit set when any of the
// low 64 bits is set.
fn mul64_jam(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let ll = mul32(a.x, b.x);
    let lh = mul32(a.x, b.y);
    let hl = mul32(a.y, b.x);
    let hh = mul32(a.y, b.y);
    let mid = add64(lh, hl);
    let mid_carry = select(0u, 1u, lt64(mid, lh));
    let r0 = ll.x;
    let r1 = ll.y + mid.x;
    let c1 = select(0u, 1u, r1 < ll.y);
    let t2 = hh.x + mid.y;
    let c2a = select(0u, 1u, t2 < hh.x);
    let r2 = t2 + c1;
    let c2b = select(0u, 1u, r2 < t2);
    let r3 = hh.y + mid_carry + c2a + c2b;
    return vec2<u32>(r2 | select(0u, 1u, (r0 | r1) != 0u), r3);
}

fn sign_of(a: vec2<u32>) -> u32 {
    return a.y >> 31u;
}

fn exp_of(a: vec2<u32>) -> i32 {
    return i32((a.y >> 20u) & 0x7FFu);
}

fn frac_of(a: vec2<u32>) -> vec2<u32> {
    return vec2<u32>(a.x, a.y & 0xFFFFFu);
}

// sign, exponent and significand into a double; the significand's bit 52, when set, adds
// one to the exponent (SoftFloat's packToF64UI).
fn pack(sign: u32, e: i32, sig: vec2<u32>) -> vec2<u32> {
    return add64(vec2<u32>(0u, (sign << 31u) | (u32(e) << 20u)), sig);
}

// SoftFloat's softfloat_roundPackToF64 for round to nearest, ties to even, without the
// overflow case. sig has its leading bit at bit 62 and 10 bits below the result's last.
fn round_pack(sign: u32, e_in: i32, sig_in: vec2<u32>) -> vec2<u32> {
    var e = e_in;
    var sig = sig_in;
    if e < 0 {
        sig = shr_jam64(sig, u32(-e));
        e = 0;
    }
    let round_bits = sig.x & 0x3FFu;
    sig = shr64(add64(sig, vec2<u32>(0x200u, 0u)), 10u);
    if round_bits == 0x200u {
        sig.x = sig.x & ~1u;
    }
    if is_zero64(sig) {
        e = 0;
    }
    return pack(sign, e, sig);
}

// SoftFloat's softfloat_normRoundPackToF64.
fn norm_round_pack(sign: u32, e_in: i32, sig: vec2<u32>) -> vec2<u32> {
    let shift = i32(clz64(sig)) - 1;
    let e = e_in - shift;
    if shift >= 10 && e >= 0 && e < 0x7FD {
        return pack(sign, select(0, e, !is_zero64(sig)), shl64(sig, u32(shift - 10)));
    }
    return round_pack(sign, e, shl64(sig, u32(shift)));
}

// SoftFloat's softfloat_addMagsF64: a and b have the same sign.
fn add_mags(a: vec2<u32>, b: vec2<u32>, sign: u32) -> vec2<u32> {
    let ea = exp_of(a);
    let eb = exp_of(b);
    var sa = frac_of(a);
    var sb = frac_of(b);
    let diff = ea - eb;
    var ez: i32;
    var sz: vec2<u32>;
    if diff == 0 {
        if ea == 0 {
            return add64(a, sb);
        }
        ez = ea;
        sz = shl64(add64(add64(BIT53, sa), sb), 9u);
    } else {
        sa = shl64(sa, 9u);
        sb = shl64(sb, 9u);
        if diff < 0 {
            ez = eb;
            if ea != 0 {
                sa = add64(sa, BIT61);
            } else {
                sa = shl64(sa, 1u);
            }
            sa = shr_jam64(sa, u32(-diff));
        } else {
            ez = ea;
            if eb != 0 {
                sb = add64(sb, BIT61);
            } else {
                sb = shl64(sb, 1u);
            }
            sb = shr_jam64(sb, u32(diff));
        }
        sz = add64(add64(BIT61, sa), sb);
        if lt64(sz, BIT62) {
            ez = ez - 1;
            sz = shl64(sz, 1u);
        }
    }
    return round_pack(sign, ez, sz);
}

// SoftFloat's softfloat_subMagsF64: a and b have different signs; sign is a's.
fn sub_mags(a: vec2<u32>, b: vec2<u32>, sign_in: u32) -> vec2<u32> {
    let ea = exp_of(a);
    let eb = exp_of(b);
    var sa = frac_of(a);
    var sb = frac_of(b);
    let diff = ea - eb;
    var sign = sign_in;
    if diff == 0 {
        if sa.x == sb.x && sa.y == sb.y {
            return ZERO;
        }
        var e = ea;
        if e != 0 {
            e = e - 1;
        }
        var d: vec2<u32>;
        if lt64(sa, sb) {
            sign = sign ^ 1u;
            d = sub64(sb, sa);
        } else {
            d = sub64(sa, sb);
        }
        var shift = i32(clz64(d)) - 11;
        var ez = e - shift;
        if ez < 0 {
            shift = e;
            ez = 0;
        }
        return pack(sign, ez, shl64(d, u32(shift)));
    }
    sa = shl64(sa, 10u);
    sb = shl64(sb, 10u);
    var ez: i32;
    var sz: vec2<u32>;
    if diff < 0 {
        sign = sign ^ 1u;
        if ea != 0 {
            sa = add64(sa, BIT62);
        } else {
            sa = add64(sa, sa);
        }
        sa = shr_jam64(sa, u32(-diff));
        sb = vec2<u32>(sb.x, sb.y | 0x40000000u);
        ez = eb;
        sz = sub64(sb, sa);
    } else {
        if eb != 0 {
            sb = add64(sb, BIT62);
        } else {
            sb = add64(sb, sb);
        }
        sb = shr_jam64(sb, u32(diff));
        sa = vec2<u32>(sa.x, sa.y | 0x40000000u);
        ez = ea;
        sz = sub64(sa, sb);
    }
    return norm_round_pack(sign, ez - 1, sz);
}

fn f64_add(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let sa = sign_of(a);
    if sa == sign_of(b) {
        return add_mags(a, b, sa);
    }
    return sub_mags(a, b, sa);
}

fn f64_sub(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    return f64_add(a, vec2<u32>(b.x, b.y ^ 0x80000000u));
}

// SoftFloat's f64_mul for finite values.
fn f64_mul(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let sign = sign_of(a) ^ sign_of(b);
    var ea = exp_of(a);
    var sa = frac_of(a);
    var eb = exp_of(b);
    var sb = frac_of(b);
    if ea == 0 {
        if is_zero64(sa) {
            return pack(sign, 0, ZERO);
        }
        let n = i32(clz64(sa)) - 11;
        ea = 1 - n;
        sa = shl64(sa, u32(n));
    }
    if eb == 0 {
        if is_zero64(sb) {
            return pack(sign, 0, ZERO);
        }
        let n = i32(clz64(sb)) - 11;
        eb = 1 - n;
        sb = shl64(sb, u32(n));
    }
    var ez = ea + eb - 0x3FF;
    sa = shl64(vec2<u32>(sa.x, sa.y | BIT52.y), 10u);
    sb = shl64(vec2<u32>(sb.x, sb.y | BIT52.y), 11u);
    var sz = mul64_jam(sa, sb);
    if lt64(sz, BIT62) {
        ez = ez - 1;
        sz = shl64(sz, 1u);
    }
    return round_pack(sign, ez, sz);
}

// The order of Rust's f64::total_cmp as an unsigned 64-bit key.
fn order_key(a: vec2<u32>) -> vec2<u32> {
    if sign_of(a) == 1u {
        return ~a;
    }
    return vec2<u32>(a.x, a.y | 0x80000000u);
}

fn less(a: vec2<u32>, b: vec2<u32>) -> bool {
    return lt64(order_key(a), order_key(b));
}

// (the two smallest) + (the two largest), sorted with a network of five comparisons.
fn sum_of_four(v0: vec2<u32>, v1: vec2<u32>, v2: vec2<u32>, v3: vec2<u32>) -> vec2<u32> {
    var a = v0;
    var b = v1;
    var c = v2;
    var d = v3;
    var t: vec2<u32>;
    if less(b, a) { t = a; a = b; b = t; }
    if less(d, c) { t = c; c = d; d = t; }
    if less(c, a) { t = a; a = c; c = t; }
    if less(d, b) { t = b; b = d; d = t; }
    if less(c, b) { t = b; b = c; c = t; }
    return f64_add(f64_add(a, b), f64_add(c, d));
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * params.row;
    if i >= params.count {
        return;
    }
    let mine = old[i];
    let n = i * 8u;
    var sum = sum_of_four(old[neighbors[n]], old[neighbors[n + 1u]], old[neighbors[n + 2u]],
        old[neighbors[n + 3u]]);
    if params.eight == 1u {
        sum = f64_add(sum, sum_of_four(old[neighbors[n + 4u]], old[neighbors[n + 5u]],
            old[neighbors[n + 6u]], old[neighbors[n + 7u]]));
    }
    let share = f64_mul(sum, params.scale);
    new_values[i] = f64_add(mine, f64_mul(params.amount, f64_sub(share, mine)));
}

// For the tests: the sum, difference and product of each pair of values in `old`.
@compute @workgroup_size(64)
fn arithmetic(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * params.row;
    if i >= params.count {
        return;
    }
    let a = old[2u * i];
    let b = old[2u * i + 1u];
    new_values[3u * i] = f64_add(a, b);
    new_values[3u * i + 1u] = f64_sub(a, b);
    new_values[3u * i + 2u] = f64_mul(a, b);
}
