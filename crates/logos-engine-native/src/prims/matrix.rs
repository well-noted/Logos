//! The `matrix` extension NetLogo bundles. What each primitive does is the
//! extension's documentation in NetLogo's manual; its messages, how it shows a matrix, and what
//! it does at the edges (a matrix wider than tall has no LU decomposition; `matrix:times-scalar`
//! changes its matrix in place; a number that isn't one in a list becomes 0) are what NetLogo
//! 7.0.4 reports, recorded in `crates/logos-native-bridge/tests/matrix.rs`. The decompositions
//! are in [`super::linalg`].

use std::sync::{Arc, Mutex};

use crate::code::Node;
use crate::dump::{dump, number};
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::value::Value;

use super::Prim;
use super::data::{ExtValue, lock};
use super::linalg;

/// A matrix of numbers: its rows, each `cols` long.
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    rows: Vec<Vec<f64>>,
    cols: usize,
}

impl Matrix {
    fn new(rows: Vec<Vec<f64>>) -> Matrix {
        let cols = rows.first().map_or(0, Vec::len);
        Matrix { rows, cols }
    }

    /// As `print` shows it: `{{matrix:  [ [ 1 2 3 ][ 4 5 6 ] ]}}`.
    pub fn display(&self) -> String {
        let rows: String = self
            .rows
            .iter()
            .map(|r| {
                let cells: Vec<String> = r.iter().map(|x| number(*x)).collect();
                format!("[ {} ]", cells.join(" "))
            })
            .collect();
        format!("{{{{matrix:  [ {rows} ]}}}}")
    }

    /// `matrix:pretty-print-text`: a row a line, each column's numbers right-aligned to the
    /// widest, two spaces apart.
    fn pretty(&self) -> String {
        let cells: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|r| r.iter().map(|x| number(*x)).collect())
            .collect();
        let widths: Vec<usize> = (0..self.cols)
            .map(|j| cells.iter().map(|r| r[j].len()).max().unwrap_or(0))
            .collect();
        let lines: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let row: Vec<String> = r
                    .iter()
                    .zip(&widths)
                    .map(|(c, w)| format!("{c:>w$}"))
                    .collect();
                let open = if i == 0 { "[[ " } else { " [ " };
                let close = if i + 1 == cells.len() { " ]]" } else { " ]" };
                format!("{open}{}{close}", row.join("  "))
            })
            .collect();
        lines.join("\n")
    }

    fn column(&self, j: usize) -> Vec<f64> {
        self.rows.iter().map(|r| r[j]).collect()
    }

    fn transpose(&self) -> Matrix {
        Matrix {
            rows: (0..self.cols).map(|j| self.column(j)).collect(),
            cols: self.rows.len(),
        }
    }

    fn map(&self, f: impl Fn(f64) -> f64) -> Matrix {
        Matrix {
            rows: self
                .rows
                .iter()
                .map(|r| r.iter().map(|x| f(*x)).collect())
                .collect(),
            cols: self.cols,
        }
    }

    fn dimensions(&self) -> String {
        format!("{}x{}", self.rows.len(), self.cols)
    }
}

/// A primitive of the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatrixOp {
    MakeConstant,
    MakeIdentity,
    FromRowList,
    FromColumnList,
    ToRowList,
    ToColumnList,
    Copy,
    PrettyPrintText,
    Get,
    GetRow,
    GetColumn,
    Set,
    SetRow,
    SetColumn,
    SwapRows,
    SwapColumns,
    SetAndReport,
    Dimensions,
    Submatrix,
    Map,
    TimesScalar,
    Times,
    TimesInfix,
    TimesElementWise,
    PlusScalar,
    Plus,
    PlusInfix,
    Minus,
    MinusInfix,
    Inverse,
    Transpose,
    RealEigenvalues,
    ImaginaryEigenvalues,
    Eigenvectors,
    Det,
    Rank,
    Cond,
    Trace,
    Solve,
    ForecastLinearGrowth,
    ForecastCompoundGrowth,
    ForecastContinuousGrowth,
    Regress,
}

const NAMES: &[(&str, MatrixOp)] = &[
    ("matrix:make-constant", MatrixOp::MakeConstant),
    ("matrix:make-identity", MatrixOp::MakeIdentity),
    ("matrix:from-row-list", MatrixOp::FromRowList),
    ("matrix:from-column-list", MatrixOp::FromColumnList),
    ("matrix:to-row-list", MatrixOp::ToRowList),
    ("matrix:to-column-list", MatrixOp::ToColumnList),
    ("matrix:copy", MatrixOp::Copy),
    ("matrix:pretty-print-text", MatrixOp::PrettyPrintText),
    ("matrix:get", MatrixOp::Get),
    ("matrix:get-row", MatrixOp::GetRow),
    ("matrix:get-column", MatrixOp::GetColumn),
    ("matrix:set", MatrixOp::Set),
    ("matrix:set-row", MatrixOp::SetRow),
    ("matrix:set-column", MatrixOp::SetColumn),
    ("matrix:swap-rows", MatrixOp::SwapRows),
    ("matrix:swap-columns", MatrixOp::SwapColumns),
    ("matrix:set-and-report", MatrixOp::SetAndReport),
    ("matrix:dimensions", MatrixOp::Dimensions),
    ("matrix:submatrix", MatrixOp::Submatrix),
    ("matrix:map", MatrixOp::Map),
    ("matrix:times-scalar", MatrixOp::TimesScalar),
    ("matrix:times", MatrixOp::Times),
    ("matrix:*", MatrixOp::TimesInfix),
    ("matrix:times-element-wise", MatrixOp::TimesElementWise),
    ("matrix:plus-scalar", MatrixOp::PlusScalar),
    ("matrix:plus", MatrixOp::Plus),
    ("matrix:+", MatrixOp::PlusInfix),
    ("matrix:minus", MatrixOp::Minus),
    ("matrix:-", MatrixOp::MinusInfix),
    ("matrix:inverse", MatrixOp::Inverse),
    ("matrix:transpose", MatrixOp::Transpose),
    ("matrix:real-eigenvalues", MatrixOp::RealEigenvalues),
    (
        "matrix:imaginary-eigenvalues",
        MatrixOp::ImaginaryEigenvalues,
    ),
    ("matrix:eigenvectors", MatrixOp::Eigenvectors),
    ("matrix:det", MatrixOp::Det),
    ("matrix:rank", MatrixOp::Rank),
    ("matrix:cond", MatrixOp::Cond),
    ("matrix:trace", MatrixOp::Trace),
    ("matrix:solve", MatrixOp::Solve),
    (
        "matrix:forecast-linear-growth",
        MatrixOp::ForecastLinearGrowth,
    ),
    (
        "matrix:forecast-compound-growth",
        MatrixOp::ForecastCompoundGrowth,
    ),
    (
        "matrix:forecast-continuous-growth",
        MatrixOp::ForecastContinuousGrowth,
    ),
    ("matrix:regress", MatrixOp::Regress),
];

impl MatrixOp {
    pub fn from_name(name: &str) -> Option<MatrixOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    /// The name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| n.to_ascii_uppercase())
            .unwrap_or_default()
    }
}

/// An error of the extension, which NetLogo shows with this prefix.
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

fn matrix_value(m: Matrix) -> Value {
    Value::Ext(Arc::new(ExtValue::Matrix(Mutex::new(m))))
}

fn list(xs: &[f64]) -> Value {
    Value::list(xs.iter().map(|x| Value::Number(*x)).collect())
}

fn rows_value(rows: &[Vec<f64>]) -> Value {
    Value::list(rows.iter().map(|r| list(r)).collect())
}

/// A number in a list: anything else is 0, as in NetLogo (recorded).
fn entry(v: &Value) -> f64 {
    match v {
        Value::Number(n) => *n,
        _ => 0.0,
    }
}

/// The class NetLogo names for a value that is neither a matrix nor a number (recorded for a
/// list; the others are the classes of NetLogo's values of those kinds).
fn java_class(v: &Value) -> &'static str {
    match v {
        Value::List(_) => "org.nlogo.core.LogoList",
        Value::String(_) => "java.lang.String",
        Value::Boolean(_) => "java.lang.Boolean",
        Value::Nobody => "org.nlogo.core.Nobody$",
        Value::Turtle(_) => "org.nlogo.agent.Turtle",
        Value::Patch(_) => "org.nlogo.agent.Patch",
        Value::Link(_) => "org.nlogo.agent.Link",
        Value::AgentSet(_) => "org.nlogo.agent.AgentSet",
        Value::Anonymous(_) => "org.nlogo.nvm.AnonymousProcedure",
        _ => "java.lang.Object",
    }
}

/// An operand of the arithmetic: a matrix or a number.
enum Operand {
    Matrix(Matrix),
    Number(f64),
}

impl Machine<'_> {
    fn matrix_arg(&mut self, args: &[Node], i: usize, env: Env) -> Result<Arc<ExtValue>> {
        match self.arg(args, i, env)? {
            Value::Ext(e) if matches!(&*e, ExtValue::Matrix(_)) => Ok(e),
            other => Err(failed(format!(
                "not a matrix: {}",
                dump(self.world, &other, false)
            ))),
        }
    }

    /// A copy of the matrix argument.
    fn matrix_copy(&mut self, args: &[Node], i: usize, env: Env) -> Result<Matrix> {
        let m = self.matrix_arg(args, i, env)?;
        let ExtValue::Matrix(m) = &*m else {
            unreachable!("a matrix")
        };
        Ok(lock(m).clone())
    }

    /// A whole number argument, as NetLogo takes an index (the fraction dropped).
    fn whole_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<i64> {
        Ok(self.number_arg(prim, args, i, env)? as i64)
    }

    fn numbers_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Vec<f64>> {
        Ok(self
            .list_arg(prim, args, i, env)?
            .iter()
            .map(entry)
            .collect())
    }

    fn operand(&mut self, args: &[Node], i: usize, env: Env) -> Result<Operand> {
        match self.arg(args, i, env)? {
            Value::Number(n) => Ok(Operand::Number(n)),
            Value::Ext(e) if matches!(&*e, ExtValue::Matrix(_)) => {
                let ExtValue::Matrix(m) = &*e else {
                    unreachable!("a matrix")
                };
                Ok(Operand::Matrix(lock(m).clone()))
            }
            other => Err(failed(format!(
                "Inputs must be matrices or numbers but found a class {}",
                java_class(&other)
            ))),
        }
    }

    /// A nested list as the rows of a matrix (or, `columns`, as its columns).
    fn matrix_from_lists(
        &mut self,
        prim: Prim,
        args: &[Node],
        columns: bool,
        env: Env,
    ) -> Result<Value> {
        let outer = self.list_arg(prim, args, 0, env)?;
        if outer.is_empty() {
            return Err(failed("input list was empty"));
        }
        let mut lists = Vec::with_capacity(outer.len());
        for item in outer.iter() {
            match item {
                Value::List(items) => lists.push(items.iter().map(entry).collect::<Vec<f64>>()),
                _ => {
                    return Err(failed(
                        "To convert a nested list into a matrix, there must be exactly two levels of nesting -- e.g. [[1 2 3] [4 5 6]] creates a good 2x3 matrix.",
                    ));
                }
            }
        }
        if lists.iter().all(Vec::is_empty) {
            return Err(failed("input list contained only empty lists"));
        }
        if lists.iter().any(|l| l.len() != lists[0].len()) {
            return Err(failed(
                "To convert a nested list into a matrix, all nested lists must be the same \
                 length -- e.g. [[1 2 3 4] [1 2 3]] is invalid, because row 1 has one more entry.",
            ));
        }
        let m = Matrix::new(lists);
        Ok(matrix_value(if columns { m.transpose() } else { m }))
    }

    /// `matrix:times`, `matrix:plus`, `matrix:minus` and `matrix:times-element-wise` over their
    /// arguments, left to right; numbers act on every entry.
    fn arithmetic(&mut self, op: MatrixOp, args: &[Node], env: Env) -> Result<Value> {
        let mut operands = Vec::with_capacity(args.len());
        for i in 0..args.len() {
            operands.push(self.operand(args, i, env)?);
        }
        let mut acc = operands.remove(0);
        for next in operands {
            acc = combine(op, acc, next)?;
        }
        match acc {
            Operand::Matrix(m) => Ok(matrix_value(m)),
            Operand::Number(_) => Err(failed("At least one input must be a matrix.")),
        }
    }

    pub(crate) fn exec_matrix(&mut self, op: MatrixOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Matrix(op);
        let m = self.matrix_arg(args, 0, env)?;
        let ExtValue::Matrix(m) = &*m else {
            unreachable!("a matrix")
        };
        match op {
            MatrixOp::Set => {
                let r = self.whole_arg(prim, args, 1, env)?;
                let c = self.whole_arg(prim, args, 2, env)?;
                let v = self.number_arg(prim, args, 3, env)?;
                let mut m = lock(m);
                let (i, j) = cell(&m, r, c)?;
                m.rows[i][j] = v;
            }
            MatrixOp::SetRow => {
                let r = self.whole_arg(prim, args, 1, env)?;
                let xs = self.numbers_arg(prim, args, 2, env)?;
                let mut m = lock(m);
                let i = line(&m, r, false)?;
                if xs.len() != m.cols {
                    return Err(failed(format!(
                        "The length of the given list ({}) is different from the length of the \
                         matrix row ({}).",
                        xs.len(),
                        m.cols
                    )));
                }
                m.rows[i] = xs;
            }
            MatrixOp::SetColumn => {
                let c = self.whole_arg(prim, args, 1, env)?;
                let xs = self.numbers_arg(prim, args, 2, env)?;
                let mut m = lock(m);
                let j = line(&m, c, true)?;
                if xs.len() != m.rows.len() {
                    return Err(failed(format!(
                        "The length of the given list ({}) is different from the length of the \
                         matrix column ({}).",
                        xs.len(),
                        m.rows.len()
                    )));
                }
                for (row, x) in m.rows.iter_mut().zip(xs) {
                    row[j] = x;
                }
            }
            MatrixOp::SwapRows | MatrixOp::SwapColumns => {
                let a = self.whole_arg(prim, args, 1, env)?;
                let b = self.whole_arg(prim, args, 2, env)?;
                let mut m = lock(m);
                let columns = op == MatrixOp::SwapColumns;
                let (a, b) = (line(&m, a, columns)?, line(&m, b, columns)?);
                if columns {
                    for row in &mut m.rows {
                        row.swap(a, b);
                    }
                } else {
                    m.rows.swap(a, b);
                }
            }
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a reporter, not a command",
                    op.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    pub(crate) fn eval_matrix(&mut self, op: MatrixOp, args: &[Node], env: Env) -> Result<Value> {
        use MatrixOp::*;
        let prim = Prim::Matrix(op);
        Ok(match op {
            MakeConstant => {
                let r = self.whole_arg(prim, args, 0, env)?.max(0) as usize;
                let c = self.whole_arg(prim, args, 1, env)?.max(0) as usize;
                let v = self.number_arg(prim, args, 2, env)?;
                matrix_value(Matrix {
                    rows: vec![vec![v; c]; r],
                    cols: c,
                })
            }
            MakeIdentity => {
                let n = self.whole_arg(prim, args, 0, env)?.max(0) as usize;
                matrix_value(Matrix {
                    rows: (0..n)
                        .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
                        .collect(),
                    cols: n,
                })
            }
            FromRowList => self.matrix_from_lists(prim, args, false, env)?,
            FromColumnList => self.matrix_from_lists(prim, args, true, env)?,
            ToRowList => rows_value(&self.matrix_copy(args, 0, env)?.rows),
            ToColumnList => rows_value(&self.matrix_copy(args, 0, env)?.transpose().rows),
            Copy => matrix_value(self.matrix_copy(args, 0, env)?),
            PrettyPrintText => Value::string(&self.matrix_copy(args, 0, env)?.pretty()),
            Get => {
                let m = self.matrix_copy(args, 0, env)?;
                let r = self.whole_arg(prim, args, 1, env)?;
                let c = self.whole_arg(prim, args, 2, env)?;
                let (i, j) = cell(&m, r, c)?;
                Value::Number(m.rows[i][j])
            }
            GetRow => {
                let m = self.matrix_copy(args, 0, env)?;
                let r = self.whole_arg(prim, args, 1, env)?;
                list(&m.rows[line(&m, r, false)?])
            }
            GetColumn => {
                let m = self.matrix_copy(args, 0, env)?;
                let c = self.whole_arg(prim, args, 1, env)?;
                list(&m.column(line(&m, c, true)?))
            }
            SetAndReport => {
                let mut m = self.matrix_copy(args, 0, env)?;
                let r = self.whole_arg(prim, args, 1, env)?;
                let c = self.whole_arg(prim, args, 2, env)?;
                let v = self.number_arg(prim, args, 3, env)?;
                let (i, j) = cell(&m, r, c)?;
                m.rows[i][j] = v;
                matrix_value(m)
            }
            Dimensions => {
                let m = self.matrix_copy(args, 0, env)?;
                list(&[m.rows.len() as f64, m.cols as f64])
            }
            Submatrix => {
                let m = self.matrix_copy(args, 0, env)?;
                let r1 = self.whole_arg(prim, args, 1, env)?;
                let c1 = self.whole_arg(prim, args, 2, env)?;
                let r2 = self.whole_arg(prim, args, 3, env)?;
                let c2 = self.whole_arg(prim, args, 4, env)?;
                let (rows, cols) = (m.rows.len() as i64, m.cols as i64);
                let check = |what: &str, v: i64, low: i64, high: i64| {
                    if v < low || v > high {
                        Err(failed(format!(
                            "{what} index ({v}) is invalid.  Should be between {low} and {high} \
                             inclusive."
                        )))
                    } else {
                        Ok(v as usize)
                    }
                };
                let r1 = check("Start row", r1, 0, rows - 1)?;
                let c1 = check("Start column", c1, 0, cols - 1)?;
                let r2 = check("End row", r2, r1 as i64 + 1, rows)?;
                let c2 = check("End column", c2, c1 as i64 + 1, cols)?;
                matrix_value(Matrix::new(
                    m.rows[r1..r2].iter().map(|r| r[c1..c2].to_vec()).collect(),
                ))
            }
            Map => {
                let f = self.closure_arg(prim, args, 0, env)?;
                let mut ms = Vec::new();
                for i in 1..args.len() {
                    ms.push(self.matrix_copy(args, i, env)?);
                }
                let first = ms[0].clone();
                if let Some(other) = ms
                    .iter()
                    .find(|o| o.rows.len() != first.rows.len() || o.cols != first.cols)
                {
                    return Err(failed(same_size(&first, other)));
                }
                let mut rows = Vec::with_capacity(first.rows.len());
                for i in 0..first.rows.len() {
                    let mut row = Vec::with_capacity(first.cols);
                    for j in 0..first.cols {
                        let inputs: Vec<Value> =
                            ms.iter().map(|m| Value::Number(m.rows[i][j])).collect();
                        match self.report_closure(&f, &inputs, env)? {
                            Value::Number(n) => row.push(n),
                            other => {
                                return Err(failed(format!(
                                    "the reporter gave {}, not a number",
                                    dump(self.world, &other, true)
                                )));
                            }
                        }
                    }
                    rows.push(row);
                }
                matrix_value(Matrix {
                    rows,
                    cols: first.cols,
                })
            }
            // NetLogo changes the matrix itself and reports it (recorded).
            TimesScalar => {
                // Either order: a number first and then the matrix is taken as well.
                let first = self.arg(args, 0, env)?;
                let (m, s) = match first {
                    Value::Number(s) => (self.matrix_arg(args, 1, env)?, s),
                    _ => {
                        let m = self.matrix_arg(args, 0, env)?;
                        (m, self.number_arg(prim, args, 1, env)?)
                    }
                };
                if let ExtValue::Matrix(cell) = &*m {
                    let mut cell = lock(cell);
                    *cell = cell.map(|x| x * s);
                }
                Value::Ext(m)
            }
            PlusScalar => {
                let m = self.matrix_copy(args, 0, env)?;
                let s = self.number_arg(prim, args, 1, env)?;
                matrix_value(m.map(|x| x + s))
            }
            Times | TimesInfix | Plus | PlusInfix | Minus | MinusInfix | TimesElementWise => {
                self.arithmetic(op, args, env)?
            }
            Transpose => matrix_value(self.matrix_copy(args, 0, env)?.transpose()),
            Inverse => {
                let m = self.matrix_copy(args, 0, env)?;
                let n = m.rows.len();
                let identity: Vec<Vec<f64>> = (0..n)
                    .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
                    .collect();
                matrix_value(Matrix::new(
                    linalg::solve(&m.rows, &identity).map_err(failed)?,
                ))
            }
            Det => {
                let m = self.matrix_copy(args, 0, env)?;
                Value::Number(
                    linalg::lu(&m.rows)
                        .and_then(|lu| lu.det())
                        .map_err(failed)?,
                )
            }
            Solve => {
                let a = self.matrix_copy(args, 0, env)?;
                let b = self.matrix_copy(args, 1, env)?;
                matrix_value(Matrix::new(
                    linalg::solve(&a.rows, &b.rows).map_err(failed)?,
                ))
            }
            Rank => Value::Number(linalg::rank(&self.matrix_copy(args, 0, env)?.rows) as f64),
            Cond => Value::Number(linalg::cond(&self.matrix_copy(args, 0, env)?.rows)),
            Trace => {
                let m = self.matrix_copy(args, 0, env)?;
                let n = m.rows.len().min(m.cols);
                Value::Number((0..n).map(|i| m.rows[i][i]).sum())
            }
            RealEigenvalues | ImaginaryEigenvalues | Eigenvectors => {
                let m = self.matrix_copy(args, 0, env)?;
                if m.rows.len() != m.cols {
                    return Err(failed("Matrix must be square."));
                }
                let e = linalg::eigen(&m.rows);
                match op {
                    RealEigenvalues => list(&e.real),
                    ImaginaryEigenvalues => list(&e.imaginary),
                    _ => matrix_value(Matrix::new(e.vectors)),
                }
            }
            Regress => {
                let m = self.matrix_copy(args, 0, env)?;
                let y = m.column(0);
                let x: Vec<Vec<f64>> = m.rows.iter().map(|r| r[1..].to_vec()).collect();
                let (coefficients, fit) = regress(&y, &x)?;
                Value::list(vec![list(&coefficients), list(&fit)])
            }
            ForecastLinearGrowth | ForecastCompoundGrowth | ForecastContinuousGrowth => {
                let ys = self.numbers_arg(prim, args, 0, env)?;
                if ys.is_empty() {
                    return Err(failed("The input list is empty."));
                }
                let n = ys.len() as f64;
                let t: Vec<Vec<f64>> = (0..ys.len()).map(|i| vec![i as f64]).collect();
                if op == ForecastLinearGrowth {
                    let (b, fit) = regress(&ys, &t)?;
                    list(&[b[0] + b[1] * n, b[0], b[1], fit[0]])
                } else {
                    if let Some(i) = ys.iter().position(|y| *y <= 0.0) {
                        return Err(failed(format!(
                            "Item {i} of the input list is zero or negative."
                        )));
                    }
                    let logs: Vec<f64> = ys.iter().map(|y| y.ln()).collect();
                    let (b, fit) = regress(&logs, &t)?;
                    let constant = b[0].exp();
                    if op == ForecastCompoundGrowth {
                        let proportion = b[1].exp();
                        list(&[constant * proportion.powf(n), constant, proportion, fit[0]])
                    } else {
                        list(&[constant * (b[1] * n).exp(), constant, b[1], fit[0]])
                    }
                }
            }
            Set | SetRow | SetColumn | SwapRows | SwapColumns => {
                return Err(Error::runtime(format!(
                    "{} is a command, not a reporter",
                    op.name()
                )));
            }
        })
    }
}

/// The row and column of a cell, or NetLogo's message: "(5,5) are not valid indices for a
/// matrix with dimensions  2x3".
fn cell(m: &Matrix, r: i64, c: i64) -> Result<(usize, usize)> {
    if r < 0 || c < 0 || r as usize >= m.rows.len() || c as usize >= m.cols {
        return Err(failed(format!(
            "({r},{c}) are not valid indices for a matrix with dimensions  {}",
            m.dimensions()
        )));
    }
    Ok((r as usize, c as usize))
}

/// A row (or column) index, or NetLogo's message: "(2) is not valid indices for a matrix with
/// dimensions  2x3".
fn line(m: &Matrix, i: i64, column: bool) -> Result<usize> {
    let len = if column { m.cols } else { m.rows.len() };
    if i < 0 || i as usize >= len {
        return Err(failed(format!(
            "({i}) is not valid indices for a matrix with dimensions  {}",
            m.dimensions()
        )));
    }
    Ok(i as usize)
}

/// NetLogo's message for matrices of two sizes.
fn same_size(needed: &Matrix, found: &Matrix) -> String {
    format!(
        "Matrices must have the same number of rows and columns. Needed a matrix with {} rows \
         and {} columns, but found a matrix with {} rows and {} columns.",
        needed.rows.len(),
        needed.cols,
        found.rows.len(),
        found.cols
    )
}

/// One step of the arithmetic.
fn combine(op: MatrixOp, a: Operand, b: Operand) -> Result<Operand> {
    use MatrixOp::*;
    let elementwise = |a: &Matrix, b: &Matrix, f: fn(f64, f64) -> f64| -> Result<Matrix> {
        if a.rows.len() != b.rows.len() || a.cols != b.cols {
            return Err(failed(same_size(a, b)));
        }
        Ok(Matrix {
            rows: a
                .rows
                .iter()
                .zip(&b.rows)
                .map(|(x, y)| x.iter().zip(y).map(|(x, y)| f(*x, *y)).collect())
                .collect(),
            cols: a.cols,
        })
    };
    let f: fn(f64, f64) -> f64 = match op {
        Plus | PlusInfix => |x, y| x + y,
        Minus | MinusInfix => |x, y| x - y,
        _ => |x, y| x * y,
    };
    Ok(match (a, b) {
        (Operand::Number(x), Operand::Number(y)) => Operand::Number(f(x, y)),
        (Operand::Matrix(m), Operand::Number(y)) => Operand::Matrix(m.map(|x| f(x, y))),
        (Operand::Number(x), Operand::Matrix(m)) => Operand::Matrix(m.map(|y| f(x, y))),
        (Operand::Matrix(a), Operand::Matrix(b)) => match op {
            Times | TimesInfix => {
                if a.cols != b.rows.len() {
                    return Err(failed("Matrix inner dimensions must agree."));
                }
                let rows = a
                    .rows
                    .iter()
                    .map(|r| {
                        (0..b.cols)
                            .map(|j| {
                                let mut s = 0.0;
                                for (k, x) in r.iter().enumerate() {
                                    s += x * b.rows[k][j];
                                }
                                s
                            })
                            .collect()
                    })
                    .collect();
                Operand::Matrix(Matrix { rows, cols: b.cols })
            }
            _ => Operand::Matrix(elementwise(&a, &b, f)?),
        },
    })
}

/// An ordinary least-squares regression of `y` on the columns of `x` and a constant: the
/// constant and the coefficients, then R², the total sum of squares and the residual sum of
/// squares (the extension's documentation).
fn regress(y: &[f64], x: &[Vec<f64>]) -> Result<(Vec<f64>, Vec<f64>)> {
    let design: Vec<Vec<f64>> = x
        .iter()
        .map(|r| std::iter::once(1.0).chain(r.iter().copied()).collect())
        .collect();
    let ys: Vec<Vec<f64>> = y.iter().map(|v| vec![*v]).collect();
    let b: Vec<f64> = linalg::solve(&design, &ys)
        .map_err(failed)?
        .into_iter()
        .map(|r| r[0])
        .collect();
    let mean = y.iter().sum::<f64>() / y.len() as f64;
    let total: f64 = y.iter().map(|v| (v - mean) * (v - mean)).sum();
    let residual: f64 = design
        .iter()
        .zip(y)
        .map(|(row, v)| {
            let fit: f64 = row.iter().zip(&b).map(|(x, c)| x * c).sum();
            (v - fit) * (v - fit)
        })
        .sum();
    Ok((b, vec![1.0 - residual / total, total, residual]))
}
