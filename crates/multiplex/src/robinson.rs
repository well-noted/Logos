//! Brainerd-Robinson similarity matrices and Robinsonian seriation.
//!
//! The Brainerd-Robinson coefficient for two percentage profiles is
//! `200 - Σ |xᵢ - yᵢ|`. A similarity matrix is Robinsonian when entries do not
//! increase as either side of the diagonal gets farther away.

/// Builds the Brainerd-Robinson similarity matrix for percentage profiles.
///
/// The profiles must all have the same number of categories, with finite, non-negative values.
/// The coefficient is the original Brainerd-Robinson measure (Brainerd 1951; Robinson 1951,
/// *American Antiquity* 16(4)), `200 - Σ |xᵢ - yᵢ|`; it is meant for percentages, each profile
/// summing to 100, which is not checked (percentages rounded to whole numbers rarely sum to
/// exactly 100), and counts give coefficients with no meaning.
pub fn brainerd_robinson_matrix(profiles: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
    let categories = profiles.first().map_or(0, Vec::len);
    if profiles.iter().any(|profile| profile.len() != categories) {
        return Err("profiles must have the same number of categories".into());
    }
    if profiles
        .iter()
        .flatten()
        .any(|value| !value.is_finite() || *value < 0.0)
    {
        return Err("profiles must be finite and non-negative".into());
    }
    Ok(profiles
        .iter()
        .map(|left| {
            profiles
                .iter()
                .map(|right| {
                    200.0
                        - left
                            .iter()
                            .zip(right)
                            .map(|(a, b)| (a - b).abs())
                            .sum::<f64>()
                })
                .collect()
        })
        .collect())
}

/// Returns whether `matrix` is a finite, symmetric Robinson similarity matrix.
///
/// For every `i < j < k`, a Robinson matrix has
/// `matrix[i][k] <= matrix[i][j]` and `matrix[i][k] <= matrix[j][k]`.
pub fn is_robinson(matrix: &[Vec<f64>]) -> bool {
    if !valid_matrix(matrix) {
        return false;
    }
    let size = matrix.len();
    for i in 0..size {
        for j in i + 1..size {
            for k in j + 1..size {
                if matrix[i][k] > matrix[i][j] || matrix[i][k] > matrix[j][k] {
                    return false;
                }
            }
        }
    }
    true
}

/// Finds an ordering that makes `matrix` Robinsonian.
///
/// The search places rows one at a time and abandons a placement as soon as it breaks the
/// Robinson condition for the rows already placed. It is exact but exponential in the worst
/// case: pruning is weak when many entries are equal, and a matrix with many ties that is not
/// Robinsonian late in the search can take factorial time. Polynomial algorithms exist (Préa
/// and Fortin 2014, in `O(n²)`); this routine is for the modest sizes of archaeological
/// assemblage sets.
///
/// Returns `None` for a non-square, non-finite, or non-Robinsonian matrix. The
/// returned values are the original row/column indexes. Reversal of an order
/// is equivalent, so the first valid orientation is returned.
pub fn robinson_order(matrix: &[Vec<f64>]) -> Option<Vec<usize>> {
    let size = matrix.len();
    if !valid_matrix(matrix) {
        return None;
    }
    let mut order = Vec::with_capacity(size);
    let mut used = vec![false; size];
    find_order(matrix, &mut order, &mut used)
}

fn valid_matrix(matrix: &[Vec<f64>]) -> bool {
    let size = matrix.len();
    matrix
        .iter()
        .all(|row| row.len() == size && row.iter().all(|value| value.is_finite()))
        && matrix.iter().enumerate().all(|(i, row)| {
            row.iter()
                .enumerate()
                .skip(i + 1)
                .all(|(j, &value)| value == matrix[j][i])
        })
}

fn find_order(
    matrix: &[Vec<f64>],
    order: &mut Vec<usize>,
    used: &mut [bool],
) -> Option<Vec<usize>> {
    if order.len() == matrix.len() {
        return is_robinson_order(matrix, order).then(|| order.clone());
    }
    for candidate in 0..matrix.len() {
        if used[candidate] {
            continue;
        }
        if !can_append(matrix, order, candidate) {
            continue;
        }
        used[candidate] = true;
        order.push(candidate);
        if let Some(found) = find_order(matrix, order, used) {
            return Some(found);
        }
        order.pop();
        used[candidate] = false;
    }
    None
}

fn can_append(matrix: &[Vec<f64>], order: &[usize], candidate: usize) -> bool {
    for i in 0..order.len() {
        for j in i + 1..order.len() {
            let (left, middle) = (order[i], order[j]);
            if matrix[left][candidate] > matrix[left][middle]
                || matrix[left][candidate] > matrix[middle][candidate]
            {
                return false;
            }
        }
    }
    true
}

fn is_robinson_order(matrix: &[Vec<f64>], order: &[usize]) -> bool {
    for i in 0..order.len() {
        for j in i + 1..order.len() {
            for k in j + 1..order.len() {
                let (a, b, c) = (order[i], order[j], order[k]);
                if matrix[a][c] > matrix[a][b] || matrix[a][c] > matrix[b][c] {
                    return false;
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{brainerd_robinson_matrix, is_robinson, robinson_order};

    fn perfect() -> Vec<Vec<f64>> {
        // Hand-constructed: similarities fall away from the diagonal. All four triples hold:
        // (0,1,2): 7 <= 9 and 7 <= 8; (0,1,3): 4 <= 9 and 4 <= 5; (0,2,3): 4 <= 7 and 4 <= 9;
        // (1,2,3): 5 <= 8 and 5 <= 9.
        vec![
            vec![10.0, 9.0, 7.0, 4.0],
            vec![9.0, 10.0, 8.0, 5.0],
            vec![7.0, 8.0, 10.0, 9.0],
            vec![4.0, 5.0, 9.0, 10.0],
        ]
    }

    #[test]
    fn brainerd_robinson_is_hand_computed() {
        // Brainerd and Robinson (1951): 200 minus the sum of absolute
        // percentage differences, here 200 - (10 + 10 + 0) = 180.
        let matrix =
            brainerd_robinson_matrix(&[vec![50.0, 30.0, 20.0], vec![40.0, 40.0, 20.0]]).unwrap();
        assert_eq!(matrix, vec![vec![200.0, 180.0], vec![180.0, 200.0]]);
    }

    #[test]
    fn brainerd_robinson_of_three_profiles_is_symmetric_with_a_full_diagonal() {
        // (80,20), (60,40), (20,80): 200 - 40 = 160, 200 - 120 = 80, 200 - 80 = 120.
        let matrix =
            brainerd_robinson_matrix(&[vec![80.0, 20.0], vec![60.0, 40.0], vec![20.0, 80.0]])
                .unwrap();
        assert_eq!(
            matrix,
            vec![
                vec![200.0, 160.0, 80.0],
                vec![160.0, 200.0, 120.0],
                vec![80.0, 120.0, 200.0]
            ]
        );
        assert!(is_robinson(&matrix));
        assert_eq!(robinson_order(&matrix), Some(vec![0, 1, 2]));
    }

    #[test]
    fn bad_profiles_are_errors() {
        assert!(brainerd_robinson_matrix(&[vec![50.0, 50.0], vec![100.0]]).is_err());
        assert!(brainerd_robinson_matrix(&[vec![f64::NAN, 50.0]]).is_err());
        assert!(brainerd_robinson_matrix(&[vec![-10.0, 110.0]]).is_err());
        assert_eq!(brainerd_robinson_matrix(&[]), Ok(vec![]));
    }

    #[test]
    fn perfect_robinson_matrix_is_checked_and_ordered() {
        let matrix = perfect();
        assert!(is_robinson(&matrix));
        assert_eq!(robinson_order(&matrix), Some(vec![0, 1, 2, 3]));
    }

    #[test]
    fn a_permuted_matrix_is_put_back_in_order() {
        // Row and column i of the permuted matrix are row and column p[i] of the perfect one.
        let perfect = perfect();
        let p = [2usize, 0, 3, 1];
        let permuted: Vec<Vec<f64>> = p
            .iter()
            .map(|&a| p.iter().map(|&b| perfect[a][b]).collect())
            .collect();
        assert!(!is_robinson(&permuted));
        let order = robinson_order(&permuted).unwrap();
        // The order is a valid seriation, and since the similarities are all different it is
        // the original order or its reversal.
        let back: Vec<usize> = order.iter().map(|&i| p[i]).collect();
        assert!(back == [0, 1, 2, 3] || back == [3, 2, 1, 0], "{back:?}");
        let reordered: Vec<Vec<f64>> = order
            .iter()
            .map(|&a| order.iter().map(|&b| permuted[a][b]).collect())
            .collect();
        assert!(is_robinson(&reordered));
    }

    #[test]
    fn ties_give_a_valid_order_and_degenerate_sizes_are_accepted() {
        // Equal off-diagonal similarities: many orders are valid; any one that is Robinsonian
        // will do.
        let tied: Vec<Vec<f64>> = (0..6)
            .map(|i| (0..6).map(|j| if i == j { 10.0 } else { 5.0 }).collect())
            .collect();
        let order = robinson_order(&tied).unwrap();
        let reordered: Vec<Vec<f64>> = order
            .iter()
            .map(|&a| order.iter().map(|&b| tied[a][b]).collect())
            .collect();
        assert!(is_robinson(&reordered));
        assert_eq!(robinson_order(&[]), Some(vec![]));
        assert!(is_robinson(&[]));
        assert_eq!(robinson_order(&[vec![1.0]]), Some(vec![0]));
    }

    #[test]
    fn asymmetric_non_square_and_non_finite_matrices_are_refused() {
        let mut asymmetric = perfect();
        asymmetric[0][1] = 8.5;
        assert!(!is_robinson(&asymmetric));
        assert_eq!(robinson_order(&asymmetric), None);
        let mut nan = perfect();
        nan[1][2] = f64::NAN;
        nan[2][1] = f64::NAN;
        assert!(!is_robinson(&nan));
        assert_eq!(robinson_order(&nan), None);
        assert_eq!(robinson_order(&[vec![1.0, 2.0]]), None);
    }

    #[test]
    fn a_tied_non_robinson_matrix_is_refused_in_bounded_time() {
        // The circular four-row matrix (no order is Robinsonian: the two rows opposite each
        // other are 1, their neighbors 9) with five rows tied at 5 to everything. The tied rows
        // cannot sit between similar rows, and the search gives up after about 21 000
        // placements (counted by an independent model of the search); with the tied rows left
        // unconstrained a factorial number of orders would otherwise be tried.
        let mut matrix: Vec<Vec<f64>> = (0..9)
            .map(|i| (0..9).map(|j| if i == j { 10.0 } else { 5.0 }).collect())
            .collect();
        let circular = [
            [10.0, 9.0, 1.0, 9.0],
            [9.0, 10.0, 9.0, 1.0],
            [1.0, 9.0, 10.0, 9.0],
            [9.0, 1.0, 9.0, 10.0],
        ];
        for (i, row) in circular.iter().enumerate() {
            for (j, &value) in row.iter().enumerate() {
                matrix[i][j] = value;
            }
        }
        assert!(!is_robinson(&matrix));
        assert_eq!(robinson_order(&matrix), None);
    }

    #[test]
    fn non_robinson_matrix_has_no_order() {
        let matrix = vec![
            vec![10.0, 9.0, 1.0, 9.0],
            vec![9.0, 10.0, 9.0, 1.0],
            vec![1.0, 9.0, 10.0, 9.0],
            vec![9.0, 1.0, 9.0, 10.0],
        ];
        assert!(!is_robinson(&matrix));
        assert_eq!(robinson_order(&matrix), None);
    }
}
