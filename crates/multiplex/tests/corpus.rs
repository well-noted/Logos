//! `corpus/multiplex/`: the seeded network's files and the curves recorded on it are what the
//! crate makes now, and the edge list and layer key read back as the network they were
//! written from.

use std::path::PathBuf;

use multiplex::corpus;
use multiplex::edgelist::{EdgeList, LayerKey};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/multiplex")
}

#[test]
fn the_files_are_what_the_crate_writes() {
    for (name, text) in corpus::files() {
        let path = folder().join(name);
        let found = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "{}: {e}. Write the files with: cargo run -p multiplex --example \
                 make_cases -- corpus/multiplex",
                path.display()
            )
        });
        if found != text {
            let line = found
                .lines()
                .zip(text.lines())
                .position(|(a, b)| a != b)
                .map_or_else(
                    || "at the end".to_string(),
                    |l| format!("at line {}", l + 1),
                );
            panic!(
                "{name} is not what the crate writes now (first difference {line}). If the \
                 change is meant, write the files again and say why in the commit."
            );
        }
    }
}

#[test]
fn the_recorded_network_reads_back() {
    let edges = std::fs::read_to_string(folder().join("seeded.edges")).unwrap();
    let key = std::fs::read_to_string(folder().join("seeded.layers")).unwrap();
    let list = EdgeList::parse(&edges).unwrap();
    assert_eq!(list.rows.len(), 12 * 40);
    assert_eq!(list.layers(), (1..=12).collect::<Vec<i64>>());
    assert!(list.interlayer().is_empty());
    let key = LayerKey::parse(&key).unwrap();
    // Every node of the seeded network has a link, so the list's nodes are all of them.
    let net = list.multiplex(&key).unwrap();
    assert_eq!(net, corpus::network());
}

#[test]
fn the_recorded_curves_start_at_one_and_end_at_nothing() {
    let text = std::fs::read_to_string(folder().join("recorded.txt")).unwrap();
    let mut cases = 0;
    let mut lines = text.lines().filter(|l| !l.starts_with('#')).peekable();
    while let Some(line) = lines.next() {
        assert!(line.starts_with("case "), "{line}");
        cases += 1;
        let mut points: Vec<[f64; 3]> = Vec::new();
        while let Some(next) = lines.peek() {
            if next.starts_with("case ") {
                break;
            }
            let bits: Vec<f64> = next
                .split_whitespace()
                .take(3)
                .map(|hex| f64::from_bits(u64::from_str_radix(hex, 16).unwrap()))
                .collect();
            points.push([bits[0], bits[1], bits[2]]);
            lines.next();
        }
        let (first, last) = (points[0], points[points.len() - 1]);
        assert_eq!(first, [0.0, 1.0, 0.0], "{line}");
        assert_eq!(last[0], 1.0, "{line}");
        // With every unit gone nothing is left, except where only some nodes are removed.
        if !line.contains(" among:") {
            assert_eq!(last[1], 0.0, "{line}");
        }
        for pair in points.windows(2) {
            assert!(pair[0][0] < pair[1][0], "{line}: fractions rise");
            assert!(pair[0][1] >= pair[1][1], "{line}: the curve never rises");
        }
    }
    assert_eq!(cases, corpus::cases().len());
}
