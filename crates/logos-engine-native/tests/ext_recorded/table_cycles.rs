// Recorded from NetLogo 7.0.4.
pub const EXT: &str = "table array";
pub const EXTRA: &str = "to-report self-contain\n  let t table:make\n  table:put t \"a\" t\n  report t\nend\nto-report self-show\n  let t table:make\n  table:put t \"a\" t\n  report (word t)\nend\nto-report self-eq\n  let t table:make\n  table:put t \"a\" t\n  let u table:make\n  table:put u \"a\" u\n  report t = u\nend\nto-report self-len\n  let t table:make\n  table:put t \"a\" t\n  report table:length t\nend\nto-report self-json\n  let t table:make\n  table:put t \"a\" t\n  report table:to-json t\nend\nto-report arr-self\n  let a array:from-list [1 2]\n  array:set a 0 a\n  report (word a)\nend\nto-report list-in-table\n  let t table:make\n  let l [1 2]\n  table:put t \"a\" l\n  report (word t)\nend\n\nto-report write-self\n  let t table:make\n  table:put t \"a\" t\n  let m \"no error\"\n  carefully [ write t ] [ set m error-message ]\n  report m\nend\nto-report file-write-self\n  let t table:make\n  table:put t \"a\" t\n  let m \"no error\"\n  carefully [ file-open \"@W@/fw.txt\" file-write t file-close ] [ set m error-message ]\n  report m\nend\nto-report export-self\n  let t table:make\n  table:put t \"a\" t\n  set g2 t\n  let m \"no error\"\n  carefully [ export-world \"@W@/ex.csv\" ] [ set m error-message ]\n  report m\nend\n";
pub const SETUP: &str = "";
pub const PERCASE: bool = false;
pub const INPUT_FILES: &[(&str, &str)] = &[
];
/// name, kind (r reporter, c command, b whole body), the code, what g1 held.
pub const CASES: &[(&str, char, &str, &str)] = &[
    ("self-contain", 'x', "", ""),
    ("self-show", 'r', "self-show", "ERR: stack overflow (recursion too deep)"),
    ("self-eq", 'r', "self-eq", "ERR: stack overflow (recursion too deep)"),
    ("self-len", 'r', "self-len", "1"),
    ("self-json", 'r', "self-json", "ERR: stack overflow (recursion too deep)"),
    ("arr-self", 'r', "arr-self", "ERR: stack overflow (recursion too deep)"),
    ("self-write", 'r', "(word write-self)", "ERR: stack overflow (recursion too deep)"),
    ("self-fwrite", 'x', "", ""),
    ("self-export", 'x', "", ""),
];
/// Files the cases wrote, as NetLogo wrote them on Windows (bytes as Latin-1 text).
pub const FILES: &[(&str, &str)] = &[
];
