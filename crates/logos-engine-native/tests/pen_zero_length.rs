//! A pen-down turtle moved to where it already is draws nothing (`World::pen_line`), as in
//! NetLogo 7.0.4: Pendulum sets its bob back to its place at step 1 and Pursuit sets followers
//! to the corners they stand on, with a pen size of 2, and NetLogo's drawing stays empty in
//! both, and no dot of the pen's width is drawn.

mod common;

use common::{blank, with_big_stack};

#[test]
fn moving_nowhere_draws_nothing() {
    with_big_stack(|| {
        let mut m = blank("");
        m.world_mut().record_drawing(true);
        m.run("clear-all crt 1 [ setxy 3 4 set pen-size 2 pen-down ]")
            .unwrap();
        m.world_mut().take_drawing();
        m.run("ask turtle 0 [ setxy 3 4 fd 0 move-to patch 3 4 ]")
            .unwrap();
        assert!(m.world().pending_drawing().is_empty());
        m.run("ask turtle 0 [ setxy 5 4 ]").unwrap();
        assert_eq!(m.world().pending_drawing().len(), 1);
    });
}
