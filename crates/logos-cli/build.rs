//! Puts the commit the program was built from in `LOGOS_COMMIT`, for `logos --version`; the
//! logic is in `build_commit.rs`, which logos-experiment's build script shares.

include!("build_commit.rs");

fn main() {
    emit_commit();
}
