// Recorded from NetLogo 7.0.4.
pub const EXT: &str = "matrix";
pub const EXTRA: &str = "";
pub const SETUP: &str = "";
pub const PERCASE: bool = false;
pub const INPUT_FILES: &[(&str, &str)] = &[
];
/// name, kind (r reporter, c command, b whole body), the code, what g1 held.
pub const CASES: &[(&str, char, &str, &str)] = &[
    ("cond0", 'r', "matrix:cond matrix:from-row-list [[1 2][3 4]]", "14.93303437365927"),
    ("rank0", 'r', "matrix:rank matrix:from-row-list [[1 2][3 4]]", "2"),
    ("cond1", 'r', "matrix:cond matrix:from-row-list [[1 2][2 4]]", "Infinity"),
    ("rank1", 'r', "matrix:rank matrix:from-row-list [[1 2][2 4]]", "1"),
    ("cond2", 'r', "matrix:cond matrix:from-row-list [[2 0][0 3]]", "1.5"),
    ("rank2", 'r', "matrix:rank matrix:from-row-list [[2 0][0 3]]", "2"),
    ("cond3", 'r', "matrix:cond matrix:from-row-list [[1 2 3][4 5 6][7 8 10]]", "88.4482799206987"),
    ("rank3", 'r', "matrix:rank matrix:from-row-list [[1 2 3][4 5 6][7 8 10]]", "3"),
    ("cond4", 'r', "matrix:cond matrix:from-row-list [[1 2 3][4 5 6]]", "12.302245504069207"),
    ("rank4", 'r', "matrix:rank matrix:from-row-list [[1 2 3][4 5 6]]", "2"),
    ("cond5", 'r', "matrix:cond matrix:from-row-list [[1 2][3 4][5 6]]", "18.521305341258117"),
    ("rank5", 'r', "matrix:rank matrix:from-row-list [[1 2][3 4][5 6]]", "2"),
    ("cond6", 'r', "matrix:cond matrix:from-row-list [[0.1 0.2 0.3 0.4][1.5 -2 3 0.5][7 8 9 1][2 2 2 3]]", "100.00507549116233"),
    ("rank6", 'r', "matrix:rank matrix:from-row-list [[0.1 0.2 0.3 0.4][1.5 -2 3 0.5][7 8 9 1][2 2 2 3]]", "4"),
    ("cond7", 'r', "matrix:cond matrix:from-row-list [[1]]", "1"),
    ("rank7", 'r', "matrix:rank matrix:from-row-list [[1]]", "1"),
    ("cond8", 'r', "matrix:cond matrix:from-row-list [[0]]", "NaN"),
    ("rank8", 'r', "matrix:rank matrix:from-row-list [[0]]", "0"),
    ("cond9", 'r', "matrix:cond matrix:from-row-list [[1 1][1 1.0000001]]", "4.000000195305916E7"),
    ("rank9", 'r', "matrix:rank matrix:from-row-list [[1 1][1 1.0000001]]", "2"),
    ("cond10", 'r', "matrix:cond matrix:from-row-list [[4 -2 1][-2 4 -2][1 -2 4]]", "4.529210992451756"),
    ("rank10", 'r', "matrix:rank matrix:from-row-list [[4 -2 1][-2 4 -2][1 -2 4]]", "3"),
    ("cond11", 'r', "matrix:cond matrix:from-row-list [[1e10 1][1 1e-10]]", "Infinity"),
    ("rank11", 'r', "matrix:rank matrix:from-row-list [[1e10 1][1 1e-10]]", "1"),
    ("cond12", 'r', "matrix:cond matrix:from-row-list [[3 1 4 1 5][9 2 6 5 3][5 8 9 7 9][3 2 3 8 4][6 2 6 4 3]]", "28.445624173691673"),
    ("rank12", 'r', "matrix:rank matrix:from-row-list [[3 1 4 1 5][9 2 6 5 3][5 8 9 7 9][3 2 3 8 4][6 2 6 4 3]]", "5"),
    ("cond13", 'r', "matrix:cond matrix:from-row-list [[1 2 3 4][5 6 7 8][9 10 11 12]]", "3.5399371364979696E16"),
    ("rank13", 'r', "matrix:rank matrix:from-row-list [[1 2 3 4][5 6 7 8][9 10 11 12]]", "2"),
];
/// Files the cases wrote, as NetLogo wrote them on Windows (bytes as Latin-1 text).
pub const FILES: &[(&str, &str)] = &[
];
