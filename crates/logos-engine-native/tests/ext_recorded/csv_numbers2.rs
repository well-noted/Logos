// Recorded from NetLogo 7.0.4.
pub const EXT: &str = "csv";
pub const EXTRA: &str = "to-report kinds [ l ] report map [ x -> ifelse-value is-number? x [ (word \"#\" x) ] [ ifelse-value is-string? x [ (word \"$\" x) ] [ ifelse-value is-boolean? x [ (word \"B\" x) ] [ (word \"?\" x) ] ] ] ] l end";
pub const SETUP: &str = "";
pub const PERCASE: bool = false;
pub const INPUT_FILES: &[(&str, &str)] = &[
];
/// name, kind (r reporter, c command), the code, what g1 held.
pub const CASES: &[(&str, char, &str, &str)] = &[
    ("k0:9007199254740991", 'r', "kinds csv:from-row \"9007199254740991\"", "[#9007199254740991]"),
    ("k1:9007199254740992", 'r', "kinds csv:from-row \"9007199254740992\"", "[#9007199254740992]"),
    ("k2:9007199254740993", 'r', "kinds csv:from-row \"9007199254740993\"", "[$9007199254740993]"),
    ("k3:9007199254740994", 'r', "kinds csv:from-row \"9007199254740994\"", "[$9007199254740994]"),
    ("k4:9999999999999999", 'r', "kinds csv:from-row \"9999999999999999\"", "[$9999999999999999]"),
    ("k5:-9007199254740991", 'r', "kinds csv:from-row \"-9007199254740991\"", "[#-9007199254740991]"),
    ("k6:-9007199254740992", 'r', "kinds csv:from-row \"-9007199254740992\"", "[#-9007199254740992]"),
    ("k7:-9007199254740993", 'r', "kinds csv:from-row \"-9007199254740993\"", "[$-9007199254740993]"),
    ("k8:9007199254740992.0", 'r', "kinds csv:from-row \"9007199254740992.0\"", "[#9007199254740992]"),
    ("k9:9007199254740993.0", 'r', "kinds csv:from-row \"9007199254740993.0\"", "[#9007199254740992]"),
    ("k10:9007199254740993e0", 'r', "kinds csv:from-row \"9007199254740993e0\"", "[#9007199254740992]"),
    ("k11:90071992547409930e-1", 'r', "kinds csv:from-row \"90071992547409930e-1\"", "[#9007199254740992]"),
    ("k12:9007199254740993.", 'r', "kinds csv:from-row \"9007199254740993.\"", "[#9007199254740992]"),
    ("k13:00000000000000009007199254740992", 'r', "kinds csv:from-row \"00000000000000009007199254740992\"", "[#9007199254740992]"),
    ("k14:00000000000000009007199254740993", 'r', "kinds csv:from-row \"00000000000000009007199254740993\"", "[$00000000000000009007199254740993]"),
    ("k15:1e15", 'r', "kinds csv:from-row \"1e15\"", "[#1000000000000000]"),
    ("k16:123456789012345678e0", 'r', "kinds csv:from-row \"123456789012345678e0\"", "[#1.2345678901234568E17]"),
    ("k17:1.00000000000000000000e0", 'r', "kinds csv:from-row \"1.00000000000000000000e0\"", "[#1]"),
    ("k18:-0.0e5", 'r', "kinds csv:from-row \"-0.0e5\"", "[#0]"),
    ("k19:0e0", 'r', "kinds csv:from-row \"0e0\"", "[#0]"),
    ("k20:0e99999", 'r', "kinds csv:from-row \"0e99999\"", "[#0]"),
    ("k21:1e99999", 'r', "kinds csv:from-row \"1e99999\"", "[$1e99999]"),
    ("k22:1e-99999", 'r', "kinds csv:from-row \"1e-99999\"", "[#0]"),
];
/// Files the cases wrote, as NetLogo wrote them on Windows (bytes as Latin-1 text).
pub const FILES: &[(&str, &str)] = &[
];
