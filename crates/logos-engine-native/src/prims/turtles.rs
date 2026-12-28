//! Turtles: making them, moving and turning them, and what they see around them; and
//! `diffuse`, which patches do all at once.

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::random;
use crate::strict;
use crate::value::{Agent, BreedId, PatchId, Value, Who};
use crate::world::{PenMode, TurtleVar, WorldError};

use super::Prim;
use super::math::modulo;

/// The step one unit forward takes on a heading: `(sin, cos)` of the heading in degrees,
/// through `StrictMath`. For a whole-number heading NetLogo takes them from a table in which
/// values smaller than 3.2e-15 are 0, so the headings along the axes give exact steps (no
/// turtle moving along an axis in the recordings picks up a small error in its other
/// coordinate); other headings are computed as they are (as NetLogo 7.0.4 does). This is how
/// turtles move; `dx`, `dy` and the patches ahead take [`look`].
pub(crate) fn step(heading: f64) -> (f64, f64) {
    // A whole-number heading in a turtle's range is looked up in a table made by `step_exact`
    // itself, so what it gives is what that gives, bit for bit.
    if (0.0..360.0).contains(&heading) {
        let whole = heading as usize;
        if whole as f64 == heading {
            return whole_steps()[whole];
        }
    }
    crate::memo::step(heading)
}

/// [`step`] for the whole-number headings 0 to 359, made once.
fn whole_steps() -> &'static [(f64, f64); 360] {
    static TABLE: std::sync::OnceLock<[(f64, f64); 360]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|h| step_exact(h as f64)))
}

/// [`step`] worked out each time.
pub(crate) fn step_exact(heading: f64) -> (f64, f64) {
    let r = strict::to_radians(heading);
    let (sin, cos) = strict::sin_cos(r);
    if heading.fract() == 0.0 {
        (snap(sin), snap(cos))
    } else {
        (sin, cos)
    }
}

/// 0 for a sine or cosine smaller than 3.2e-15, which itself stays.
fn snap(v: f64) -> f64 {
    if v.abs() < crate::world::INFINITESIMAL {
        0.0
    } else {
        v
    }
}

/// [`step`] as `dx`, `dy`, `can-move?`, `patch-ahead` and its kin take it: with parts smaller
/// than 3.2e-15 as 0 at every heading, not only at whole ones, before the distance multiplies
/// them. `forward`, `back` and `jump` don't round so (NetLogo 7.0.4, measured:
/// `tests/measured.rs` in the native bridge).
pub(crate) fn look(heading: f64) -> (f64, f64) {
    let (dx, dy) = step(heading);
    (snap(dx), snap(dy))
}

/// The heading `towards` reports for the offsets `(dx, dy)` from one point to another, or
/// `None` when both are 0. Offsets along an axis give exact headings; otherwise NetLogo's
/// arithmetic, which isn't `atan`'s: 270 plus the angle of `(dx, -dy)` turned by pi, in
/// degrees, modulo 360 (as NetLogo 7.0.4 computes it; Flocking's turns match only this way).
pub(crate) fn towards_heading(dx: f64, dy: f64) -> Option<f64> {
    if dx == 0.0 && dy == 0.0 {
        return None;
    }
    if dy == 0.0 {
        return Some(if dx > 0.0 { 90.0 } else { 270.0 });
    }
    if dx == 0.0 {
        return Some(if dy > 0.0 { 0.0 } else { 180.0 });
    }
    Some(crate::memo::heading_off_axes(dx, dy))
}

/// The error of `towards` the agent itself (NetLogo 7.0.4, recorded).
#[cold]
pub(crate) fn no_heading_to_itself() -> Error {
    Error::runtime("No heading is defined from an agent to itself.")
}

/// The error of `towardsxy` to the point the agent is on, and of `towards` another agent at
/// the same place (NetLogo 7.0.4, recorded).
#[cold]
pub(crate) fn no_heading_to_the_point((x, y): (f64, f64)) -> Error {
    Error::runtime(format!(
        "No heading is defined from a point ({},{}) to that same point.",
        super::math::message_number(x),
        super::math::message_number(y)
    ))
}

/// Which side of [`towards_heading`]`(dx, dy)` a heading `h` falls on, when that is clear
/// without working the heading out as NetLogo does (two `StrictMath` calls' worth of work).
///
/// The heading `towards_heading` gives is, up to a few 1e-13 degrees of rounding, `90 + the
/// angle of (dx, -dy)` in degrees, brought into 0 to 360. This works that angle out with a
/// polynomial for the arctangent on 0 to 1 (Abramowitz and Stegun 4.4.49, whose error on that
/// range was measured here at under 1.16e-5 radians, 6.7e-4 degrees, at 1e8 points 1e-8 apart,
/// the error's slope being under 2) and answers only when `h` is more than [`SIDE_MARGIN`]
/// degrees (three times that error) from it. Anything near, near the 0 and 360 seam, on an axis
/// (where `towards_heading` has exact answers), at an offset that isn't a finite number or
/// that is 0, or for a heading outside 0 to 360, is [`Side::Unsure`]: the caller works the
/// heading out and compares it. Nothing worked out here is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// `h < towards_heading(dx, dy)`, certainly.
    Below,
    /// `h > towards_heading(dx, dy)`, certainly.
    Above,
    Unsure,
}

/// How far, in degrees, `h` must be from the approximate heading for [`heading_side`] to
/// answer: three times the approximation's largest error.
const SIDE_MARGIN: f64 = 2e-3;

#[inline]
pub(crate) fn heading_side(h: f64, dx: f64, dy: f64) -> Side {
    if !(dx.is_finite() && dy.is_finite()) || dx == 0.0 || dy == 0.0 || !(0.0..360.0).contains(&h) {
        return Side::Unsure;
    }
    // Which quarter the offsets are in is often enough, but for offsets so near straight up that
    // their heading may come out as 0 or as 360.
    let from = match (dx > 0.0, dy > 0.0) {
        (true, true) => 0.0,
        (true, false) => 90.0,
        (false, false) => 180.0,
        (false, true) => 270.0,
    };
    if dy < 0.0 || dx.abs() > 1e-3 * dy {
        if h < from - SIDE_MARGIN {
            return Side::Below;
        }
        if h > from + 90.0 + SIDE_MARGIN {
            return Side::Above;
        }
    }
    let heading = rough_heading(dx, dy);
    if heading < SIDE_MARGIN || heading > 360.0 - SIDE_MARGIN {
        Side::Unsure
    } else if h < heading - SIDE_MARGIN {
        Side::Below
    } else if h > heading + SIDE_MARGIN {
        Side::Above
    } else {
        Side::Unsure
    }
}

/// Whether the heading to the offsets `(dx, dy)` is within `half` degrees of `heading`, either
/// way around, as NetLogo's arithmetic has it; offsets of 0 are. The exact heading is worked
/// out only when a rough one is within [`SIDE_MARGIN`] of the limit.
#[inline]
pub(crate) fn heading_within(dx: f64, dy: f64, heading: f64, half: f64) -> bool {
    // Offsets of 0, or that aren't finite numbers, give a rough turn that isn't a number,
    // which is neither below nor above.
    let turn = |to: f64| super::math::subtract_headings(to, heading).abs();
    let rough = turn(rough_heading(dx, dy));
    if rough < half - SIDE_MARGIN {
        return true;
    }
    if rough > half + SIDE_MARGIN {
        return false;
    }
    towards_heading(dx, dy).is_none_or(|exact| turn(exact) <= half)
}

/// The heading to the offsets `(dx, dy)`, from 0 to 360, to within a third of
/// [`SIDE_MARGIN`] (see [`Side`]).
#[inline]
fn rough_heading(dx: f64, dy: f64) -> f64 {
    let (ax, ay) = (dx.abs(), dy.abs());
    let t = if ay <= ax { ay / ax } else { ax / ay };
    let u = t * t;
    let mut r = t
        * (0.999_866_0
            + u * (-0.330_299_5 + u * (0.180_141_0 + u * (-0.085_133_0 + u * 0.020_835_1))));
    if ay > ax {
        r = std::f64::consts::FRAC_PI_2 - r;
    }
    if dx < 0.0 {
        r = std::f64::consts::PI - r;
    }
    if dy > 0.0 {
        r = -r;
    }
    let heading = 90.0 + r * (180.0 / std::f64::consts::PI);
    if heading < 0.0 {
        heading + 360.0
    } else {
        heading
    }
}

impl Machine<'_> {
    #[inline]
    pub(crate) fn heading(&self, who: Who) -> Result<f64> {
        if let Some(h) = self.world.turtle_number(who, TurtleVar::Heading) {
            return Ok(h);
        }
        // A dead turtle, for the error.
        match self.world.get_turtle(who, TurtleVar::Heading)? {
            Value::Number(h) => Ok(h),
            _ => unreachable!("headings are numbers"),
        }
    }

    /// `right` or `left`: the turtle's heading turned by `by`.
    pub(crate) fn turn_heading(&mut self, who: Who, by: f64, right: bool) -> Result<()> {
        if let Some(turned) = self.world.turn_turtle(who, by, right) {
            return Ok(turned?);
        }
        let h = self.heading(who)?;
        self.set_heading(who, if right { h + by } else { h - by })
    }

    pub(crate) fn set_heading(&mut self, who: Who, heading: f64) -> Result<()> {
        self.world
            .set_turtle(who, TurtleVar::Heading, Value::Number(heading))?;
        Ok(())
    }

    fn xy(&self, who: Who) -> Result<(f64, f64)> {
        self.world
            .turtle_xy(who)
            .ok_or_else(|| crate::eval::dead(&self.world.dead_turtle_word(who)))
    }

    /// `jump`: `distance` along the heading all at once; when the end is off the edge of a
    /// world that doesn't wrap, the turtle doesn't move. False if it didn't.
    pub(crate) fn jump(&mut self, who: Who, distance: f64) -> Result<bool> {
        if let Some(moved) = self.world.jump_turtle(who, distance) {
            return Ok(moved);
        }
        let (dx, dy) = step(self.heading(who)?);
        let (x, y) = self.xy(who)?;
        match self
            .world
            .move_turtle(who, x + distance * dx, y + distance * dy)
        {
            Ok(()) => Ok(true),
            Err(WorldError::BeyondEdge) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// `forward`: steps of one, then the rest, stopping before the first step that would
    /// leave a world that doesn't wrap ("fd 10.5 is equivalent to repeat 10 [ jump 1 ] jump
    /// 0.5", NetLogo's dictionary). A rest of at most [`crate::world::INFINITESIMAL`] isn't
    /// moved (NetLogo 7.0.4, measured: `fd 3.2e-15` leaves a turtle where it is, `fd 3.21e-15`
    /// moves it, `jump` moves it either way; Chaos in a Box). Each step's position is rounded, so this differs from one
    /// jump in the last places; Termites' `fd 20` matches its recording only this way.
    pub(crate) fn forward(&mut self, who: Who, distance: f64) -> Result<()> {
        if self.world.forward_turtle(who, distance) {
            return Ok(());
        }
        let sign = if distance < 0.0 { -1.0 } else { 1.0 };
        let mut left = distance.abs();
        while left >= 1.0 {
            if !self.jump(who, sign)? {
                return Ok(());
            }
            left -= 1.0;
        }
        if left > crate::world::INFINITESIMAL {
            self.jump(who, sign * left)?;
        }
        Ok(())
    }

    /// Makes `n` turtles with a random color and heading each, at a point, as
    /// `create-turtles` and `sprout` do.
    fn make_turtles(&mut self, n: usize, breed: BreedId, at: (f64, f64)) -> Vec<Agent> {
        (0..n)
            .map(|_| {
                let (color, heading) = random::new_turtle_color_and_heading(self.world.rng());
                Agent::Turtle(
                    self.world
                        .create_turtle(breed, Value::Number(color), heading, at),
                )
            })
            .collect()
    }

    /// Runs the optional commands of a primitive that makes turtles, for each new turtle in
    /// a shuffled order (NetLogo's dictionary: "created all at once then run one at a time,
    /// in random order"). An empty block is not run, so the turtles aren't shuffled: NetLogo's
    /// compiler replaces these primitives with ones that take no commands when the block is
    /// empty (research into its source).
    fn new_turtles_run(
        &mut self,
        made: Vec<Agent>,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<()> {
        if let Some(Node::Commands(block)) = args.get(i)
            && !block.is_empty()
        {
            self.ask_members(made, block, env)?;
        }
        Ok(())
    }

    fn count_arg(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<usize> {
        let n = self.number_arg(prim, args, 0, env)?;
        Ok(n.trunc().max(0.0) as usize)
    }

    pub(crate) fn exec_turtle(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        use Prim::*;
        match prim {
            CreateTurtles(breed) => {
                if env.agent != Agent::Observer {
                    return Err(crate::eval::context_error(prim, env.agent, "observer"));
                }
                let n = self.count_arg(prim, args, env)?;
                let made = self.make_turtles(n, breed, (0.0, 0.0));
                self.new_turtles_run(made, args, 1, env)?;
            }
            CreateOrderedTurtles(breed) => {
                if env.agent != Agent::Observer {
                    return Err(crate::eval::context_error(prim, env.agent, "observer"));
                }
                // Headings evenly spaced from 0 and the 14 base colors in turn.
                let n = self.count_arg(prim, args, env)?;
                let made: Vec<Agent> = (0..n)
                    .map(|i| {
                        let color = 5.0 + 10.0 * (i % 14) as f64;
                        let heading = 360.0 * i as f64 / n as f64;
                        Agent::Turtle(self.world.create_turtle(
                            breed,
                            Value::Number(color),
                            heading,
                            (0.0, 0.0),
                        ))
                    })
                    .collect();
                self.new_turtles_run(made, args, 1, env)?;
            }
            Sprout(breed) => {
                let Agent::Patch(p) = env.agent else {
                    return Err(crate::eval::context_error(prim, env.agent, "patch"));
                };
                let n = self.count_arg(prim, args, env)?;
                let (x, y) = self.world.topology().patch_coords(p);
                let made = self.make_turtles(n, breed, (f64::from(x), f64::from(y)));
                self.new_turtles_run(made, args, 1, env)?;
            }
            Hatch | HatchBreed(_) => {
                let parent = self.turtle(prim, env)?;
                let n = self.count_arg(prim, args, env)?;
                let breed = match prim {
                    HatchBreed(b) => b,
                    _ => self
                        .world
                        .turtle_breed(parent)
                        .ok_or_else(|| crate::eval::dead(&self.world.dead_turtle_word(parent)))?,
                };
                let mut made = Vec::with_capacity(n);
                for _ in 0..n {
                    made.push(Agent::Turtle(self.world.hatch_turtle(parent, breed)?));
                }
                self.new_turtles_run(made, args, 1, env)?;
            }
            Die => {
                match env.agent {
                    Agent::Turtle(w) => {
                        self.world.kill_turtle(w);
                    }
                    Agent::Link(k) => {
                        self.world.kill_link(k);
                    }
                    // NetLogo's words when a patch runs `die`: "this code can't be run by a patch".
                    Agent::Patch(_) => {
                        return Err(Error::runtime("this code can't be run by a patch"));
                    }
                    other => return Err(crate::eval::context_error(prim, other, "turtle or link")),
                }
                self.end_perspective_if_dead();
                return Err(Error::Died);
            }
            Forward | Back => {
                let w = self.turtle(prim, env)?;
                let d = self.number_arg(prim, args, 0, env)?;
                self.forward(w, if prim == Back { -d } else { d })?;
            }
            Jump => {
                let w = self.turtle(prim, env)?;
                let d = self.number_arg(prim, args, 0, env)?;
                self.jump(w, d)?;
            }
            Right | Left => {
                let w = self.turtle(prim, env)?;
                let d = self.number_arg(prim, args, 0, env)?;
                self.turn_heading(w, d, prim == Right)?;
            }
            SetXY => {
                let w = self.turtle(prim, env)?;
                let x = self.number_arg(prim, args, 0, env)?;
                let y = self.number_arg(prim, args, 1, env)?;
                self.set_xy(w, x, y)?;
            }
            Home => {
                let w = self.turtle(prim, env)?;
                self.world.move_turtle(w, 0.0, 0.0)?;
            }
            MoveTo => {
                let w = self.turtle(prim, env)?;
                let target = self.arg(args, 0, env)?;
                let a = self.single_agent(prim, &target)?;
                self.move_to_agent(w, a)?;
            }
            Face | FaceXY => {
                let w = self.turtle(prim, env)?;
                let to = if prim == Face {
                    let target = self.arg(args, 0, env)?;
                    let a = self.single_agent(prim, &target)?;
                    self.position(prim, a)?
                } else {
                    (
                        self.number_arg(prim, args, 0, env)?,
                        self.number_arg(prim, args, 1, env)?,
                    )
                };
                self.face_point(w, to)?;
            }
            HideTurtle | ShowTurtle => {
                let w = self.turtle(prim, env)?;
                self.world
                    .set_turtle(w, TurtleVar::Hidden, Value::Boolean(prim == HideTurtle))?;
            }
            PenDown | PenUp | PenErase => {
                let w = self.turtle(prim, env)?;
                let mode = match prim {
                    PenDown => PenMode::Down,
                    PenUp => PenMode::Up,
                    _ => PenMode::Erase,
                };
                self.world
                    .set_turtle(w, TurtleVar::PenMode, Value::string(mode.as_str()))?;
            }
            Diffuse | Diffuse4 => self.diffuse(prim, args, env)?,
            Uphill | Uphill4 | Downhill | Downhill4 => self.climb(prim, args, env)?,
            _ => unreachable!("{prim:?} is not a turtle command"),
        }
        Ok(Flow::Next)
    }

    /// `move-to`: the turtle goes where a living agent is.
    pub(crate) fn move_to_agent(&mut self, w: Who, a: Agent) -> Result<()> {
        if matches!(a, Agent::Link(_)) {
            return Err(Error::runtime("you can't move-to a link"));
        }
        let (x, y) = self.position(Prim::MoveTo, a)?;
        self.world.put_turtle(w, x, y)?;
        Ok(())
    }

    /// `face` and `facexy`: the turtle turns to a point, or keeps its heading when it is there.
    pub(crate) fn face_point(&mut self, w: Who, to: (f64, f64)) -> Result<()> {
        if let Some(h) = self.towards_point(self.xy(w)?, to)? {
            self.set_heading(w, h)?;
        }
        Ok(())
    }

    /// `setxy`: the turtle moves to the point, or the error for a point beyond the edge.
    pub(crate) fn set_xy(&mut self, w: Who, x: f64, y: f64) -> Result<()> {
        self.world.put_turtle(w, x, y).map_err(|e| match e {
            WorldError::BeyondEdge => Error::runtime(format!(
                "The point [ {} , {} ] is outside of the boundaries of the world and wrapping is not permitted in one or both directions.",
                crate::dump::number((x * 1000.0).round() / 1000.0),
                crate::dump::number((y * 1000.0).round() / 1000.0)
            )),
            other => other.into(),
        })?;
        Ok(())
    }

    /// The heading from one point to another, the shorter way around a wrapping world;
    /// `None` when they are the same point. A point whole worlds away in a world that wraps
    /// (`facexy (xcor + world-width) ycor`) is no way off but isn't the same point: NetLogo
    /// 7.0.4 gives the heading to it as 270 (measured, `tests/measured.rs` in the native
    /// bridge).
    pub(crate) fn towards_point(&self, from: (f64, f64), to: (f64, f64)) -> Result<Option<f64>> {
        let (dx, dy) = self.world.topology().towards_offsets(from, to);
        Ok(towards_heading(dx, dy).or_else(|| (from != to).then_some(270.0)))
    }

    /// The patch `distance` ahead of turtle `w`, whose heading is `h`, or none past an edge
    /// that doesn't wrap: for `patch-ahead` and `can-move?` once their input is worked out.
    pub(crate) fn ahead(&self, w: Who, h: f64, distance: f64) -> Result<Option<PatchId>> {
        let (dx, dy) = look(modulo(h, 360.0));
        let (x, y) = self.xy(w)?;
        Ok(self
            .world
            .topology()
            .patch_at_point(x + distance * dx, y + distance * dy))
    }

    /// `dx` or `dy` of the turtle running the code.
    pub(crate) fn dx_dy(&self, prim: Prim, env: Env) -> Result<f64> {
        let w = self.turtle(prim, env)?;
        let (dx, dy) = look(self.heading(w)?);
        Ok(if prim == Prim::Dx { dx } else { dy })
    }

    pub(crate) fn eval_turtle(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let patch = |p: Option<PatchId>| match p {
            Some(p) => Value::Patch(p),
            None => Value::Nobody,
        };
        Ok(match prim {
            PatchHere => Value::Patch(self.here(prim, env)?),
            PatchAt => {
                let dx = self.number_arg(prim, args, 0, env)?;
                let dy = self.number_arg(prim, args, 1, env)?;
                patch(self.patch_at(prim, env, dx, dy)?)
            }
            // A patch looks from its center.
            PatchAtHeadingAndDistance if matches!(env.agent, Agent::Patch(_)) => {
                let heading = self.number_arg(prim, args, 0, env)?;
                let distance = self.number_arg(prim, args, 1, env)?;
                let (x, y) = self.position(prim, env.agent)?;
                let (dx, dy) = look(modulo(heading, 360.0));
                patch(
                    self.world
                        .topology()
                        .patch_at_point(x + distance * dx, y + distance * dy),
                )
            }
            PatchAhead
            | PatchRightAndAhead
            | PatchLeftAndAhead
            | PatchAtHeadingAndDistance
            | CanMove => {
                let w = self.turtle(prim, env)?;
                let h = self.heading(w)?;
                if matches!(prim, PatchAhead | CanMove) {
                    let distance = self.number_arg(prim, args, 0, env)?;
                    let p = self.ahead(w, h, distance)?;
                    return Ok(if prim == CanMove {
                        Value::Boolean(p.is_some())
                    } else {
                        patch(p)
                    });
                }
                let (heading, distance) = match prim {
                    PatchAhead | CanMove => unreachable!("worked out above"),
                    PatchRightAndAhead => (
                        h + self.number_arg(prim, args, 0, env)?,
                        self.number_arg(prim, args, 1, env)?,
                    ),
                    PatchLeftAndAhead => (
                        h - self.number_arg(prim, args, 0, env)?,
                        self.number_arg(prim, args, 1, env)?,
                    ),
                    _ => (
                        self.number_arg(prim, args, 0, env)?,
                        self.number_arg(prim, args, 1, env)?,
                    ),
                };
                let (dx, dy) = look(modulo(heading, 360.0));
                let (x, y) = self.xy(w)?;
                let p = self
                    .world
                    .topology()
                    .patch_at_point(x + distance * dx, y + distance * dy);
                if prim == CanMove {
                    Value::Boolean(p.is_some())
                } else {
                    patch(p)
                }
            }
            Distance | DistanceXY => {
                let from = self.position(prim, env.agent)?;
                let to = if prim == Distance {
                    let target = self.arg(args, 0, env)?;
                    let a = self.single_agent(prim, &target)?;
                    self.position(prim, a)?
                } else {
                    (
                        self.number_arg(prim, args, 0, env)?,
                        self.number_arg(prim, args, 1, env)?,
                    )
                };
                let d = self.world.topology().distance(from, to);
                // NetLogo 7.0.4 squares the offsets, so a point too far away makes the
                // distance infinity, which it refuses (`distancexy 1e300 0` does, `1e150` doesn't).
                Value::Number(if prim == DistanceXY {
                    super::math::checked(d)?
                } else {
                    d
                })
            }
            Towards | TowardsXY => {
                let from = self.position(prim, env.agent)?;
                let mut same_agent = false;
                let to = if prim == Towards {
                    let target = self.arg(args, 0, env)?;
                    let a = self.single_agent(prim, &target)?;
                    same_agent = a == env.agent;
                    self.position(prim, a)?
                } else {
                    (
                        self.number_arg(prim, args, 0, env)?,
                        self.number_arg(prim, args, 1, env)?,
                    )
                };
                match self.towards_point(from, to)? {
                    Some(h) => Value::Number(h),
                    None if prim == Towards && same_agent => {
                        return Err(no_heading_to_itself());
                    }
                    None => return Err(no_heading_to_the_point(from)),
                }
            }
            Dx | Dy => Value::Number(self.dx_dy(prim, env)?),
            _ => unreachable!("{prim:?} is not a turtle reporter"),
        })
    }

    /// `uphill variable` and its kin (the NetLogo Dictionary): the turtle moves to the center
    /// of the neighboring patch (of eight, or four) with the highest value of the variable
    /// (the lowest for `downhill`), facing it, when that is higher than its own patch's; one
    /// of several tied neighbors is chosen at random. Values that aren't numbers don't count.
    /// The draw and the turn are as NetLogo 7.0.4's positions, headings and later draws show
    /// (`crates/logos-native-bridge/tests/primitives.rs`).
    fn climb(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let Some(Node::Var(crate::code::AgentVar::Patch(var))) = args.first() else {
            return Err(Error::runtime(format!(
                "{} expected a patch variable",
                prim.name()
            )));
        };
        self.climb_by(prim, *var, env)
    }

    /// [`Machine::climb`] by the variable `var`.
    pub(crate) fn climb_by(
        &mut self,
        prim: Prim,
        var: crate::world::PatchVar,
        env: Env,
    ) -> Result<()> {
        let w = self.turtle(prim, env)?;
        let here = self.here(prim, env)?;
        let up = matches!(prim, Prim::Uphill | Prim::Uphill4);
        // A column that holds only numbers is read where it is.
        let numbers = self.world.patch_numbers(var);
        let value = |p: PatchId| {
            let n = match numbers {
                Some(numbers) => numbers[p.0 as usize],
                None => self.world.get_patch(p, var).as_number()?,
            };
            Some(if up { n } else { -n })
        };
        let mut best = value(here).unwrap_or(f64::NEG_INFINITY);
        let (mut winners, mut tied) = ([here; 8], 0);
        let eight = matches!(prim, Prim::Uphill | Prim::Downhill);
        let mut around = [here; 8];
        let count = self.neighbors_into(here, eight, &mut around);
        for &n in &around[..count] {
            if let Some(v) = value(n) {
                if v > best {
                    best = v;
                    winners[0] = n;
                    tied = 1;
                } else if v == best && tied > 0 {
                    winners[tied] = n;
                    tied += 1;
                }
            }
        }
        // One of the winners is drawn even when there is one (NetLogo 7.0.4's draws agree),
        // and the turtle turns from its patch's center to the winner's.
        let t = *self.world.topology();
        let center = |p| {
            let (x, y) = t.patch_coords(p);
            (f64::from(x), f64::from(y))
        };
        // The turtle goes to the center of its own patch first, and stays there when no
        // neighbor is better, with its heading as it was and no random number drawn (NetLogo
        // 7.0.4, measured: `tests/measured.rs` in the native bridge).
        // When it does go on, only its pen or the turtles tied to it can show that it was there.
        if tied == 0 || !self.world.moves_alone(w)? {
            let (x, y) = center(here);
            self.world.put_turtle(w, x, y)?;
        }
        let Some(i) = crate::random::one_of(self.world.rng(), tied) else {
            return Ok(());
        };
        let target = winners[i];
        let to = center(target);
        if let Some(h) = self.towards_point(center(here), to)? {
            self.set_heading(w, h)?;
        }
        self.world.put_turtle(w, to.0, to.1)?;
        Ok(())
    }

    /// `diffuse variable amount`: each patch gives `amount` of its value, shared equally among
    /// its eight neighbors (four for `diffuse4`); past the edge of a world that doesn't wrap,
    /// the shares that have no neighbor to go to stay with the patch (NetLogo's dictionary).
    /// Every patch's new value comes from the old values, with NetLogo's arithmetic
    /// ([`crate::diffusion`]), on the GPU when one is set; a patch is set only when its value
    /// changes.
    fn diffuse(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let Some(Node::Var(crate::code::AgentVar::Patch(var))) = args.first() else {
            return Err(Error::runtime(format!(
                "{} expected a patch variable",
                prim.name()
            )));
        };
        let var = *var;
        let amount = self.number_arg(prim, args, 1, env)?;
        if !(0.0..=1.0).contains(&amount) {
            return Err(Error::runtime(format!(
                "{} is not in the allowed range for diffusion coefficient (0.0 to 1.0)",
                crate::dump::number(amount)
            )));
        }
        let count = self.world.patch_count();
        // A column that holds only numbers is copied as it is; otherwise each patch is read,
        // and the first that holds something else is the error.
        let old = match self.world.patch_numbers(var) {
            Some(column) => column.to_vec(),
            None => {
                let mut old = Vec::with_capacity(count);
                for i in 0..count {
                    match self.world.get_patch(PatchId(i as u32), var) {
                        Value::Number(n) => old.push(n),
                        other => {
                            return Err(Error::runtime(format!(
                                "{} expected the variable to hold numbers, but a patch holds {}",
                                prim.name(),
                                crate::dump::describe(self.world, &other)
                            )));
                        }
                    }
                }
                old
            }
        };
        let eight = prim == Prim::Diffuse;
        let t = *self.world.topology();
        #[cfg(feature = "gpu")]
        let new = match self.io.gpu.as_mut() {
            Some(gpu) => gpu.diffuse(&old, &t, eight, amount),
            None => crate::diffusion::diffuse(&old, &t, eight, amount),
        };
        #[cfg(not(feature = "gpu"))]
        let new = crate::diffusion::diffuse(&old, &t, eight, amount);
        if self.world.set_changed_patch_numbers(var, &new, &old) {
            return Ok(());
        }
        for (i, (&new, &mine)) in new.iter().zip(&old).enumerate() {
            let p = PatchId(i as u32);
            if new != mine && !self.world.set_patch_number(p, var, new) {
                self.world.set_patch(p, var, Value::Number(new))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod step_tests {
    use super::*;

    /// The table and the shortcut give what working a step out each time gives, bit for bit.
    #[test]
    fn step_is_step_exact() {
        let same = |a: (f64, f64), b: (f64, f64)| {
            a.0.to_bits() == b.0.to_bits() && a.1.to_bits() == b.1.to_bits()
        };
        for h in -400..=800 {
            let h = f64::from(h);
            assert!(same(step(h), step_exact(h)), "heading {h}");
            assert!(
                same(step(h + 0.25), step_exact(h + 0.25)),
                "heading {}",
                h + 0.25
            );
        }
        for h in [-0.0, 359.999_999_999, 360.0, f64::NAN, f64::INFINITY] {
            let (a, b) = (step(h), step_exact(h));
            assert!(
                same(a, b) || (a.0.is_nan() && b.0.is_nan() && a.1.is_nan() && b.1.is_nan()),
                "heading {h}"
            );
        }
    }
}

#[cfg(test)]
mod side_tests {
    use super::*;

    /// A small generator (SplitMix64), so the test needs nothing from the engine.
    struct Generator(u64);

    impl Generator {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// `heading_within` answers as the exact heading does: for offsets of every size, along the
    /// axes too, and limits that are random, or at the exact turn or a few steps of the number
    /// format from it.
    #[test]
    fn within_agrees_with_the_heading_towards_gives() {
        let mut g = Generator(11);
        for i in 0..2_000_000u64 {
            let mut offset = || match i % 4 {
                0 => g.unit() * 20.0 - 10.0,
                1 => (g.unit() - 0.5) * 10f64.powi((g.next() % 40) as i32 - 20),
                2 => f64::from(g.next() as i32 % 9),
                _ => f64::from(g.next() as i32 % 500) / 2.0,
            };
            let (dx, dy) = (offset(), offset());
            let heading = match g.next() % 3 {
                0 => (g.next() % 360) as f64,
                _ => g.unit() * 360.0,
            };
            let exact = towards_heading(dx, dy)
                .map(|to| super::super::math::subtract_headings(to, heading).abs());
            let near = exact.unwrap_or(0.0);
            for half in [
                g.unit() * 180.0,
                (g.next() % 181) as f64,
                near,
                f64::from_bits(near.to_bits() + g.next() % 4),
                f64::from_bits(near.to_bits().saturating_sub(g.next() % 4)),
                near + (g.unit() - 0.5) * 0.01,
            ] {
                assert_eq!(
                    heading_within(dx, dy, heading, half),
                    exact.is_none_or(|turn| turn <= half),
                    "{dx} {dy} {heading} {half}"
                );
            }
        }
    }

    /// Whenever `heading_side` answers, it answers as the heading `towards_heading` gives
    /// compares; over offsets of every size and sign, and headings from random ones to ones a
    /// few steps of the number format, or a few thousandths of a degree, from the exact heading.
    #[test]
    fn side_agrees_with_the_heading_towards_gives() {
        let mut g = Generator(7);
        let (mut asked, mut answered) = (0u64, 0u64);
        let (mut random_asked, mut random_answered) = (0u64, 0u64);
        for i in 0..4_000_000u64 {
            let (dx, dy) = match i % 4 {
                0 => (g.unit() * 2.0 - 1.0, g.unit() * 2.0 - 1.0),
                // Corners of patches around a turtle in a patch: offsets within 1.
                1 => (
                    g.unit() - 0.5 + (g.next() % 3) as f64 - 1.0,
                    g.unit() * 3.0 - 1.5,
                ),
                2 => (
                    (g.unit() - 0.5) * 10f64.powi((g.next() % 40) as i32 - 20),
                    (g.unit() - 0.5) * 10f64.powi((g.next() % 40) as i32 - 20),
                ),
                _ => (
                    f64::from(g.next() as i32 % 500) / 2.0 + 0.5,
                    f64::from(g.next() as i32 % 500) / 2.0 - 0.5,
                ),
            };
            let Some(exact) = towards_heading(dx, dy) else {
                assert_eq!(heading_side(g.unit() * 360.0, dx, dy), Side::Unsure);
                continue;
            };
            let near = |k: i64| f64::from_bits((exact.to_bits() as i64 + k) as u64);
            let tries = [
                g.unit() * 360.0,
                exact + (g.unit() - 0.5) * 0.01,
                exact + (g.unit() - 0.5) * 1e-6,
                near((g.next() % 2001) as i64 - 1000),
                near(1),
                near(-1),
                exact,
                (exact + 180.0) % 360.0,
            ];
            for (k, h) in tries.into_iter().enumerate() {
                asked += 1;
                random_asked += u64::from(k == 0);
                match heading_side(h, dx, dy) {
                    Side::Below => {
                        answered += 1;
                        random_answered += u64::from(k == 0);
                        assert!(h < exact, "h {h} dx {dx} dy {dy} exact {exact}");
                    }
                    Side::Above => {
                        answered += 1;
                        random_answered += u64::from(k == 0);
                        assert!(h > exact, "h {h} dx {dx} dy {dy} exact {exact}");
                    }
                    Side::Unsure => {}
                }
            }
        }
        // Most random headings are answered: the margin is a few thousandths of a degree.
        assert!(
            answered > 0 && random_answered * 10 > random_asked * 9,
            "{random_answered} of {random_asked} ({answered} of {asked})"
        );
    }

    /// The approximation itself stays within 1.16e-5 radians of the arctangent on 0 to 1, as
    /// the margin counts on: every point of a grid a millionth apart (the error's slope being
    /// under 2, between points it can't differ by more than 1e-6).
    #[test]
    fn the_polynomial_is_within_its_error() {
        let p = |t: f64| {
            let u = t * t;
            t * (0.999_866_0
                + u * (-0.330_299_5 + u * (0.180_141_0 + u * (-0.085_133_0 + u * 0.020_835_1))))
        };
        let mut worst = 0.0f64;
        for i in 0..=1_000_000u32 {
            let t = f64::from(i) / 1e6;
            worst = worst.max((p(t) - strict::atan(t)).abs());
        }
        assert!(worst < 1.16e-5, "{worst}");
    }

    /// Axes, the origin, offsets that aren't numbers, and headings outside 0 to 360 are left to
    /// the caller.
    #[test]
    fn side_leaves_the_rest_to_the_caller() {
        for (h, dx, dy) in [
            (10.0, 0.0, 0.0),
            (10.0, 1.0, 0.0),
            (10.0, 0.0, 1.0),
            (10.0, f64::NAN, 1.0),
            (10.0, 1.0, f64::INFINITY),
            (f64::NAN, 1.0, 1.0),
            (-1.0, 1.0, 1.0),
            (360.0, 1.0, 1.0),
        ] {
            assert_eq!(heading_side(h, dx, dy), Side::Unsure, "{h} {dx} {dy}");
        }
        // Near the seam: towards north-north-east and north-north-west of 1e-4 degrees.
        assert_eq!(heading_side(10.0, 1e-6, 1.0), Side::Unsure);
        assert_eq!(heading_side(10.0, -1e-6, 1.0), Side::Unsure);
    }
}
