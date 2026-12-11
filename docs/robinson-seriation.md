# Robinson seriation

`multiplex` can turn percentage profiles into a Brainerd-Robinson similarity
matrix and find an ordering in which the similarities decrease away from the
diagonal.

```rust
use multiplex::{brainerd_robinson_matrix, is_robinson, robinson_order};

fn main() -> Result<(), String> {
    let matrix = brainerd_robinson_matrix(&[
        vec![80.0, 20.0],
        vec![60.0, 40.0],
        vec![20.0, 80.0],
    ])?;
    assert_eq!(
        matrix,
        vec![
            vec![200.0, 160.0, 80.0],
            vec![160.0, 200.0, 120.0],
            vec![80.0, 120.0, 200.0],
        ]
    );
    assert!(is_robinson(&matrix));
    assert_eq!(robinson_order(&matrix), Some(vec![0, 1, 2]));
    Ok(())
}
```

The coefficient is `200 - Σ |xᵢ - yᵢ|`, from Brainerd (1951) and Robinson (1951), *American
Antiquity* 16(4). It is meant for percentages, each profile summing to 100; that is not
checked, since rounded percentages rarely sum to exactly 100, but profiles must have the same
length and be finite and non-negative.
A Robinson matrix is symmetric, finite, and satisfies
`a[i][k] <= a[i][j]` and `a[i][k] <= a[j][k]` for every `i < j < k`.

`robinson_order` is an exact backtracking search: it places rows one at a time and abandons a
placement as soon as it breaks the condition for the rows already placed. Its worst case is
factorial. Pruning is weak when many entries are equal, so a matrix with many ties that fails
the condition late can take very long; use it for the modest numbers of assemblages that seriation
usually involves (a dozen or so). A polynomial algorithm (Préa and Fortin 2014) would remove the
limit.
