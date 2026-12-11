//! The linear algebra the `matrix` extension reports, written from the
//! classical algorithms its library (JAMA, which is in the public domain) is known to use, as
//! they are published: LU decomposition with partial pivoting by dot products (Doolittle),
//! Householder QR, and for eigenvalues the EISPACK routines tred2 and tql2 (a symmetric
//! matrix) and orthes and hqr2 (any other), from Wilkinson and Reinsch, "Handbook for Automatic
//! Computation, Volume II: Linear Algebra" (1971), in the order of arithmetic they give. Every
//! number `crates/logos-native-bridge/tests/matrix.rs` records (inverses, determinants,
//! solutions, eigenvalues and eigenvectors, regressions) is NetLogo 7.0.4's to the last bit.
//! The singular values, for `matrix:rank` and `matrix:cond`, come from JAMA's own
//! Golub-Kahan-Reinsch routine, in its order of arithmetic; the rank counts those above the
//! usual tolerance: the number of rows or columns, whichever is more, times the largest singular
//! value times 2^-52.
//!
//! A matrix here is its rows, each of the same length. The loops keep the published
//! algorithms' indices, so their arithmetic's order is plain to see.
#![allow(clippy::needless_range_loop, clippy::manual_memcpy)]

/// 2^-52, the gap between 1 and the next double.
const EPS: f64 = f64::EPSILON;

/// sqrt(a² + b²) without overflow or underflow, as the library computes it.
fn hypot(a: f64, b: f64) -> f64 {
    if a.abs() > b.abs() {
        let r = b / a;
        a.abs() * (1.0 + r * r).sqrt()
    } else if b != 0.0 {
        let r = a / b;
        b.abs() * (1.0 + r * r).sqrt()
    } else {
        0.0
    }
}

fn columns(a: &[Vec<f64>]) -> usize {
    a.first().map_or(0, Vec::len)
}

/// An LU decomposition: L (unit lower) and U in one matrix, the rows' order, and the
/// permutation's sign.
pub(super) struct Lu {
    lu: Vec<Vec<f64>>,
    piv: Vec<usize>,
    sign: f64,
}

/// The LU decomposition of an m by n matrix. As NetLogo's library does, it fails for a matrix
/// with more columns than rows, with Java's message for the row that isn't there ("Index 2 out
/// of bounds for length 2", recorded).
pub(super) fn lu(a: &[Vec<f64>]) -> Result<Lu, String> {
    let (m, n) = (a.len(), columns(a));
    let mut lu = a.to_vec();
    let mut piv: Vec<usize> = (0..m).collect();
    let mut sign = 1.0;
    let mut col = vec![0.0; m];
    for j in 0..n {
        for i in 0..m {
            col[i] = lu[i][j];
        }
        for i in 0..m {
            let mut s = 0.0;
            for (k, c) in col.iter().enumerate().take(i.min(j)) {
                s += lu[i][k] * c;
            }
            col[i] -= s;
            lu[i][j] = col[i];
        }
        let mut p = j;
        for i in j + 1..m {
            if col[i].abs() > col[p].abs() {
                p = i;
            }
        }
        if p != j {
            lu.swap(p, j);
            piv.swap(p, j);
            sign = -sign;
        }
        if j >= m {
            return Err(format!("Index {j} out of bounds for length {m}"));
        }
        if lu[j][j] != 0.0 {
            for i in j + 1..m {
                lu[i][j] /= lu[j][j];
            }
        }
    }
    Ok(Lu { lu, piv, sign })
}

impl Lu {
    /// The determinant: the permutation's sign times U's diagonal.
    pub(super) fn det(&self) -> Result<f64, String> {
        let (m, n) = (self.lu.len(), columns(&self.lu));
        if m != n {
            return Err("Matrix must be square.".into());
        }
        let mut d = self.sign;
        for j in 0..n {
            d *= self.lu[j][j];
        }
        Ok(d)
    }

    /// The X with A X = B.
    pub(super) fn solve(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
        let n = columns(&self.lu);
        if b.len() != self.lu.len() {
            return Err("Matrix row dimensions must agree.".into());
        }
        if (0..n).any(|j| self.lu[j][j] == 0.0) {
            return Err("Matrix is singular.".into());
        }
        let nx = columns(b);
        let mut x: Vec<Vec<f64>> = self.piv.iter().map(|&p| b[p].clone()).collect();
        for k in 0..n {
            for i in k + 1..n {
                for j in 0..nx {
                    x[i][j] -= x[k][j] * self.lu[i][k];
                }
            }
        }
        for k in (0..n).rev() {
            for j in 0..nx {
                x[k][j] /= self.lu[k][k];
            }
            for i in 0..k {
                for j in 0..nx {
                    x[i][j] -= x[k][j] * self.lu[i][k];
                }
            }
        }
        x.truncate(n);
        Ok(x)
    }
}

/// A Householder QR decomposition: the Householder vectors below R's diagonal, and R's
/// diagonal.
pub(super) struct Qr {
    qr: Vec<Vec<f64>>,
    rdiag: Vec<f64>,
}

pub(super) fn qr(a: &[Vec<f64>]) -> Qr {
    let n = columns(a);
    let mut qr = a.to_vec();
    let mut rdiag = vec![0.0; n];
    for k in 0..n {
        let mut nrm = 0.0;
        for row in qr.iter().skip(k) {
            nrm = hypot(nrm, row[k]);
        }
        if nrm != 0.0 {
            if qr[k][k] < 0.0 {
                nrm = -nrm;
            }
            for row in qr.iter_mut().skip(k) {
                row[k] /= nrm;
            }
            qr[k][k] += 1.0;
            for j in k + 1..n {
                let mut s = 0.0;
                for row in qr.iter().skip(k) {
                    s += row[k] * row[j];
                }
                s = -s / qr[k][k];
                for row in qr.iter_mut().skip(k) {
                    row[j] += s * row[k];
                }
            }
        }
        rdiag[k] = -nrm;
    }
    Qr { qr, rdiag }
}

impl Qr {
    /// The least-squares X of A X = B.
    pub(super) fn solve(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
        let (m, n) = (self.qr.len(), self.rdiag.len());
        if b.len() != m {
            return Err("Matrix row dimensions must agree.".into());
        }
        if self.rdiag.contains(&0.0) {
            return Err("Matrix is rank deficient.".into());
        }
        let nx = columns(b);
        let mut x = b.to_vec();
        for k in 0..n {
            for j in 0..nx {
                let mut s = 0.0;
                for i in k..m {
                    s += self.qr[i][k] * x[i][j];
                }
                s = -s / self.qr[k][k];
                for i in k..m {
                    x[i][j] += s * self.qr[i][k];
                }
            }
        }
        for k in (0..n).rev() {
            for j in 0..nx {
                x[k][j] /= self.rdiag[k];
            }
            for i in 0..k {
                for j in 0..nx {
                    x[i][j] -= x[k][j] * self.qr[i][k];
                }
            }
        }
        x.truncate(n);
        Ok(x)
    }
}

/// A X = B, as the library solves it: by LU for a square A, by least squares (QR) for another.
pub(super) fn solve(a: &[Vec<f64>], b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
    if a.len() == columns(a) {
        lu(a)?.solve(b)
    } else {
        qr(a).solve(b)
    }
}

/// The singular values of a matrix, in order, from the Golub-Kahan-Reinsch algorithm as JAMA's
/// `SingularValueDecomposition` has it (a bidiagonal form by Householder steps, then implicit QR
/// steps with deflation), in its order of arithmetic, which is what the extension's `rank` and
/// `cond` give the last bit of. The vectors are not kept: they take no part in the values.
pub(super) fn singular_values(a: &[Vec<f64>]) -> Vec<f64> {
    let m = a.len();
    let n = columns(a);
    if m == 0 || n == 0 {
        return Vec::new();
    }
    let mut a: Vec<Vec<f64>> = a.to_vec();
    let nu = m.min(n);
    let mut s = vec![0.0; (m + 1).min(n)];
    let mut e = vec![0.0; n];
    let mut work = vec![0.0; m];
    let nct = (m - 1).min(n);
    let nrt = if n >= 2 { (n - 2).min(m) } else { 0 };
    for k in 0..nct.max(nrt) {
        if k < nct {
            // The transformation of the k-th column, the diagonal element in s[k].
            s[k] = 0.0;
            for i in k..m {
                s[k] = hypot(s[k], a[i][k]);
            }
            if s[k] != 0.0 {
                if a[k][k] < 0.0 {
                    s[k] = -s[k];
                }
                for i in k..m {
                    a[i][k] /= s[k];
                }
                a[k][k] += 1.0;
            }
            s[k] = -s[k];
        }
        for j in k + 1..n {
            if k < nct && s[k] != 0.0 {
                let mut t = 0.0;
                for i in k..m {
                    t += a[i][k] * a[i][j];
                }
                t = -t / a[k][k];
                for i in k..m {
                    a[i][j] += t * a[i][k];
                }
            }
            e[j] = a[k][j];
        }
        if k < nrt {
            // The row transformation, the super-diagonal element in e[k].
            e[k] = 0.0;
            for i in k + 1..n {
                e[k] = hypot(e[k], e[i]);
            }
            if e[k] != 0.0 {
                if e[k + 1] < 0.0 {
                    e[k] = -e[k];
                }
                for i in k + 1..n {
                    e[i] /= e[k];
                }
                e[k + 1] += 1.0;
            }
            e[k] = -e[k];
            if k + 1 < m && e[k] != 0.0 {
                for i in k + 1..m {
                    work[i] = 0.0;
                }
                for j in k + 1..n {
                    for i in k + 1..m {
                        work[i] += e[j] * a[i][j];
                    }
                }
                for j in k + 1..n {
                    let t = -e[j] / e[k + 1];
                    for i in k + 1..m {
                        a[i][j] += t * work[i];
                    }
                }
            }
        }
    }
    // The final bidiagonal matrix of order p.
    let mut p = n.min(m + 1);
    if nct < n {
        s[nct] = a[nct][nct];
    }
    if m < p {
        s[p - 1] = 0.0;
    }
    if nrt + 1 < p {
        e[nrt] = a[nrt][p - 1];
    }
    e[p - 1] = 0.0;
    let _ = nu;
    // The iteration for the singular values.
    let pp = p - 1;
    let eps = 2f64.powi(-52);
    let tiny = 2f64.powi(-966);
    while p > 0 {
        let mut k: isize = p as isize - 2;
        while k >= 0 {
            let ku = k as usize;
            if e[ku].abs() <= tiny + eps * (s[ku].abs() + s[ku + 1].abs()) {
                e[ku] = 0.0;
                break;
            }
            k -= 1;
        }
        let kase;
        if k == p as isize - 2 {
            kase = 4;
        } else {
            let mut ks: isize = p as isize - 1;
            while ks >= k {
                if ks == k {
                    break;
                }
                let ksu = ks as usize;
                let t = (if ksu != p { e[ksu].abs() } else { 0.0 })
                    + (if ks != k + 1 { e[ksu - 1].abs() } else { 0.0 });
                if s[ksu].abs() <= tiny + eps * t {
                    s[ksu] = 0.0;
                    break;
                }
                ks -= 1;
            }
            if ks == k {
                kase = 3;
            } else if ks == p as isize - 1 {
                kase = 1;
            } else {
                kase = 2;
                k = ks;
            }
        }
        k += 1;
        let k = k as usize;
        match kase {
            // Deflate negligible s(p).
            1 => {
                let mut f = e[p - 2];
                e[p - 2] = 0.0;
                let mut j = p - 2;
                loop {
                    let t = hypot(s[j], f);
                    let cs = s[j] / t;
                    let sn = f / t;
                    s[j] = t;
                    if j != k {
                        f = -sn * e[j - 1];
                        e[j - 1] *= cs;
                    }
                    if j == k {
                        break;
                    }
                    j -= 1;
                }
            }
            // Split at negligible s(k).
            2 => {
                let mut f = e[k - 1];
                e[k - 1] = 0.0;
                for j in k..p {
                    let t = hypot(s[j], f);
                    let cs = s[j] / t;
                    let sn = f / t;
                    s[j] = t;
                    f = -sn * e[j];
                    e[j] *= cs;
                }
            }
            // One QR step.
            3 => {
                let scale = s[p - 1]
                    .abs()
                    .max(s[p - 2].abs())
                    .max(e[p - 2].abs())
                    .max(s[k].abs())
                    .max(e[k].abs());
                let sp = s[p - 1] / scale;
                let spm1 = s[p - 2] / scale;
                let epm1 = e[p - 2] / scale;
                let sk = s[k] / scale;
                let ek = e[k] / scale;
                let b = ((spm1 + sp) * (spm1 - sp) + epm1 * epm1) / 2.0;
                let c = (sp * epm1) * (sp * epm1);
                let mut shift = 0.0;
                if b != 0.0 || c != 0.0 {
                    shift = (b * b + c).sqrt();
                    if b < 0.0 {
                        shift = -shift;
                    }
                    shift = c / (b + shift);
                }
                let mut f = (sk + sp) * (sk - sp) + shift;
                let mut g = sk * ek;
                for j in k..p - 1 {
                    let mut t = hypot(f, g);
                    let mut cs = f / t;
                    let mut sn = g / t;
                    if j != k {
                        e[j - 1] = t;
                    }
                    f = cs * s[j] + sn * e[j];
                    e[j] = cs * e[j] - sn * s[j];
                    g = sn * s[j + 1];
                    s[j + 1] *= cs;
                    t = hypot(f, g);
                    cs = f / t;
                    sn = g / t;
                    s[j] = t;
                    f = cs * e[j] + sn * s[j + 1];
                    s[j + 1] = -sn * e[j] + cs * s[j + 1];
                    g = sn * e[j + 1];
                    e[j + 1] *= cs;
                }
                e[p - 2] = f;
            }
            // Convergence.
            _ => {
                let mut k = k;
                if s[k] <= 0.0 {
                    s[k] = if s[k] < 0.0 { -s[k] } else { 0.0 };
                }
                while k < pp {
                    if s[k] >= s[k + 1] {
                        break;
                    }
                    s.swap(k, k + 1);
                    k += 1;
                }
                p -= 1;
            }
        }
    }
    s.truncate(m.min(n));
    s
}

/// The condition number: the largest singular value over the smallest (0 columns or rows:
/// 0), as the library has it.
pub(super) fn cond(a: &[Vec<f64>]) -> f64 {
    let s = singular_values(a);
    match (s.first(), s.last()) {
        (Some(hi), Some(lo)) => hi / lo,
        _ => 0.0,
    }
}

/// The numerical rank: the singular values above the tolerance.
pub(super) fn rank(a: &[Vec<f64>]) -> usize {
    let s = singular_values(a);
    let tol = (a.len().max(columns(a)) as f64) * s.first().copied().unwrap_or(0.0) * EPS;
    s.iter().filter(|v| **v > tol).count()
}

/// Eigenvalues (real and imaginary parts) and eigenvectors (as columns; a complex pair's
/// real and imaginary parts in two columns), of a square matrix.
pub(super) struct Eigen {
    pub real: Vec<f64>,
    pub imaginary: Vec<f64>,
    pub vectors: Vec<Vec<f64>>,
}

pub(super) fn eigen(a: &[Vec<f64>]) -> Eigen {
    let n = a.len();
    let symmetric = (0..n).all(|i| (0..n).all(|j| a[i][j] == a[j][i]));
    let mut d = vec![0.0; n];
    let mut e = vec![0.0; n];
    let mut v = a.to_vec();
    if symmetric {
        tred2(&mut v, &mut d, &mut e);
        tql2(&mut v, &mut d, &mut e);
    } else {
        let mut h = a.to_vec();
        orthes(&mut h, &mut v);
        hqr2(&mut h, &mut v, &mut d, &mut e);
    }
    Eigen {
        real: d,
        imaginary: e,
        vectors: v,
    }
}

/// Householder's reduction of a symmetric matrix (in `v`) to tridiagonal form (EISPACK tred2):
/// the diagonal in `d`, the subdiagonal in `e`, the transformation in `v`.
fn tred2(v: &mut [Vec<f64>], d: &mut [f64], e: &mut [f64]) {
    let n = d.len();
    if n == 0 {
        return;
    }
    for j in 0..n {
        d[j] = v[n - 1][j];
    }
    for i in (1..n).rev() {
        let mut scale = 0.0;
        let mut h = 0.0;
        for dk in d.iter().take(i) {
            scale += dk.abs();
        }
        if scale == 0.0 {
            e[i] = d[i - 1];
            for j in 0..i {
                d[j] = v[i - 1][j];
                v[i][j] = 0.0;
                v[j][i] = 0.0;
            }
        } else {
            for dk in d.iter_mut().take(i) {
                *dk /= scale;
                h += *dk * *dk;
            }
            let mut f = d[i - 1];
            let mut g = h.sqrt();
            if f > 0.0 {
                g = -g;
            }
            e[i] = scale * g;
            h -= f * g;
            d[i - 1] = f - g;
            for ej in e.iter_mut().take(i) {
                *ej = 0.0;
            }
            for j in 0..i {
                f = d[j];
                v[j][i] = f;
                g = e[j] + v[j][j] * f;
                for k in j + 1..i {
                    g += v[k][j] * d[k];
                    e[k] += v[k][j] * f;
                }
                e[j] = g;
            }
            f = 0.0;
            for j in 0..i {
                e[j] /= h;
                f += e[j] * d[j];
            }
            let hh = f / (h + h);
            for j in 0..i {
                e[j] -= hh * d[j];
            }
            for j in 0..i {
                f = d[j];
                g = e[j];
                for k in j..i {
                    v[k][j] -= f * e[k] + g * d[k];
                }
                d[j] = v[i - 1][j];
                v[i][j] = 0.0;
            }
        }
        d[i] = h;
    }
    for i in 0..n - 1 {
        v[n - 1][i] = v[i][i];
        v[i][i] = 1.0;
        let h = d[i + 1];
        if h != 0.0 {
            for k in 0..=i {
                d[k] = v[k][i + 1] / h;
            }
            for j in 0..=i {
                let mut g = 0.0;
                for k in 0..=i {
                    g += v[k][i + 1] * v[k][j];
                }
                for k in 0..=i {
                    v[k][j] -= g * d[k];
                }
            }
        }
        for row in v.iter_mut().take(i + 1) {
            row[i + 1] = 0.0;
        }
    }
    for j in 0..n {
        d[j] = v[n - 1][j];
        v[n - 1][j] = 0.0;
    }
    v[n - 1][n - 1] = 1.0;
    e[0] = 0.0;
}

/// The eigenvalues and eigenvectors of a symmetric tridiagonal matrix by the QL algorithm
/// with implicit shifts (EISPACK tql2), sorted by value, smallest first.
fn tql2(v: &mut [Vec<f64>], d: &mut [f64], e: &mut [f64]) {
    let n = d.len();
    if n == 0 {
        return;
    }
    for i in 1..n {
        e[i - 1] = e[i];
    }
    e[n - 1] = 0.0;
    let mut f = 0.0;
    let mut tst1: f64 = 0.0;
    for l in 0..n {
        tst1 = tst1.max(d[l].abs() + e[l].abs());
        let mut m = l;
        while m < n {
            if e[m].abs() <= EPS * tst1 {
                break;
            }
            m += 1;
        }
        if m > l {
            loop {
                let mut g = d[l];
                let mut p = (d[l + 1] - g) / (2.0 * e[l]);
                let mut r = hypot(p, 1.0);
                if p < 0.0 {
                    r = -r;
                }
                d[l] = e[l] / (p + r);
                d[l + 1] = e[l] * (p + r);
                let dl1 = d[l + 1];
                let mut h = g - d[l];
                for di in d.iter_mut().skip(l + 2) {
                    *di -= h;
                }
                f += h;
                p = d[m];
                let mut c = 1.0;
                let mut c2 = c;
                let mut c3 = c;
                let el1 = e[l + 1];
                let mut s = 0.0;
                let mut s2 = 0.0;
                for i in (l..m).rev() {
                    c3 = c2;
                    c2 = c;
                    s2 = s;
                    g = c * e[i];
                    h = c * p;
                    r = hypot(p, e[i]);
                    e[i + 1] = s * r;
                    s = e[i] / r;
                    c = p / r;
                    p = c * d[i] - s * g;
                    d[i + 1] = h + s * (c * g + s * d[i]);
                    for row in v.iter_mut() {
                        h = row[i + 1];
                        row[i + 1] = s * row[i] + c * h;
                        row[i] = c * row[i] - s * h;
                    }
                }
                p = -s * s2 * c3 * el1 * e[l] / dl1;
                e[l] = s * p;
                d[l] = c * p;
                if e[l].abs() <= EPS * tst1 {
                    break;
                }
            }
        }
        d[l] += f;
        e[l] = 0.0;
    }
    for i in 0..n - 1 {
        let mut k = i;
        let mut p = d[i];
        for (j, dj) in d.iter().enumerate().skip(i + 1) {
            if *dj < p {
                k = j;
                p = *dj;
            }
        }
        if k != i {
            d[k] = d[i];
            d[i] = p;
            for row in v.iter_mut() {
                row.swap(i, k);
            }
        }
    }
}

/// The reduction of a matrix (in `h`) to upper Hessenberg form by orthogonal similarity
/// transformations (EISPACK orthes), with the transformation in `v`.
fn orthes(h: &mut [Vec<f64>], v: &mut [Vec<f64>]) {
    let n = h.len();
    if n == 0 {
        return;
    }
    let (low, high) = (0, n - 1);
    let mut ort = vec![0.0; n];
    for m in low + 1..high {
        let mut scale = 0.0;
        for row in h.iter().take(high + 1).skip(m) {
            scale += row[m - 1].abs();
        }
        if scale != 0.0 {
            let mut hh = 0.0;
            for i in (m..=high).rev() {
                ort[i] = h[i][m - 1] / scale;
                hh += ort[i] * ort[i];
            }
            let mut g = hh.sqrt();
            if ort[m] > 0.0 {
                g = -g;
            }
            hh -= ort[m] * g;
            ort[m] -= g;
            for j in m..n {
                let mut f = 0.0;
                for i in (m..=high).rev() {
                    f += ort[i] * h[i][j];
                }
                f /= hh;
                for i in m..=high {
                    h[i][j] -= f * ort[i];
                }
            }
            for row in h.iter_mut().take(high + 1) {
                let mut f = 0.0;
                for j in (m..=high).rev() {
                    f += ort[j] * row[j];
                }
                f /= hh;
                for j in m..=high {
                    row[j] -= f * ort[j];
                }
            }
            ort[m] *= scale;
            h[m][m - 1] = scale * g;
        }
    }
    for (i, row) in v.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = if i == j { 1.0 } else { 0.0 };
        }
    }
    for m in (low + 1..high).rev() {
        if h[m][m - 1] != 0.0 {
            for i in m + 1..=high {
                ort[i] = h[i][m - 1];
            }
            for j in m..=high {
                let mut g = 0.0;
                for i in m..=high {
                    g += ort[i] * v[i][j];
                }
                // Two divisions, against underflow.
                g = (g / ort[m]) / h[m][m - 1];
                for i in m..=high {
                    v[i][j] += g * ort[i];
                }
            }
        }
    }
}

/// Complex division: (xr + xi i) / (yr + yi i).
fn cdiv(xr: f64, xi: f64, yr: f64, yi: f64) -> (f64, f64) {
    if yr.abs() > yi.abs() {
        let r = yi / yr;
        let d = yr + r * yi;
        ((xr + r * xi) / d, (xi - r * xr) / d)
    } else {
        let r = yr / yi;
        let d = yi + r * yr;
        ((r * xr + xi) / d, (r * xi - xr) / d)
    }
}

/// The eigenvalues and eigenvectors of an upper Hessenberg matrix by the QR algorithm with
/// double shifts, then back-substitution (EISPACK hqr2). The variables carry from one phase to
/// the next as the published algorithm has them.
#[allow(clippy::many_single_char_names)]
fn hqr2(h: &mut [Vec<f64>], v: &mut [Vec<f64>], d: &mut [f64], e: &mut [f64]) {
    let nn = h.len();
    if nn == 0 {
        return;
    }
    let mut n = nn as isize - 1;
    let (low, high): (isize, isize) = (0, nn as isize - 1);
    let mut exshift = 0.0;
    let (mut p, mut q, mut r, mut s, mut z) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut t, mut w, mut x, mut y);
    let at = |i: isize| i as usize;

    let mut norm = 0.0;
    for i in 0..nn as isize {
        if i < low || i > high {
            d[at(i)] = h[at(i)][at(i)];
            e[at(i)] = 0.0;
        }
        for j in (i - 1).max(0)..nn as isize {
            norm += h[at(i)][at(j)].abs();
        }
    }

    let mut iter = 0;
    while n >= low {
        let mut l = n;
        while l > low {
            s = h[at(l - 1)][at(l - 1)].abs() + h[at(l)][at(l)].abs();
            if s == 0.0 {
                s = norm;
            }
            if h[at(l)][at(l - 1)].abs() < EPS * s {
                break;
            }
            l -= 1;
        }
        if l == n {
            h[at(n)][at(n)] += exshift;
            d[at(n)] = h[at(n)][at(n)];
            e[at(n)] = 0.0;
            n -= 1;
            iter = 0;
        } else if l == n - 1 {
            let (n1, n0) = (at(n), at(n - 1));
            w = h[n1][n0] * h[n0][n1];
            p = (h[n0][n0] - h[n1][n1]) / 2.0;
            q = p * p + w;
            z = q.abs().sqrt();
            h[n1][n1] += exshift;
            h[n0][n0] += exshift;
            x = h[n1][n1];
            if q >= 0.0 {
                z = if p >= 0.0 { p + z } else { p - z };
                d[n0] = x + z;
                d[n1] = d[n0];
                if z != 0.0 {
                    d[n1] = x - w / z;
                }
                e[n0] = 0.0;
                e[n1] = 0.0;
                x = h[n1][n0];
                s = x.abs() + z.abs();
                p = x / s;
                q = z / s;
                r = (p * p + q * q).sqrt();
                p /= r;
                q /= r;
                for j in n0..nn {
                    z = h[n0][j];
                    h[n0][j] = q * z + p * h[n1][j];
                    h[n1][j] = q * h[n1][j] - p * z;
                }
                for row in h.iter_mut().take(n1 + 1) {
                    z = row[n0];
                    row[n0] = q * z + p * row[n1];
                    row[n1] = q * row[n1] - p * z;
                }
                for row in v.iter_mut().take(at(high) + 1).skip(at(low)) {
                    z = row[n0];
                    row[n0] = q * z + p * row[n1];
                    row[n1] = q * row[n1] - p * z;
                }
            } else {
                d[n0] = x + p;
                d[n1] = x + p;
                e[n0] = z;
                e[n1] = -z;
            }
            n -= 2;
            iter = 0;
        } else {
            x = h[at(n)][at(n)];
            y = 0.0;
            w = 0.0;
            if l < n {
                y = h[at(n - 1)][at(n - 1)];
                w = h[at(n)][at(n - 1)] * h[at(n - 1)][at(n)];
            }
            // Wilkinson's ad hoc shift.
            if iter == 10 {
                exshift += x;
                for i in low..=n {
                    h[at(i)][at(i)] -= x;
                }
                s = h[at(n)][at(n - 1)].abs() + h[at(n - 1)][at(n - 2)].abs();
                x = 0.75 * s;
                y = x;
                w = -0.4375 * s * s;
            }
            // The newer ad hoc shift.
            if iter == 30 {
                s = (y - x) / 2.0;
                s = s * s + w;
                if s > 0.0 {
                    s = s.sqrt();
                    if y < x {
                        s = -s;
                    }
                    s = x - w / ((y - x) / 2.0 + s);
                    for i in low..=n {
                        h[at(i)][at(i)] -= s;
                    }
                    exshift += s;
                    x = 0.964;
                    y = x;
                    w = x;
                }
            }
            iter += 1;
            let mut m = n - 2;
            while m >= l {
                let mu = at(m);
                z = h[mu][mu];
                r = x - z;
                s = y - z;
                p = (r * s - w) / h[mu + 1][mu] + h[mu][mu + 1];
                q = h[mu + 1][mu + 1] - z - r - s;
                r = h[mu + 2][mu + 1];
                s = p.abs() + q.abs() + r.abs();
                p /= s;
                q /= s;
                r /= s;
                if m == l {
                    break;
                }
                if h[mu][mu - 1].abs() * (q.abs() + r.abs())
                    < EPS
                        * (p.abs() * (h[mu - 1][mu - 1].abs() + z.abs() + h[mu + 1][mu + 1].abs()))
                {
                    break;
                }
                m -= 1;
            }
            for i in m + 2..=n {
                h[at(i)][at(i - 2)] = 0.0;
                if i > m + 2 {
                    h[at(i)][at(i - 3)] = 0.0;
                }
            }
            let mut k = m;
            while k < n {
                let notlast = k != n - 1;
                let ku = at(k);
                if k != m {
                    p = h[ku][ku - 1];
                    q = h[ku + 1][ku - 1];
                    r = if notlast { h[ku + 2][ku - 1] } else { 0.0 };
                    x = p.abs() + q.abs() + r.abs();
                    if x == 0.0 {
                        k += 1;
                        continue;
                    }
                    p /= x;
                    q /= x;
                    r /= x;
                }
                s = (p * p + q * q + r * r).sqrt();
                if p < 0.0 {
                    s = -s;
                }
                if s != 0.0 {
                    if k != m {
                        h[ku][ku - 1] = -s * x;
                    } else if l != m {
                        h[ku][ku - 1] = -h[ku][ku - 1];
                    }
                    p += s;
                    x = p / s;
                    y = q / s;
                    z = r / s;
                    q /= p;
                    r /= p;
                    for j in ku..nn {
                        p = h[ku][j] + q * h[ku + 1][j];
                        if notlast {
                            p += r * h[ku + 2][j];
                            h[ku + 2][j] -= p * z;
                        }
                        h[ku][j] -= p * x;
                        h[ku + 1][j] -= p * y;
                    }
                    for row in h.iter_mut().take(at(n.min(k + 3)) + 1) {
                        p = x * row[ku] + y * row[ku + 1];
                        if notlast {
                            p += z * row[ku + 2];
                            row[ku + 2] -= p * r;
                        }
                        row[ku] -= p;
                        row[ku + 1] -= p * q;
                    }
                    for row in v.iter_mut().take(at(high) + 1).skip(at(low)) {
                        p = x * row[ku] + y * row[ku + 1];
                        if notlast {
                            p += z * row[ku + 2];
                            row[ku + 2] -= p * r;
                        }
                        row[ku] -= p;
                        row[ku + 1] -= p * q;
                    }
                }
                k += 1;
            }
        }
    }

    // Back-substitution: the vectors of the upper triangular form.
    if norm == 0.0 {
        return;
    }
    for n in (0..nn as isize).rev() {
        let nu = at(n);
        p = d[nu];
        q = e[nu];
        if q == 0.0 {
            let mut l = n;
            h[nu][nu] = 1.0;
            for i in (0..n).rev() {
                let iu = at(i);
                w = h[iu][iu] - p;
                r = 0.0;
                for j in l..=n {
                    r += h[iu][at(j)] * h[at(j)][nu];
                }
                if e[iu] < 0.0 {
                    z = w;
                    s = r;
                } else {
                    l = i;
                    if e[iu] == 0.0 {
                        h[iu][nu] = if w != 0.0 { -r / w } else { -r / (EPS * norm) };
                    } else {
                        x = h[iu][iu + 1];
                        y = h[iu + 1][iu];
                        q = (d[iu] - p) * (d[iu] - p) + e[iu] * e[iu];
                        t = (x * s - z * r) / q;
                        h[iu][nu] = t;
                        h[iu + 1][nu] = if x.abs() > z.abs() {
                            (-r - w * t) / x
                        } else {
                            (-s - y * t) / z
                        };
                    }
                    // Against overflow.
                    t = h[iu][nu].abs();
                    if (EPS * t) * t > 1.0 {
                        for row in h.iter_mut().take(nu + 1).skip(iu) {
                            row[nu] /= t;
                        }
                    }
                }
            }
        } else if q < 0.0 {
            let mut l = n - 1;
            let n0 = nu - 1;
            if h[nu][n0].abs() > h[n0][nu].abs() {
                h[n0][n0] = q / h[nu][n0];
                h[n0][nu] = -(h[nu][nu] - p) / h[nu][n0];
            } else {
                let (cr, ci) = cdiv(0.0, -h[n0][nu], h[n0][n0] - p, q);
                h[n0][n0] = cr;
                h[n0][nu] = ci;
            }
            h[nu][n0] = 0.0;
            h[nu][nu] = 1.0;
            for i in (0..n - 1).rev() {
                let iu = at(i);
                let (mut ra, mut sa) = (0.0, 0.0);
                for j in l..=n {
                    ra += h[iu][at(j)] * h[at(j)][n0];
                    sa += h[iu][at(j)] * h[at(j)][nu];
                }
                w = h[iu][iu] - p;
                if e[iu] < 0.0 {
                    z = w;
                    r = ra;
                    s = sa;
                } else {
                    l = i;
                    if e[iu] == 0.0 {
                        let (cr, ci) = cdiv(-ra, -sa, w, q);
                        h[iu][n0] = cr;
                        h[iu][nu] = ci;
                    } else {
                        x = h[iu][iu + 1];
                        y = h[iu + 1][iu];
                        let mut vr = (d[iu] - p) * (d[iu] - p) + e[iu] * e[iu] - q * q;
                        let vi = (d[iu] - p) * 2.0 * q;
                        if vr == 0.0 && vi == 0.0 {
                            vr = EPS * norm * (w.abs() + q.abs() + x.abs() + y.abs() + z.abs());
                        }
                        let (cr, ci) =
                            cdiv(x * r - z * ra + q * sa, x * s - z * sa - q * ra, vr, vi);
                        h[iu][n0] = cr;
                        h[iu][nu] = ci;
                        if x.abs() > z.abs() + q.abs() {
                            h[iu + 1][n0] = (-ra - w * h[iu][n0] + q * h[iu][nu]) / x;
                            h[iu + 1][nu] = (-sa - w * h[iu][nu] - q * h[iu][n0]) / x;
                        } else {
                            let (cr, ci) = cdiv(-r - y * h[iu][n0], -s - y * h[iu][nu], z, q);
                            h[iu + 1][n0] = cr;
                            h[iu + 1][nu] = ci;
                        }
                    }
                    // Against overflow.
                    t = h[iu][n0].abs().max(h[iu][nu].abs());
                    if (EPS * t) * t > 1.0 {
                        for row in h.iter_mut().take(nu + 1).skip(iu) {
                            row[n0] /= t;
                            row[nu] /= t;
                        }
                    }
                }
            }
        }
    }

    // The isolated roots' vectors (none here: the whole matrix is one block), then back to
    // the original matrix's vectors.
    for j in (low..nn as isize).rev() {
        let ju = at(j);
        for i in low..=high {
            let iu = at(i);
            z = 0.0;
            for k in low..=j.min(high) {
                z += v[iu][at(k)] * h[at(k)][ju];
            }
            v[iu][ju] = z;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symmetric_matrix_has_its_eigenvalues_in_order() {
        let a = vec![
            vec![2.0, -1.0, 0.0],
            vec![-1.0, 2.0, -1.0],
            vec![0.0, -1.0, 2.0],
        ];
        let e = eigen(&a);
        let want = [2.0 - 2f64.sqrt(), 2.0, 2.0 + 2f64.sqrt()];
        for (got, want) in e.real.iter().zip(want) {
            assert!((got - want).abs() < 1e-12, "{got} {want}");
        }
    }

    #[test]
    fn a_rotation_has_a_complex_pair() {
        let e = eigen(&[vec![0.0, -1.0], vec![1.0, 0.0]]);
        assert_eq!(e.real, [0.0, 0.0]);
        assert_eq!(e.imaginary, [1.0, -1.0]);
    }

    #[test]
    fn solving_by_lu_and_by_least_squares() {
        let x = solve(
            &[vec![1.0, 3.0], vec![7.0, -4.0]],
            &[vec![10.0], vec![20.0]],
        )
        .unwrap();
        assert!((x[0][0] - 4.0).abs() < 1e-12 && (x[1][0] - 2.0).abs() < 1e-12);
        let x = solve(
            &[vec![1.0, 1.0], vec![1.0, 2.0], vec![1.0, 3.0]],
            &[vec![1.0], vec![2.0], vec![2.0]],
        )
        .unwrap();
        assert!((x[0][0] - 2.0 / 3.0).abs() < 1e-12 && (x[1][0] - 0.5).abs() < 1e-12);
        assert_eq!(rank(&[vec![1.0, 2.0], vec![2.0, 4.0]]), 1);
    }
}
