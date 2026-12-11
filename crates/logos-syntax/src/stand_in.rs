//! Names that stand in for NetLogo's own agents. A breed named `patches-2` or `observer` makes
//! turtles, which NetLogo compiles and runs, but its agents are not the patches or the
//! observer: `ask patches` doesn't reach them, and a button run by the observer can't read
//! their variables. Flowcharts made agent types with such names, and the chart, the Code tab's problems and the assistant's diagnostics all warn
//! with the words here.

/// Which of NetLogo's own agents a name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandIn {
    Patches,
    Observer,
}

/// What `name` stands for, if it names the patches or the observer (the world, globals),
/// with or without "the" before it and a number after it: `patches-2`, `the-world`,
/// `observer`, `Patch 3`.
pub fn stand_in(name: &str) -> Option<StandIn> {
    let n = name.trim().to_ascii_lowercase();
    let n = n
        .strip_prefix("the-")
        .or_else(|| n.strip_prefix("the "))
        .unwrap_or(&n);
    let n = n.trim_end_matches(|c: char| c.is_ascii_digit());
    let n = n.trim_end_matches(['-', '_', ' ']);
    match n {
        "patch" | "patches" => Some(StandIn::Patches),
        "observer" | "observers" | "global" | "globals" | "world" => Some(StandIn::Observer),
        _ => None,
    }
}

/// The warning for a breed whose name stands for NetLogo's own agents, with how to fix it.
pub fn stand_in_warning(breed: &str, s: StandIn) -> String {
    match s {
        StandIn::Patches => format!(
            "The breed `{breed}` looks like a stand-in for NetLogo's own patches, but its \
             agents are turtles: `ask patches` doesn't reach them, and the patches don't have \
             their variables. To use the patches instead: move the variables in \
             `{breed}-own` to `patches-own`; in setup, write `ask patches [ ... ]` for \
             `create-{breed} n [ ... ]`; write `ask patches` for `ask {breed}` (a turtle asks \
             `patch-here`, since only the observer may ask every patch) and `of patches` for \
             `of {breed}`; then remove the breed."
        ),
        StandIn::Observer => format!(
            "The breed `{breed}` looks like a stand-in for NetLogo's observer (the world's \
             globals), but its agents are turtles: a button or a procedure the observer runs \
             can't read their variables. To use globals instead: move the variables in \
             `{breed}-own` to `globals`; in setup, set them with plain `set` lines in place \
             of `create-{breed} n [ ... ]`; write `x` for `mean [ x ] of {breed}`; then \
             remove the breed."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_the_patches_and_the_observer() {
        for n in [
            "patches-2",
            "patch",
            "Patches 3",
            "the-patches",
            "patches_10",
        ] {
            assert_eq!(stand_in(n), Some(StandIn::Patches), "{n}");
        }
        for n in ["observer", "observer-2", "globals", "the world", "World2"] {
            assert_eq!(stand_in(n), Some(StandIn::Observer), "{n}");
        }
        for n in [
            "homesteads",
            "patchwork",
            "observers-club",
            "worlds-end",
            "the-wolves",
            "2",
        ] {
            assert_eq!(stand_in(n), None, "{n}");
        }
    }
}
