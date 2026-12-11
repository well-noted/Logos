//! Extended edge lists and layer keys: reading, writing and making a multiplex of them.

mod common;

use common::households;
use multiplex::edgelist::{EdgeList, KeyLayer, LayerKey, Row};
use multiplex::{Direction, Error};

fn row(from: i64, layer_from: i64, to: i64, layer_to: i64, weight: f64) -> Row {
    Row {
        from,
        layer_from,
        to,
        layer_to,
        weight,
    }
}

#[test]
fn rows_are_read_whatever_separates_them() {
    let text = "nodeFrom layerFrom nodeTo layerTo weight\n\
                1 1 2 1 5\n\
                \n\
                # a note\n\
                2\t1\t3\t1\t2.5\n\
                3,2,1,2,1e2\n  \
                4 2 4 2 0.125  \r\n\
                1 1 1 2 1\n\
                7 3 8 3\n";
    let list = EdgeList::parse(text).unwrap();
    assert_eq!(
        list.rows,
        [
            row(1, 1, 2, 1, 5.0),
            row(2, 1, 3, 1, 2.5),
            row(3, 2, 1, 2, 100.0),
            row(4, 2, 4, 2, 0.125),
            row(1, 1, 1, 2, 1.0),
            row(7, 3, 8, 3, 1.0),
        ]
    );
    assert_eq!(list.nodes(), [1, 2, 3, 4, 7, 8]);
    assert_eq!(list.layers(), [1, 2, 3]);
    // The row from node 1 in layer 1 to itself in layer 2 joins two layers.
    assert_eq!(list.interlayer(), [row(1, 1, 1, 2, 1.0)]);
    // Without column names the first line is a row; a byte-order mark is not part of it, and
    // a line of separators is an empty line.
    assert_eq!(EdgeList::parse("1 1 2 1 5\n").unwrap().rows.len(), 1);
    let marked = EdgeList::parse("\u{feff}1 1 2 1 5\n2 1 3 1 5\n").unwrap();
    assert_eq!(marked.rows.len(), 2);
    assert_eq!(
        EdgeList::parse(",\n, ,\n1 1 2 1 5\n").unwrap().rows.len(),
        1
    );
    assert!(EdgeList::parse("").unwrap().rows.is_empty());
}

#[test]
fn rows_that_cant_be_read_say_where() {
    for (text, line) in [
        ("1 1 2 1 5\n1 1 2\n", "line 2"),
        ("1 1 2 1 5 6\n", "line 1"),
        ("1 1 2 1 5\nfrom 1 2 1 5\n", "line 2"),
        ("1.5 1 2 1 5\n", "line 1"),
        ("1 1 2 1 heavy\n", "line 1"),
        ("1 1 2 1 inf\n", "line 1"),
        ("a b c d e\n1 x 2 1 5\n", "line 2"),
        // A first row with a bad field is not taken for column names.
        ("a 1 b 1 2\n1 1 2 1 5\n", "line 1"),
    ] {
        match EdgeList::parse(text) {
            Err(Error::Argument(message)) => assert!(message.contains(line), "{message}"),
            other => panic!("{text:?} gave {other:?}"),
        }
    }
}

#[test]
fn a_multiplex_of_a_list_and_a_key() {
    let list = EdgeList::parse(
        "10 1 20 1 5\n10 1 30 1 3\n20 1 30 1 2\n\
         10 2 20 2 4\n30 2 10 2 1\n\
         20 3 40 3 1\n\
         10 1 10 2 1\n10 2 10 1 1\n",
    )
    .unwrap();
    let key = LayerKey::parse(
        "# number name direction attributes\n\
         1 caribou-sharing directed resource=caribou relation=sharing\n\
         2 moose-sharing directed resource=moose relation=sharing\n\
         \n\
         3 kin undirected relation=kin\n",
    )
    .unwrap();
    // The rows between layers are left out; the rest is the households network.
    assert_eq!(list.multiplex(&key).unwrap(), households());

    // The key's order is the layers' order, whatever their numbers.
    let turned = LayerKey::parse("3 kin undirected\n1 a directed\n2 b directed\n").unwrap();
    let net = list.multiplex(&turned).unwrap();
    assert_eq!(net.layer_names(), ["kin", "a", "b"]);
    assert_eq!(net.degrees(0, Direction::Any), [0, 1, 0, 1]);

    // A plain key names the layers by their numbers.
    let plain = LayerKey::plain(&list.layers(), true);
    let net = list.multiplex(&plain).unwrap();
    assert_eq!(net.layer_names(), ["layer-1", "layer-2", "layer-3"]);
    assert!(net.layers().iter().all(|l| l.directed));

    // A layer the key lacks, and nodes the caller's list lacks, are errors; more nodes than
    // the rows have are nodes without links.
    let short = LayerKey::plain(&[1, 2], true);
    assert!(matches!(list.multiplex(&short), Err(Error::Argument(_))));
    assert_eq!(
        list.multiplex_over(vec![10, 20, 30], &key),
        Err(Error::UnknownNode(40))
    );
    let wider = list
        .multiplex_over(vec![5, 10, 20, 30, 40, 50], &key)
        .unwrap();
    assert_eq!(wider.nodes(), 6);
    assert_eq!(wider.layer_count(0, Direction::Any), 0);
    assert_eq!(wider.layer_count(1, Direction::Any), 2);
}

#[test]
fn a_multiplex_writes_back_as_it_was_read() {
    let net = households();
    let list = EdgeList::of(&net);
    assert_eq!(
        list.write(),
        "10 1 20 1 5\n10 1 30 1 3\n20 1 30 1 2\n10 2 20 2 4\n30 2 10 2 1\n20 3 40 3 1\n"
    );
    let key = LayerKey::of(&net);
    assert_eq!(
        key.write().unwrap(),
        "1 caribou-sharing directed resource=caribou relation=sharing\n\
         2 moose-sharing directed resource=moose relation=sharing\n\
         3 kin undirected relation=kin\n"
    );
    let again = EdgeList::parse(&list.write())
        .unwrap()
        .multiplex(&LayerKey::parse(&key.write().unwrap()).unwrap())
        .unwrap();
    assert_eq!(again, net);
    // Weights keep every digit.
    let odd = EdgeList {
        rows: vec![row(1, 1, 2, 1, 0.1 + 0.2), row(2, 1, 1, 1, 1.0e-7)],
    };
    assert_eq!(EdgeList::parse(&odd.write()).unwrap(), odd);
}

#[test]
fn keys_that_cant_be_read_say_where() {
    for (text, line) in [
        ("1 a directed\nb directed\n", "line 2"),
        ("1\n", "line 1"),
        ("1 a\n", "line 1"),
        ("1 a sideways\n", "line 1"),
        ("1 a directed resource\n", "line 1"),
        ("1 a directed\n1 b directed\n", "line 2"),
        ("1 a directed\n2 a directed\n", "line 2"),
    ] {
        match LayerKey::parse(text) {
            Err(Error::Argument(message)) => assert!(message.contains(line), "{message}"),
            other => panic!("{text:?} gave {other:?}"),
        }
    }
    // What would not read back is not written.
    let mut key = LayerKey::plain(&[1], true);
    key.layers[0].name = "caribou sharing".to_string();
    assert!(matches!(key.write(), Err(Error::Argument(_))));
    key.layers[0].name = "caribou-sharing".to_string();
    key.layers[0].attributes = vec![("a=b".to_string(), "c".to_string())];
    assert!(matches!(key.write(), Err(Error::Argument(_))));
    key.layers[0].attributes = vec![("a".to_string(), String::new())];
    assert!(matches!(key.write(), Err(Error::Argument(_))));
    // An attribute given twice keeps its last value.
    let twice = LayerKey::parse("1 a directed r=x r=y\n").unwrap();
    assert_eq!(
        twice.layers[0].attributes,
        [("r".to_string(), "y".to_string())]
    );
    assert_eq!(
        LayerKey::parse("7 x undirected a=b c=d=e\n")
            .unwrap()
            .layers,
        [KeyLayer {
            number: 7,
            name: "x".to_string(),
            directed: false,
            attributes: vec![
                ("a".to_string(), "b".to_string()),
                ("c".to_string(), "d=e".to_string())
            ],
        }]
    );
}
