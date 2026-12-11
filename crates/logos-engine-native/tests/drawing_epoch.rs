//! `World::drawing_epoch`: what a host that reads the kept drawing without taking it relies on
//! to know that what it drew of it is still the start of it.

mod common;

use common::blank;

const CODE: &str = "to draw crt 1 [ pd fd 3 ] end to wipe clear-drawing end";

#[test]
fn the_epoch_changes_when_the_drawing_is_taken_and_not_when_it_grows() {
    let mut m = blank(CODE);
    m.world_mut().record_drawing(true);
    let first = m.world().drawing_epoch();
    m.run("draw").unwrap();
    m.run("wipe").unwrap();
    assert_eq!(m.world().drawing_epoch(), first);
    assert!(
        m.world().pending_drawing().len() >= 2,
        "a line and the clear are events"
    );
    let taken = m.world_mut().take_drawing();
    assert!(!taken.is_empty());
    assert_ne!(m.world().drawing_epoch(), first);
    let second = m.world().drawing_epoch();
    m.world_mut().record_drawing(true);
    assert_ne!(m.world().drawing_epoch(), second);
}

#[test]
fn a_copy_of_a_world_has_an_epoch_of_its_own() {
    let mut m = blank(CODE);
    m.world_mut().record_drawing(true);
    m.run("draw").unwrap();
    let copy = m.world().clone();
    assert_ne!(copy.drawing_epoch(), m.world().drawing_epoch());
    assert_eq!(
        copy.pending_drawing().len(),
        m.world().pending_drawing().len()
    );
}
