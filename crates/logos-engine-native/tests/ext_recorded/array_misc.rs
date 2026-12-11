// Recorded from NetLogo 7.0.4.
pub const EXT: &str = "array table matrix";
pub const EXTRA: &str = "";
pub const SETUP: &str = "set g1 array:from-list [1 2 3] set g2 array:from-list [1 2 3] set g3 g1";
pub const PERCASE: bool = false;
pub const INPUT_FILES: &[(&str, &str)] = &[
];
/// name, kind (r reporter, c command, b whole body), the code, what g1 held.
pub const CASES: &[(&str, char, &str, &str)] = &[
    ("eq-arrays", 'r', "(word ((g1 = g2)))", "true"),
    ("eq-same", 'r', "(word (g1 = g3))", "true"),
    ("neq", 'r', "(word (g1 != g2))", "false"),
    ("rd", 'r', "length remove-duplicates (list g1 g2)", "2"),
    ("rd-same", 'r', "length remove-duplicates (list g1 g3)", "1"),
    ("member", 'r', "member? g2 (list g1)", "true"),
    ("position", 'r', "position g2 (list g1)", "0"),
    ("filter-eq", 'r', "length filter [ x -> x = g1 ] (list g1 g2 g3)", "3"),
    ("tbl-eq", 'r', "(word (table:make = table:make))", "true"),
    ("tbl-eq2", 'r', "(word (table:from-list [[1 2]] = table:from-list [[1 2]]))", "true"),
    ("tbl-eq3", 'r', "(word (table:from-list [[1 2]] = table:from-list [[1 3]]))", "false"),
    ("tbl-rd", 'r', "length remove-duplicates (list table:make table:make)", "1"),
    ("mat-eq", 'r', "(word (matrix:make-identity 2 = matrix:make-identity 2))", "true"),
    ("mat-rd", 'r', "length remove-duplicates (list matrix:make-identity 2 matrix:make-identity 2)", "2"),
    ("arr-in-list-eq", 'r', "(word ((list g1) = (list g2)))", "true"),
    ("arr-lt", 'r', "(word (g1 < g2))", "ERR: The < operator can only be used on two numbers, two strings, or two agents of the same type, but not on an org.nlogo.extensions.array.ArrayExtension$LogoArray and an org.nlogo.extensions.array.ArrayExtension$LogoArray."),
    ("arr-lt2", 'r', "(word (g1 > g2))", "ERR: The > operator can only be used on two numbers, two strings, or two agents of the same type, but not on an org.nlogo.extensions.array.ArrayExtension$LogoArray and an org.nlogo.extensions.array.ArrayExtension$LogoArray."),
    ("item-big", 'r', "array:item g1 1e300", "ERR: Extension exception: 2147483647 is not a valid index into an array of length 3"),
    ("item-neg", 'r', "array:item g1 -1", "ERR: Extension exception: -1 is not a valid index into an array of length 3"),
    ("item-frac", 'r', "array:item g1 1.9", "2"),
    ("item-huge", 'r', "array:item g1 4294967297", "ERR: Extension exception: 2147483647 is not a valid index into an array of length 3"),
    ("item-huge2", 'r', "array:item g1 2147483648", "ERR: Extension exception: 2147483647 is not a valid index into an array of length 3"),
    ("item-huge3", 'r', "array:item g1 -2147483649", "ERR: Extension exception: -2147483648 is not a valid index into an array of length 3"),
    ("item-neg-frac", 'r', "array:item g1 -0.5", "1"),
    ("from-list-nested", 'r', "(word array:from-list [[1 2] 3])", "{{array: [1 2] 3}}"),
    ("to-list", 'r', "(word array:to-list array:from-list [1 \"a\"])", "[1 a]"),
    ("len0", 'r', "array:length array:from-list []", "0"),
    ("dump0", 'r', "(word array:from-list [])", "{{array: }}"),
    ("copy-of", 'r', "(word array:to-list array:from-list array:to-list g1)", "[1 2 3]"),
    ("not-array", 'r', "array:item 5 0", "ERR: Extension exception: not an array: 5"),
    ("not-array2", 'r', "array:length \"a\"", "ERR: Extension exception: not an array: a"),
    ("not-array3", 'r', "array:length [1]", "ERR: Extension exception: not an array: [1]"),
    ("not-array4", 'r', "array:to-list nobody", "ERR: Extension exception: not an array: nobody"),
    ("dump-str", 'r', "(word array:from-list [\"a\" \"b c\"])", "{{array: \"a\" \"b c\"}}"),
    ("print-agents", 'r', "(word array:from-list (list turtles patch 0 0 nobody))", "{{array: turtles (patch 0 0) nobody}}"),
    ("dump-nested-arr", 'r', "(word array:from-list (list g1 g2))", "{{array: {{array: 1 2 3}} {{array: 1 2 3}}}}"),
    ("show-sets", 'r', "(word array:from-list (list table:make))", "{{array: {{table: []}}}}"),
];
/// Files the cases wrote, as NetLogo wrote them on Windows (bytes as Latin-1 text).
pub const FILES: &[(&str, &str)] = &[
];
