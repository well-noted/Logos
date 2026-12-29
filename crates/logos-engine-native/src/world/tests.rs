use super::*;
use crate::rng::{Draws, MersenneTwister};
use crate::value::AgentKind;

fn world_from(code: &str, interface: &[&str]) -> World {
    let structure = logos_syntax::structure_of([code]);
    let interface: Vec<String> = interface.iter().map(|s| s.to_string()).collect();
    let layout = Layout::new(&structure, &interface).unwrap();
    World::new(
        Topology::new((-5, 5), (-5, 5), true, true).unwrap(),
        layout,
        0,
    )
}

const WOLF_SHEEP: &str = "
        globals [ max-sheep grass ]
        breed [ sheep a-sheep ]
        breed [ wolves wolf ]
        turtles-own [ energy ]
        patches-own [ countdown ]
        sheep-own [ wool ]
        wolves-own [ hunger wool ]
        undirected-link-breed [ friendships friendship ]
        directed-link-breed [ chases chase ]
        friendships-own [ strength ]
        links-own [ weight ]
        to setup end";

#[test]
fn the_layout_follows_the_declarations() {
    let w = world_from(WOLF_SHEEP, &["initial-number-sheep"]);
    let l = w.layout();
    assert_eq!(l.globals, ["INITIAL-NUMBER-SHEEP", "MAX-SHEEP", "GRASS"]);
    let names: Vec<&str> = l.breeds.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "TURTLES",
            "LINKS",
            "SHEEP",
            "WOLVES",
            "FRIENDSHIPS",
            "CHASES"
        ]
    );
    let wolves = l.breed_id("wolves").unwrap();
    assert_eq!(
        w.turtle_var_names(wolves),
        [
            "WHO",
            "COLOR",
            "HEADING",
            "XCOR",
            "YCOR",
            "SHAPE",
            "LABEL",
            "LABEL-COLOR",
            "BREED",
            "HIDDEN?",
            "SIZE",
            "PEN-SIZE",
            "PEN-MODE",
            "ENERGY",
            "HUNGER",
            "WOOL"
        ]
    );
    // Each breed's `wool` is its own column.
    let sheep = l.breed_id("sheep").unwrap();
    assert_eq!(w.turtle_var(sheep, "wool"), Some(TurtleVar::BreedOwn(0)));
    assert_eq!(w.turtle_var(wolves, "wool"), Some(TurtleVar::BreedOwn(2)));
    assert_eq!(w.turtle_var(BreedId::TURTLES, "wool"), None);
    assert_eq!(
        w.patch_var_names(),
        [
            "PXCOR",
            "PYCOR",
            "PCOLOR",
            "PLABEL",
            "PLABEL-COLOR",
            "COUNTDOWN"
        ]
    );
    let friendships = l.breed_id("friendships").unwrap();
    assert_eq!(
        w.link_var(friendships, "strength"),
        Some(LinkVar::BreedOwn(0))
    );
    assert_eq!(w.link_var(friendships, "weight"), Some(LinkVar::Own(0)));
    assert!(l.breed(l.breed_id("chases").unwrap()).directed);
    assert!(!l.breed(friendships).directed);
}

#[test]
fn names_declared_twice_are_refused() {
    for code in [
        "globals [ a a ]",
        "turtles-own [ color ]",
        "patches-own [ pcolor ]",
        "turtles-own [ heat ] patches-own [ heat ]",
        "breed [ cats cat ] cats-own [ energy ] turtles-own [ energy ]",
        "links-own [ end1 ]",
    ] {
        let s = logos_syntax::structure_of([code]);
        assert!(Layout::new(&s, &[]).is_err(), "{code}");
    }
    // Turtles and links share built-in names, and two breeds may each own a name.
    let s = logos_syntax::structure_of([
        "links-own [ energy ] turtles-own [ energy ] breed [ a b ] breed [ c d ] a-own [ x ] c-own [ x ]",
    ]);
    assert!(Layout::new(&s, &[]).is_ok());
    let s = logos_syntax::structure_of(["globals [ speed ]"]);
    assert!(Layout::new(&s, &["SPEED".to_string()]).is_err());
}

#[test]
fn new_agents_start_with_netlogo_defaults() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    assert_eq!(w.patch_count(), 121);
    let p = w.patch(2, -3).unwrap();
    assert_eq!(w.get_patch(p, PatchVar::Pxcor), Value::Number(2.0));
    assert_eq!(w.get_patch(p, PatchVar::Pycor), Value::Number(-3.0));
    assert_eq!(w.get_patch(p, PatchVar::Pcolor), Value::ZERO);
    assert_eq!(w.get_patch(p, PatchVar::Plabel), Value::string(""));
    assert_eq!(w.get_patch(p, PatchVar::PlabelColor), Value::Number(9.9));
    assert_eq!(w.get_patch(p, PatchVar::Own(0)), Value::ZERO);

    let sheep = w.layout().breed_id("sheep").unwrap();
    let t = w.create_turtle(sheep, Value::Number(45.0), 90.0, (1.0, 2.0));
    assert_eq!(t, Who(0));
    let get = |w: &World, v| w.get_turtle(t, v).unwrap();
    assert_eq!(get(&w, TurtleVar::Who), Value::Number(0.0));
    assert_eq!(get(&w, TurtleVar::Shape), Value::string("default"));
    assert_eq!(get(&w, TurtleVar::Label), Value::string(""));
    assert_eq!(get(&w, TurtleVar::LabelColor), Value::Number(9.9));
    assert_eq!(
        get(&w, TurtleVar::Breed),
        Value::AgentSet(AgentSet::TurtleBreed(sheep))
    );
    assert_eq!(get(&w, TurtleVar::Hidden), Value::Boolean(false));
    assert_eq!(get(&w, TurtleVar::Size), Value::Number(1.0));
    assert_eq!(get(&w, TurtleVar::PenSize), Value::Number(1.0));
    assert_eq!(get(&w, TurtleVar::PenMode), Value::string("up"));
    assert_eq!(get(&w, TurtleVar::Own(0)), Value::ZERO);
    assert_eq!(get(&w, TurtleVar::BreedOwn(0)), Value::ZERO);
    // A sheep has no `hunger`.
    assert!(matches!(
        w.get_turtle(t, TurtleVar::BreedOwn(1)),
        Err(WorldError::NotOwned { .. })
    ));

    let a = w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
    let k = w.create_link(t, a, BreedId::LINKS, false).unwrap().unwrap();
    assert_eq!(w.get_link(k, LinkVar::Color).unwrap(), Value::Number(5.0));
    assert_eq!(w.get_link(k, LinkVar::Thickness).unwrap(), Value::ZERO);
    assert_eq!(
        w.get_link(k, LinkVar::Shape).unwrap(),
        Value::string("default")
    );
    assert_eq!(
        w.get_link(k, LinkVar::TieMode).unwrap(),
        Value::string("none")
    );
    assert_eq!(
        w.get_link(k, LinkVar::Breed).unwrap(),
        Value::AgentSet(AgentSet::Links)
    );
    let friendships = w.layout().breed_id("friendships").unwrap();
    // NetLogo refuses links of a breed beside links of no breed.
    assert!(w.create_link(t, a, friendships, false).is_err());
    w.clear_links();
    let f = w.create_link(t, a, friendships, false).unwrap().unwrap();
    assert_eq!(
        w.get_link(f, LinkVar::Breed).unwrap(),
        Value::AgentSet(AgentSet::LinkBreed(friendships))
    );
}

#[test]
fn setting_variables_checks_and_normalizes_them() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let t = w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
    let set = |w: &mut World, var, v: Value| w.set_turtle(t, var, v);
    set(&mut w, TurtleVar::Color, Value::Number(145.0)).unwrap();
    assert_eq!(
        w.get_turtle(t, TurtleVar::Color).unwrap(),
        Value::Number(5.0)
    );
    set(&mut w, TurtleVar::Color, Value::Number(-10.0)).unwrap();
    assert_eq!(
        w.get_turtle(t, TurtleVar::Color).unwrap(),
        Value::Number(130.0)
    );
    let rgb = Value::list(vec![Value::Number(255.0), Value::ZERO, Value::Number(10.0)]);
    set(&mut w, TurtleVar::Color, rgb.clone()).unwrap();
    assert_eq!(w.get_turtle(t, TurtleVar::Color).unwrap(), rgb);
    let bad = Value::list(vec![Value::Number(256.0), Value::ZERO, Value::ZERO]);
    assert!(set(&mut w, TurtleVar::Color, bad).is_err());
    set(&mut w, TurtleVar::Heading, Value::Number(-90.0)).unwrap();
    assert_eq!(
        w.get_turtle(t, TurtleVar::Heading).unwrap(),
        Value::Number(270.0)
    );
    set(&mut w, TurtleVar::Heading, Value::Number(-1e-20)).unwrap();
    assert_eq!(w.get_turtle(t, TurtleVar::Heading).unwrap(), Value::ZERO);
    set(&mut w, TurtleVar::Xcor, Value::Number(6.0)).unwrap();
    assert_eq!(w.turtle_xy(t), Some((-5.0, 0.0)));
    set(&mut w, TurtleVar::Shape, Value::string("Circle")).unwrap();
    assert_eq!(
        w.get_turtle(t, TurtleVar::Shape).unwrap(),
        Value::string("circle")
    );
    // Any text is a pen mode, as in NetLogo 7.0.4.
    set(&mut w, TurtleVar::PenMode, Value::string("sideways")).unwrap();
    assert_eq!(
        w.get_turtle(t, TurtleVar::PenMode).unwrap(),
        Value::string("sideways")
    );
    assert!(set(&mut w, TurtleVar::Size, Value::Boolean(true)).is_err());
    assert!(set(&mut w, TurtleVar::Who, Value::Number(3.0)).is_err());

    let bounded = Topology::new((-5, 5), (-5, 5), false, false).unwrap();
    let mut b = World::new(bounded, w.layout().clone(), 0);
    let t = b.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
    assert_eq!(
        b.set_turtle(t, TurtleVar::Xcor, Value::Number(5.5)),
        Err(WorldError::BeyondEdge)
    );
    b.set_turtle(t, TurtleVar::Xcor, Value::Number(5.49))
        .unwrap();
}

#[test]
fn changing_breed_gives_the_new_breeds_variables_and_shape() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let sheep = w.layout().breed_id("sheep").unwrap();
    let wolves = w.layout().breed_id("wolves").unwrap();
    w.set_default_shape(sheep, "Sheep");
    let t = w.create_turtle(sheep, Value::ZERO, 0.0, (0.0, 0.0));
    assert_eq!(
        w.get_turtle(t, TurtleVar::Shape).unwrap(),
        Value::string("sheep")
    );
    w.set_turtle(t, TurtleVar::BreedOwn(0), Value::Number(3.0))
        .unwrap();
    w.set_turtle(t, TurtleVar::Own(0), Value::Number(7.0))
        .unwrap();
    w.set_turtle(
        t,
        TurtleVar::Breed,
        Value::AgentSet(AgentSet::TurtleBreed(wolves)),
    )
    .unwrap();
    assert_eq!(w.turtle_breed(t), Some(wolves));
    assert_eq!(
        w.get_turtle(t, TurtleVar::Shape).unwrap(),
        Value::string("default")
    );
    assert_eq!(
        w.get_turtle(t, TurtleVar::Own(0)).unwrap(),
        Value::Number(7.0)
    );
    // `wool`, which both breeds declare, keeps its value and `hunger` starts at 0 (NetLogo's
    // answer, recorded: `breed-change-keeps-variables` in the native bridge's
    // `tests/primitives.rs`).
    assert_eq!(
        w.get_turtle(t, TurtleVar::BreedOwn(2)).unwrap(),
        Value::Number(3.0)
    );
    assert_eq!(
        w.get_turtle(t, TurtleVar::BreedOwn(1)).unwrap(),
        Value::ZERO
    );
    // A wolf reads the `wool` column that is its own.
    assert_eq!(
        w.get_turtle(t, TurtleVar::BreedOwn(0)).unwrap(),
        Value::Number(3.0)
    );
    // `hunger` belongs to wolves only.
    let lamb = w.create_turtle(sheep, Value::ZERO, 0.0, (0.0, 0.0));
    assert!(w.get_turtle(lamb, TurtleVar::BreedOwn(1)).is_err());
    assert!(
        w.set_turtle(t, TurtleVar::Breed, Value::AgentSet(AgentSet::Links))
            .is_err()
    );
}

#[test]
fn turtles_keep_who_order_through_deaths_and_packing() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let sheep = w.layout().breed_id("sheep").unwrap();
    for i in 0..200 {
        let breed = if i % 3 == 0 { sheep } else { BreedId::TURTLES };
        let t = w.create_turtle(breed, Value::ZERO, 0.0, (0.0, 0.0));
        w.set_turtle(t, TurtleVar::Own(0), Value::Number(i as f64))
            .unwrap();
    }
    for i in (0..200).filter(|i| i % 4 != 0) {
        assert!(w.kill_turtle(Who(i)));
    }
    assert!(!w.kill_turtle(Who(1)));
    assert_eq!(w.turtle_count(), 50);
    // The next turtle packs the columns; who numbers and values stay.
    let t = w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
    assert_eq!(t, Who(200));
    assert_eq!(w.turtles.slots(), 51);
    let members = w.members(&AgentSet::Turtles);
    let expected: Vec<Agent> = (0..200)
        .filter(|i| i % 4 == 0)
        .chain([200])
        .map(|i| Agent::Turtle(Who(i)))
        .collect();
    assert_eq!(members, expected);
    for i in (0..200).filter(|i| i % 4 == 0) {
        assert_eq!(
            w.get_turtle(Who(i), TurtleVar::Own(0)).unwrap(),
            Value::Number(i as f64)
        );
    }
    let sheep_members = w.members(&AgentSet::TurtleBreed(sheep));
    assert_eq!(
        sheep_members.len(),
        (0..200).filter(|i| i % 12 == 0).count()
    );
    // A fixed set loses its dead members but keeps its order.
    let fixed = AgentSet::TurtleList(Arc::from([Who(8), Who(4), Who(5), Who(0)]));
    assert_eq!(
        w.members(&fixed),
        [
            Agent::Turtle(Who(8)),
            Agent::Turtle(Who(4)),
            Agent::Turtle(Who(0))
        ]
    );
    w.clear_turtles();
    assert_eq!(w.turtle_count(), 0);
    assert_eq!(
        w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0)),
        Who(0)
    );
}

#[test]
fn a_value_within_one_turn_is_brought_round_as_the_general_remainder_brings_it() {
    let general = |x: f64, m: f64| ((x % m) + m) % m;
    for m in [360.0f64, 140.0] {
        let up = |x: f64| f64::from_bits(x.to_bits() + 1);
        let down = |x: f64| f64::from_bits(x.to_bits() - 1);
        let mut xs = vec![
            m,
            up(m),
            down(2.0 * m),
            -m,
            down(-m),
            -0.0,
            -5e-324,
            -1e-300,
        ];
        xs.extend([up(-m), down(m), -1e-17, -0.1, 0.0, 2.0 * m]);
        xs.extend((0..200_000).map(|k| -m + 3.0 * m * f64::from(k) / 200_000.0));
        xs.extend((1..2000).map(|k| -f64::from(k) * 1e-14));
        for x in xs {
            let expected = if (0.0..m).contains(&x) {
                x
            } else {
                general(x, m)
            };
            assert_eq!(modulo(x, m).to_bits(), expected.to_bits(), "{x} mod {m}");
        }
    }
}

#[test]
fn turtles_are_found_after_packing_in_the_index_and_below_it() {
    // Every who number, living or not, against what the columns hold, after packs with
    // the who numbers close together (the index), with one old turtle or a block of them
    // kept far below the rest and others here and there (the pages), and with one so far
    // below that it is searched for.
    let check = |w: &World, made: u32| {
        for i in 0..made + 3 {
            let who = Who(i);
            let expected = w.turtles.who.iter().position(|x| *x == who);
            let expected = expected.filter(|&s| w.turtles.alive[s]);
            assert_eq!(w.turtles.slot(who), expected, "turtle {i}");
        }
    };
    for case in 0..5 {
        let mut w = world_from(WOLF_SHEEP, &[]);
        let mut made = 0;
        for round in 0..6 {
            for _ in 0..if case == 4 { 4000 } else { 400 } {
                w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
                made += 1;
            }
            // Close together: most turtles die, those left are near one another. Spread
            // out: one old turtle stays far below the rest. A block: the first 100 stay.
            // Here and there: one in 50 stays.
            for i in 0..made {
                let keep = match case {
                    0 => i % 5 == round,
                    1 => i == 1 || i + 40 >= made,
                    4 => i == 1 || (18_000..18_010).contains(&i) || i + 40 >= made,
                    2 => (5..105).contains(&i) || i + 40 >= made,
                    _ => i % 50 == 7 || i + 40 >= made,
                };
                if !keep {
                    w.kill_turtle(Who(i));
                }
            }
            check(&w, made);
        }
        assert!(!w.turtles.index.is_empty());
        assert_eq!(w.turtles.index_from > 0, case == 4);
        assert_eq!(w.turtles.pages.is_empty(), case == 0);
        // All of them gone, and new ones made.
        for i in 0..made {
            w.kill_turtle(Who(i));
        }
        for _ in 0..200 {
            w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
        }
        check(&w, made + 200);
    }
}

#[test]
fn links_are_ordered_and_die_with_their_ends() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let ts: Vec<Who> = (0..4)
        .map(|_| w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0)))
        .collect();
    let friendships = w.layout().breed_id("friendships").unwrap();
    let chases = w.layout().breed_id("chases").unwrap();
    // Undirected links put the lower who number first; a second link the same way is none.
    let k = w
        .create_link(ts[3], ts[1], friendships, false)
        .unwrap()
        .unwrap();
    assert_eq!((k.end1, k.end2), (ts[1], ts[3]));
    assert_eq!(w.create_link(ts[1], ts[3], friendships, false), Ok(None));
    w.create_link(ts[0], ts[2], friendships, false).unwrap();
    w.create_link(ts[2], ts[0], chases, true).unwrap();
    w.create_link(ts[0], ts[1], friendships, false).unwrap();
    // A breed's links take its direction; links of no breed can't join links of a breed,
    // and a turtle can't link with itself.
    assert!(w.create_link(ts[0], ts[3], chases, false).is_err());
    assert!(w.create_link(ts[0], ts[3], BreedId::LINKS, false).is_err());
    assert_eq!(
        w.create_link(ts[0], ts[0], friendships, false),
        Err(WorldError::LinkToSelf)
    );
    let order: Vec<(u32, u32)> = w
        .members(&AgentSet::Links)
        .into_iter()
        .map(|a| match a {
            Agent::Link(k) => (k.end1.0, k.end2.0),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(order, [(0, 1), (0, 2), (1, 3), (2, 0)]);
    // A turtle's links of every breed, at either end, in the order they were made at it.
    let of_0: Vec<(u32, u32)> = w
        .links_of(ts[0])
        .iter()
        .map(|k| (k.end1.0, k.end2.0))
        .collect();
    assert_eq!(of_0, [(0, 2), (2, 0), (0, 1)]);
    assert_eq!(w.count(&AgentSet::LinkBreed(chases)), 1);
    w.kill_turtle(ts[0]);
    assert_eq!(w.link_count(), 1);
    assert!(w.link_alive(k));
    w.clear_links();
    assert!(
        w.create_link(ts[1], ts[2], BreedId::LINKS, true)
            .unwrap()
            .is_some()
    );
}

#[test]
fn create_turtles_draws_a_color_and_heading_for_each() {
    let mut w = world_from("", &[]);
    let made = w.create_turtles(3, BreedId::TURTLES);
    assert_eq!(made, [Who(0), Who(1), Who(2)]);
    let mut rng = MersenneTwister::new(0);
    for t in made {
        let (color, heading) = random::new_turtle_color_and_heading(&mut rng);
        assert_eq!(
            w.get_turtle(t, TurtleVar::Color).unwrap(),
            Value::Number(color)
        );
        assert_eq!(
            w.get_turtle(t, TurtleVar::Heading).unwrap(),
            Value::Number(heading)
        );
        assert_eq!(w.turtle_xy(t), Some((0.0, 0.0)));
    }
    assert_eq!(w.rng().next_u32(), rng.next_u32());
}

#[test]
fn globals_ticks_and_clearing() {
    let mut w = world_from(WOLF_SHEEP, &["initial-number-sheep"]);
    let slider = w.global_index("initial-number-sheep").unwrap();
    let grass = w.global_index("GRASS").unwrap();
    w.set_global(slider, Value::Number(100.0));
    w.set_global(grass, Value::Boolean(true));
    assert!(w.tick_advance(1.0).is_err());
    w.reset_ticks();
    w.tick_advance(1.0).unwrap();
    w.tick_advance(0.5).unwrap();
    assert_eq!(w.ticks(), Some(1.5));
    let p = w.patch(0, 0).unwrap();
    w.set_patch(p, PatchVar::Pcolor, Value::Number(55.0))
        .unwrap();
    assert!(w.set_patch(p, PatchVar::Pxcor, Value::ZERO).is_err());
    w.create_turtles(2, BreedId::TURTLES);
    w.clear_all();
    assert_eq!(w.global(slider), &Value::Number(100.0));
    assert_eq!(w.global(grass), &Value::ZERO);
    assert_eq!(w.ticks(), None);
    assert_eq!(w.turtle_count(), 0);
    assert_eq!(w.get_patch(p, PatchVar::Pcolor), Value::ZERO);
}

#[test]
fn values_convert_to_the_protocol_encoding() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let a = w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
    let b = w.create_turtle(BreedId::TURTLES, Value::ZERO, 0.0, (0.0, 0.0));
    let friendships = w.layout().breed_id("friendships").unwrap();
    let k = w.create_link(b, a, friendships, false).unwrap().unwrap();
    let value = Value::list(vec![
        Value::Number(1.5),
        Value::string("x"),
        Value::Boolean(true),
        Value::Turtle(b),
        Value::Patch(w.patch(-5, 5).unwrap()),
        Value::Link(k),
        Value::AgentSet(AgentSet::Turtles),
        Value::Nobody,
    ]);
    assert_eq!(
        w.to_protocol(&value),
        NlValue::List(vec![
            NlValue::Number(1.5),
            NlValue::String("x".into()),
            NlValue::Boolean(true),
            NlValue::Turtle(1),
            NlValue::Patch(-5, 5),
            NlValue::Link {
                ends: (0, 1),
                breed: "friendships".into()
            },
            NlValue::AgentSet {
                kind: AgentKind::Turtles,
                count: 2
            },
            NlValue::Nobody,
        ])
    );
    w.kill_turtle(b);
    assert_eq!(w.to_protocol(&Value::Turtle(b)), NlValue::Nobody);
    assert_eq!(w.to_protocol(&Value::Link(k)), NlValue::Nobody);
}

/// A copy changes only its own part: before and after it was the only owner, and after
/// it was copied again.
#[test]
fn a_shared_part_is_copied_before_a_change_wherever_it_is_shared() {
    let mut a: Shared<Vec<i32>> = vec![1, 2].into();
    a[0] = 5;
    a[0] += 1;
    let b = a.clone();
    a[1] = 7;
    assert_eq!((&a[..], &b[..]), (&[6, 7][..], &[6, 2][..]));
    let mut c = b.clone();
    c[0] = 9;
    c[1] = 9;
    assert_eq!((&b[..], &c[..]), (&[6, 2][..], &[9, 9][..]));
    let d = c.clone();
    drop(b);
    c[0] = 1;
    let mut e = d.clone();
    drop(d);
    e[1] = 3;
    e[1] += 1;
    assert_eq!(
        (&a[..], &c[..], &e[..]),
        (&[6, 7][..], &[1, 9][..], &[9, 4][..])
    );
}

/// `nth_turtle` finds at each place the member `turtle_members` lists there, and the world
/// counts as many as it lists: all alive, after deaths (before and after the columns are
/// packed), with turtles moved into and out of a breed, and for a breed few turtles have.
#[test]
fn the_nth_turtle_is_the_listed_one() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let sheep = w.layout().breed_id("sheep").unwrap();
    let wolves = w.layout().breed_id("wolves").unwrap();
    let check = |w: &World, when: &str| {
        for set in [
            AgentSet::Turtles,
            AgentSet::TurtleBreed(sheep),
            AgentSet::TurtleBreed(wolves),
        ] {
            let listed = w.turtle_members(&set);
            assert_eq!(w.count(&set), listed.len(), "{when}: {set:?}");
            for (n, who) in listed.iter().enumerate() {
                assert_eq!(w.nth_turtle(&set, n), Some(*who), "{when}: {set:?} {n}");
            }
            assert_eq!(w.nth_turtle(&set, listed.len()), None, "{when}: {set:?}");
        }
    };
    let mut whos = w.create_turtles(100, BreedId::TURTLES);
    whos.extend(w.create_turtles(60, sheep));
    whos.extend(w.create_turtles(5, wolves));
    check(&w, "all alive");
    for who in whos.iter().step_by(3) {
        w.kill_turtle(*who);
    }
    check(&w, "after deaths");
    for who in whos.iter().skip(1).step_by(11) {
        let _ = w.set_turtle(
            *who,
            TurtleVar::Breed,
            Value::AgentSet(AgentSet::TurtleBreed(wolves)),
        );
    }
    check(&w, "after breed changes");
    // Making turtles packs the columns once most slots are dead.
    for who in whos.iter().skip(2).step_by(2) {
        w.kill_turtle(*who);
    }
    w.create_turtles(3, sheep);
    check(&w, "after packing");
}

#[test]
fn members_into_lists_what_members_lists() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let sheep = w.layout().breed_id("sheep").unwrap();
    let wolves = w.layout().breed_id("wolves").unwrap();
    let mut whos = w.create_turtles(40, BreedId::TURTLES);
    whos.extend(w.create_turtles(30, sheep));
    whos.extend(w.create_turtles(3, wolves));
    for who in whos.iter().step_by(4) {
        w.kill_turtle(*who);
    }
    // Packed columns too: a turtle made after the deaths.
    w.create_turtles(1, sheep);
    let some: Arc<[Who]> = whos.iter().rev().step_by(3).copied().collect();
    let patches: Arc<[PatchId]> = (0..30).rev().map(PatchId).collect();
    let mut out = vec![Agent::Observer];
    for set in [
        AgentSet::Patches,
        AgentSet::PatchList(patches),
        AgentSet::Turtles,
        AgentSet::TurtleBreed(sheep),
        AgentSet::TurtleBreed(wolves),
        AgentSet::TurtleList(some),
        AgentSet::Links,
    ] {
        w.members_into(&set, &mut out);
        assert_eq!(out, w.members(&set), "{set:?}");
    }
}

#[test]
fn a_walk_visits_what_a_shuffled_list_of_the_members_visits() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let sheep = w.layout().breed_id("sheep").unwrap();
    let friendships = w.layout().breed_id("friendships").unwrap();
    let mut whos = w.create_turtles(40, BreedId::TURTLES);
    whos.extend(w.create_turtles(30, sheep));
    for pair in whos.windows(2).step_by(3) {
        w.create_link(pair[0], pair[1], friendships, false).unwrap();
    }
    for who in whos.iter().step_by(7) {
        w.kill_turtle(*who);
    }
    // Living members only: a list that still holds the dead is shuffled with them counted
    // (`tests/dead_in_sets.rs`), which a list of the living members is not.
    let some: Arc<[Who]> = whos
        .iter()
        .rev()
        .step_by(2)
        .copied()
        .filter(|x| w.turtle_alive(*x))
        .collect();
    let patches: Arc<[PatchId]> = (0..50).rev().map(PatchId).collect();
    let links: Arc<[LinkKey]> = w.links.index.keys().rev().copied().collect();
    let sets = [
        AgentSet::Patches,
        AgentSet::PatchList(patches),
        AgentSet::Turtles,
        AgentSet::TurtleBreed(sheep),
        AgentSet::TurtleList(some),
        AgentSet::Links,
        AgentSet::LinkBreed(friendships),
        AgentSet::LinkList(links),
    ];
    for set in sets {
        let mut a = w.clone();
        let mut order = a.shuffle_start(a.members(&set));
        let mut listed = Vec::new();
        while let Some(agent) = a.shuffle_next(&mut order) {
            listed.push(agent);
        }
        let mut b = w.clone();
        let mut walk = b.walk(&set);
        assert_eq!(walk.len(), b.members(&set).len());
        let mut walked = Vec::new();
        while let Some(agent) = b.walk_next(&mut walk) {
            walked.push(agent);
        }
        assert_eq!(walked, listed, "{set:?}");
        assert!(!walked.is_empty(), "{set:?}");
        // With the walk's kind matched once.
        let mut c = w.clone();
        let mut each = Vec::new();
        let walk = c.walk(&set);
        walk_each!(c, walk, |agent| {
            each.push(agent);
        });
        assert_eq!(each, listed, "{set:?}");
        assert_eq!(c.rng.next_u32(), b.rng.clone().next_u32(), "{set:?}");
        // The generator has drawn the same numbers.
        assert_eq!(a.rng.next_u32(), b.rng.next_u32(), "{set:?}");
    }
    // A member that dies before its turn: all turtles pass it over as a live list does,
    // a set made for the occasion as the list `shuffle_start` makes does.
    // Living members only: a list that still holds the dead is shuffled with them counted
    // (`tests/dead_in_sets.rs`), which a list of the living members is not.
    let some: Arc<[Who]> = whos
        .iter()
        .rev()
        .step_by(2)
        .copied()
        .filter(|x| w.turtle_alive(*x))
        .collect();
    for (set, live) in [
        (AgentSet::Turtles, true),
        (AgentSet::TurtleBreed(sheep), true),
        (AgentSet::TurtleList(some), false),
    ] {
        let mut a = w.clone();
        let mut b = w.clone();
        let mut order = if live {
            live_start(&mut a, &set)
        } else {
            a.shuffle_start(a.members(&set))
        };
        let mut walk = b.walk(&set);
        let (mut listed, mut walked) = (Vec::new(), Vec::new());
        while let Some(agent) = if live {
            live_next(&mut a, &mut order)
        } else {
            a.shuffle_next(&mut order)
        } {
            if let Agent::Turtle(who) = agent {
                a.kill_turtle(Who(who.0 + 1));
            }
            listed.push(agent);
        }
        while let Some(agent) = b.walk_next(&mut walk) {
            if let Agent::Turtle(who) = agent {
                b.kill_turtle(Who(who.0 + 1));
            }
            walked.push(agent);
        }
        assert_eq!(walked, listed, "{set:?}");
        assert_eq!(a.rng.next_u32(), b.rng.next_u32(), "{set:?}");
    }
}

/// A list of a whole kind's or a breed's members in the order a walk of it visits them
/// ([`ShuffledOrder::live`]).
fn live_start(w: &mut World, set: &AgentSet) -> ShuffledOrder<Agent> {
    let members = w.members(set);
    ShuffledOrder::live(members, &mut w.rng)
}

fn live_next(w: &mut World, order: &mut ShuffledOrder<Agent>) -> Option<Agent> {
    let live = Liveness {
        turtles: &w.turtles,
        links: &w.links,
        found: &w.link_found,
    };
    order.next(&mut w.rng, |a| live.alive(a))
}

#[test]
fn a_walk_across_a_packing_visits_what_a_shuffled_list_visits() {
    // Most turtles die, so the columns pack when the next turtle is made; one is made
    // during the walk, and others die, both ways.
    let setup = |w: &mut World| {
        let whos = w.create_turtles(200, BreedId::TURTLES);
        for who in whos.iter().filter(|w| w.0 % 5 != 0) {
            w.kill_turtle(*who);
        }
    };
    let mut a = world_from("turtles-own [ t ]", &[]);
    setup(&mut a);
    let mut b = a.clone();
    let visit = |w: &mut World, agent: Agent, n: usize| {
        if let Agent::Turtle(who) = agent {
            if n == 3 {
                w.create_turtles(1, BreedId::TURTLES);
            }
            w.kill_turtle(Who(who.0 + 5));
        }
    };
    // Whether each visited turtle is still alive, found again by its who number: the next
    // member is fetched before the one visited runs, which may kill it.
    let found = |w: &World, agent: Agent| match agent {
        Agent::Turtle(who) => w.turtle_alive(who),
        _ => true,
    };
    let mut order = live_start(&mut a, &AgentSet::Turtles);
    let mut listed = Vec::new();
    while let Some(agent) = live_next(&mut a, &mut order) {
        visit(&mut a, agent, listed.len());
        listed.push((agent, found(&a, agent)));
    }
    let walk = b.walk(&AgentSet::Turtles);
    let mut walked = Vec::new();
    walk_each!(b, walk, |agent| {
        visit(&mut b, agent, walked.len());
        walked.push((agent, found(&b, agent)));
    });
    assert_eq!(walked, listed);
    assert!(listed.len() > 4);
    assert_eq!(a.rng.next_u32(), b.rng.next_u32());
    // Every turtle is still found where it is, whatever the walk left as last found.
    for who in 0..210 {
        assert_eq!(a.turtle_alive(Who(who)), b.turtle_alive(Who(who)), "{who}");
    }
}

/// What a shuffled walk costs a member, alone (run by hand:
/// `cargo test --release --lib walk_cost -- --ignored --nocapture`).
#[test]
#[ignore]
fn walk_cost() {
    let structure = logos_syntax::structure_of(["turtles-own [ t ]"]);
    let layout = Layout::new(&structure, &[]).unwrap();
    let topology = Topology::new((-25, 25), (-25, 25), true, true).unwrap();
    let mut w = World::new(topology, layout, 1);
    w.create_turtles(1000, BreedId::TURTLES);
    for set in [AgentSet::Patches, AgentSet::Turtles] {
        let members = w.members(&set).len();
        let rounds = 2000;
        let mut sum = 0u64;
        let start = crate::platform::Instant::now();
        for _ in 0..rounds {
            let mut walk = w.walk(&set);
            while let Some(a) = w.walk_next(&mut walk) {
                sum += match a {
                    Agent::Patch(p) => u64::from(p.0),
                    Agent::Turtle(t) => u64::from(t.0),
                    _ => 0,
                };
            }
        }
        let ns = start.elapsed().as_nanos() as f64 / (rounds as f64 * members as f64);
        println!("{set:?}: {ns:.1} ns a member ({sum})");
    }
    // The walk with its kind matched once.
    let rounds = 2000;
    let n = w.patch_count();
    let mut sum = 0u64;
    let start = crate::platform::Instant::now();
    for _ in 0..rounds {
        if let Walk::Patches(mut order) = w.walk(&AgentSet::Patches) {
            while let Some(p) = w.next_patch(&mut order) {
                sum += u64::from(p.0);
            }
        }
    }
    let ns = start.elapsed().as_nanos() as f64 / (rounds as f64 * n as f64);
    println!("patches matched once: {ns:.1} ns a member ({sum})");
    let rounds = 2000;
    let mut sum = 0u64;
    let start = crate::platform::Instant::now();
    for _ in 0..rounds {
        if let Walk::Turtles(mut order, packs) = w.walk(&AgentSet::Turtles) {
            while let Some(t) = w.next_turtle(&mut order, packs) {
                sum += u64::from(t.0);
            }
        }
    }
    let ns = start.elapsed().as_nanos() as f64 / (rounds as f64 * 1000.0);
    println!("turtles matched once: {ns:.1} ns a member ({sum})");
    // The same shuffle of the patches' numbers without the walk around it.
    let rounds = 2000;
    let n = w.patch_count();
    let mut sum = 0u64;
    let start = crate::platform::Instant::now();
    for _ in 0..rounds {
        let mut order =
            ShuffledOrder::new(w.patch_members(&AgentSet::Patches), &mut w.rng, |_| true);
        while let Some(p) = order.next(&mut w.rng, |_| true) {
            sum += u64::from(p.0);
        }
    }
    let ns = start.elapsed().as_nanos() as f64 / (rounds as f64 * n as f64);
    println!("shuffle alone: {ns:.1} ns a member ({sum})");
}

/// `Links::holds`, which tries the place noted for a key before the index, says what the
/// index says for every key ever made, as links die, change breed and are packed, with
/// places noted before and after each change.
#[test]
fn a_link_is_held_where_the_index_says() {
    let mut w = world_from(WOLF_SHEEP, &[]);
    let friendships = w.layout().breed_id("friendships").unwrap();
    let chases = w.layout().breed_id("chases").unwrap();
    let whos = w.create_turtles(30, BreedId::TURTLES);
    let mut made = Vec::new();
    for (i, pair) in whos.windows(2).enumerate() {
        let (breed, directed) = if i % 3 == 0 {
            (chases, true)
        } else {
            (friendships, false)
        };
        if let Ok(Some(k)) = w.create_link(pair[0], pair[1], breed, directed) {
            made.push(k);
        }
    }
    let check = |w: &World, made: &[LinkKey]| {
        for k in made {
            assert_eq!(
                w.links.holds(&w.link_found, *k),
                w.links.index.contains_key(k),
                "{k:?}"
            );
        }
    };
    for round in 0..6 {
        // Places noted for some keys, as reads note them.
        for k in made.iter().skip(round % 2).step_by(2) {
            let _ = w.resolve_link(*k);
        }
        check(&w, &made);
        match round {
            0 => {
                for k in made.iter().step_by(5) {
                    w.kill_link(*k);
                }
            }
            1 => {
                for k in made.clone().iter().skip(1).step_by(4) {
                    let living = w.links.index.contains_key(k);
                    if living && k.breed == friendships && w.change_link_breed(*k, chases).is_ok() {
                        made.push(LinkKey {
                            breed: chases,
                            ..*k
                        });
                    }
                }
            }
            2 => w.links.pack(),
            3 => {
                w.kill_turtle(whos[7]);
                w.kill_turtle(whos[20]);
            }
            4 => {
                w.links.pack();
                let more = w.create_link(whos[0], whos[29], friendships, false);
                made.extend(more.ok().flatten());
            }
            _ => {}
        }
        check(&w, &made);
    }
}

mod table_ids {
    use super::super::TableIds;
    use crate::prims::ExtValue;
    use std::sync::Arc;

    fn array() -> Arc<ExtValue> {
        Arc::new(ExtValue::Array(std::sync::Mutex::new(Vec::new())))
    }

    #[test]
    fn many_living_tables_are_made_in_linear_time() {
        let ids = TableIds::default();
        let started = std::time::Instant::now();
        let kept: Vec<_> = (0..200_000).map(|_| ids.add(|_| array())).collect();
        assert_eq!(ids.living().len(), kept.len());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "making tables took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn dropped_tables_leave_the_list_and_the_rest_keep_their_order() {
        let ids = TableIds::default();
        let mut kept = Vec::new();
        for i in 0..1000 {
            let t = ids.add(|_| array());
            if i % 5 == 0 {
                kept.push(t);
            }
        }
        let living = ids.living();
        assert_eq!(living.len(), kept.len());
        assert!(
            kept.iter()
                .all(|k| living.iter().any(|l| Arc::ptr_eq(k, l)))
        );
    }
}
