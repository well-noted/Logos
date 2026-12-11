//! Reads "bits-hex TAB Double.toString TAB Dump.number" lines (from `Gen.java` run on Java 17)
//! and counts the numbers whose text native writes differently.
use std::io::{BufRead, Write};

fn main() {
    let stdin = std::io::stdin();
    let (mut n, mut bad_dbl, mut bad_dump) = (0u64, 0u64, 0u64);
    let mut shown = 0;
    let out = std::io::stderr();
    for line in stdin.lock().lines() {
        let line = line.expect("line");
        let mut f = line.split('\t');
        let bits = u64::from_str_radix(f.next().expect("bits"), 16).expect("hex");
        let want_d = f.next().expect("Double.toString");
        let want_n = f.next().unwrap_or("?");
        let x = f64::from_bits(bits);
        let got_d = logos_engine_native::dump::java_double(x);
        let got_n = logos_engine_native::dump::number(x);
        n += 1;
        let bd = got_d != want_d;
        let bn = want_n != "?" && want_n != "ERR" && got_n != want_n;
        bad_dbl += u64::from(bd);
        bad_dump += u64::from(bn);
        if (bd || bn) && shown < 2_000_000 {
            shown += 1;
            writeln!(
                out.lock(),
                "{bits:016x} {x:e}: Double.toString {want_d} native {got_d} | Dump.number {want_n} native {got_n}"
            )
            .ok();
        }
    }
    println!("checked {n} bad_double_to_string {bad_dbl} bad_dump_number {bad_dump}");
}
