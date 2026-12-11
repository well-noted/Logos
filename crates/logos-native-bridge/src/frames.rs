//! The agent-state frame (PROTOCOL.md section 6.2) from a world, read without drawing a
//! random number. The view's frame is drawn by [`crate::render`].

use std::collections::HashMap;

use logos_bridge_client::protocol::binary::{AgentFrame, LinkColumns, TurtleColumns};
use logos_engine_native::world::{LinkVar, PatchVar, TurtleVar};
use logos_engine_native::{Agent, AgentSet, BreedId, PatchId, Value, World};

use crate::color;
use crate::model_file::ModelFile;

/// Which number each shape and breed has in an agent frame.
pub struct Indexes {
    turtle_shapes: HashMap<String, u16>,
    link_shapes: HashMap<String, u16>,
}

impl Indexes {
    pub fn new(file: &ModelFile) -> Indexes {
        let index = |names: &[String]| {
            names
                .iter()
                .enumerate()
                .map(|(i, n)| (n.to_ascii_lowercase(), i as u16))
                .collect()
        };
        Indexes {
            turtle_shapes: index(&file.turtle_shapes),
            link_shapes: index(&file.link_shapes),
        }
    }
}

/// The breed's number in an agent frame: 0 for `turtles` or `links`, then the model's breeds
/// of the same kind in declaration order from 1.
fn breed_index(world: &World, breed: BreedId) -> u16 {
    let breeds = &world.layout().breeds;
    let Some(this) = breeds.get(usize::from(breed.0)) else {
        return 0;
    };
    if breed == BreedId::TURTLES || breed == BreedId::LINKS {
        return 0;
    }
    let before = breeds[2..usize::from(breed.0)]
        .iter()
        .filter(|b| b.is_link == this.is_link)
        .count();
    before as u16 + 1
}

fn number(v: Result<Value, impl std::fmt::Debug>) -> f64 {
    match v {
        Ok(Value::Number(n)) => n,
        _ => 0.0,
    }
}

fn truth(v: Result<Value, impl std::fmt::Debug>) -> bool {
    matches!(v, Ok(Value::Boolean(true)))
}

fn text(v: Result<Value, impl std::fmt::Debug>) -> String {
    match v {
        Ok(Value::String(s)) => s.to_string(),
        _ => String::new(),
    }
}

/// The patches' colors, row by row from the top-left patch, as RGBA.
pub fn patch_colors(world: &World) -> Vec<u8> {
    let n = world.patch_count();
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let c = color::rgba(&world.get_patch(PatchId(i as u32), PatchVar::Pcolor));
        out.extend_from_slice(&[c[0], c[1], c[2], 255]);
    }
    out
}

/// The agent-state frame (layout version 1).
pub fn agents(
    world: &World,
    indexes: &Indexes,
    workspace: u32,
    run: u32,
    sequence: u64,
) -> AgentFrame {
    let topology = world.topology();
    let mut turtles = TurtleColumns::default();
    for agent in world.members(&AgentSet::Turtles) {
        let Agent::Turtle(who) = agent else { continue };
        let get = |var| world.get_turtle(who, var);
        turtles.who.push(who.0 as f64);
        turtles.xcor.push(number(get(TurtleVar::Xcor)));
        turtles.ycor.push(number(get(TurtleVar::Ycor)));
        turtles.heading.push(number(get(TurtleVar::Heading)));
        turtles
            .color
            .push(get(TurtleVar::Color).map_or([0, 0, 0, 255], |c| color::rgba(&c)));
        turtles.size.push(number(get(TurtleVar::Size)));
        let shape = text(get(TurtleVar::Shape)).to_ascii_lowercase();
        turtles
            .shape
            .push(indexes.turtle_shapes.get(&shape).copied().unwrap_or(0));
        turtles
            .breed
            .push(world.turtle_breed(who).map_or(0, |b| breed_index(world, b)));
        turtles.hidden.push(truth(get(TurtleVar::Hidden)));
    }
    let mut links = LinkColumns::default();
    for agent in world.members(&AgentSet::Links) {
        let Agent::Link(key) = agent else { continue };
        let get = |var| world.get_link(key, var);
        links.end1.push(key.end1.0 as f64);
        links.end2.push(key.end2.0 as f64);
        links
            .color
            .push(get(LinkVar::Color).map_or([0, 0, 0, 255], |c| color::rgba(&c)));
        links.thickness.push(number(get(LinkVar::Thickness)));
        let shape = text(get(LinkVar::Shape)).to_ascii_lowercase();
        links
            .shape
            .push(indexes.link_shapes.get(&shape).copied().unwrap_or(0));
        links.breed.push(breed_index(world, key.breed));
        links.hidden.push(truth(get(LinkVar::Hidden)));
        links.directed.push(world.link_directed(key));
    }
    AgentFrame {
        workspace,
        run,
        sequence,
        ticks: world.ticks(),
        min_pxcor: topology.min_pxcor,
        max_pxcor: topology.max_pxcor,
        min_pycor: topology.min_pycor,
        max_pycor: topology.max_pycor,
        patch_rgba: patch_colors(world),
        turtles,
        links,
    }
}
