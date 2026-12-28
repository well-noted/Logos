//! What a pen draws when a command takes its turtle across a wrapping edge (`World::pen_line`,
//! `World::put_turtle`), as in NetLogo 7.0.4. The rules were measured from the pictures and
//! coordinates NetLogo exports, for random moves in a world 21 patches across:
//!
//! - with the pen down, `setxy`, `move-to`, `set xcor` and `set ycor` draw the shorter way
//!   around, and the first two leave the turtle where that way ends, which can differ from the
//!   point asked for in the last digit;
//! - with the pen erasing (or `home`, or a tied turtle taken along), a move to a point inside
//!   the world draws straight to it, and one to a point outside draws a line as long as the way
//!   there, toward where the turtle lands by the shorter way around;
//! - a move of whole worlds, which ends where it began, draws toward 270.

mod common;

use common::{language, with_big_stack};
use logos_engine_native::model::{Interface, Model};
use logos_engine_native::topology::Topology;
use logos_engine_native::world::DrawEvent;

/// The ends of the lines drawn as turtle 0, at (6.3, 6.1), runs the commands in a wrapping
/// world of 7 by 7 patches.
fn lines(commands: &str) -> Vec<((f64, f64), (f64, f64))> {
    let commands = commands.to_owned();
    with_big_stack(move || {
        let topology = Topology::new((0, 6), (0, 6), true, true).unwrap();
        let interface = Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let mut m = Model::new(language(), &[""], &interface, topology, 0).unwrap();
        m.world_mut().record_drawing(true);
        m.run("clear-all crt 2 ask turtle 0 [ setxy 6.3 6.1 ] ask turtle 1 [ setxy 4.8 0.2 ]")
            .unwrap();
        m.run(&format!("ask turtle 0 [ {commands} ]")).unwrap();
        m.world_mut()
            .take_drawing()
            .into_iter()
            .filter_map(|event| match event {
                DrawEvent::Line { from, to, .. } => Some((from, to)),
                _ => None,
            })
            .collect()
    })
}

fn assert_line(commands: &str, from: (f64, f64), to: (f64, f64)) {
    let drawn = lines(commands);
    assert_eq!(drawn.len(), 1, "{commands}: {drawn:?}");
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-9;
    assert!(
        near(drawn[0].0, from) && near(drawn[0].1, to),
        "{commands}: {drawn:?}, not {from:?} to {to:?}"
    );
}

#[test]
fn a_pen_down_draws_the_shorter_way_around() {
    let at = (6.3, 6.1);
    assert_line("pd setxy 0.6 0.9", at, (7.6, 7.9));
    assert_line("pd move-to patch 0 1", at, (7.0, 8.0));
    assert_line("pd set xcor 0.7", at, (7.7, 6.1));
    assert_line("pd set ycor -8", at, (6.3, 6.0));
    assert_line("pd setxy xcor + 9.2 ycor - 4.4", at, (8.5, 8.7));
}

#[test]
fn an_erasing_pen_goes_straight_to_a_point_inside_the_world() {
    assert_line("pe setxy 0.6 0.9", (6.3, 6.1), (0.6, 0.9));
    assert_line("pe move-to patch 0 1", (6.3, 6.1), (0.0, 1.0));
    assert_line("pd home", (6.3, 6.1), (0.0, 0.0));
}

#[test]
fn a_move_past_an_edge_is_as_long_as_the_way_there() {
    // From 6.3 to 11.6, which is 4.6: 5.3 long, to the left.
    assert_line("pe set xcor xcor + 5.3", (6.3, 6.1), (1.0, 6.1));
    // Turtle 1 is taken from (4.8, 0.2) by (-6.3, -6.1), or (0.7, 0.9) by the shorter way.
    let k = (6.3f64.hypot(6.1)) / 0.7f64.hypot(0.9);
    assert_line(
        "create-link-to turtle 1 [ tie ] ask turtle 1 [ pd ] home",
        (4.8, 0.2),
        (4.8 + 0.7 * k, 0.2 + 0.9 * k),
    );
}

#[test]
fn a_move_of_whole_worlds_draws_toward_270() {
    assert_line("pe setxy xcor ycor + 7", (6.3, 6.1), (-0.7, 6.1));
}

#[test]
fn steps_along_the_heading_draw_where_they_go() {
    assert_line("pd set heading 90 jump 5.3", (6.3, 6.1), (11.6, 6.1));
}
