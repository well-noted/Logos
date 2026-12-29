//! Control structures, the tick counter, clearing the world, and output.

use std::sync::Arc;

use crate::code::{Node, Slot, Stmt};
use crate::dump::dump;
use crate::eval::{
    Env, Error, Exec, Flow, Machine, Perspective, Result, UserAnswer, UserRequest, commands,
    reporter,
};
use crate::random;
use crate::value::{Agent, AgentSet, BreedId, Value};
use crate::world::DrawEvent;

use super::Prim;

/// The arguments of `run` or `runresult` and the local variables the compiler added after them
/// ([`Node::Scope`]).
pub(crate) fn split_scope(args: &[Node]) -> (&[Node], &[(Arc<str>, Slot)]) {
    match args.split_last() {
        Some((Node::Scope(scope), rest)) => (rest, scope),
        _ => (args, &[]),
    }
}

/// `run` or `runresult` given text and more inputs: NetLogo 7.0.4 stops before working the
/// others out, naming the primitive as the code writes it (here as it is usually written, in
/// lower case).
/// `stop` in the commands of `carefully`, `with-local-randomness` or `without-interruption` ends
/// those commands only, and the procedure goes on after them (NetLogo 7.0.4, probed); written in
/// an anonymous procedure inside them, it does the same. Where these commands are themselves in
/// an anonymous procedure (`in_lambda`: the compiler gave one input more), a `stop` in them ends
/// the procedure around, as it does there anywhere else.
fn block_stop(ran: Exec, in_lambda: bool) -> Exec {
    match ran {
        Ok(Flow::Stop) | Err(Error::StopProcedure) if !in_lambda => Ok(Flow::Next),
        Err(Error::StopRun) => Ok(Flow::Next),
        other => other,
    }
}

fn further_inputs(name: &str) -> Error {
    Error::runtime(format!(
        "{name} doesn't accept further inputs if the first is a string"
    ))
}

/// How many times `foreach` of these lists runs its commands: their length, which they must share.
pub(crate) fn foreach_length(lists: &[crate::value::List]) -> Result<usize> {
    let len = lists.first().map_or(0, |l| l.len());
    if lists.iter().any(|l| l.len() != len) {
        return Err(Error::runtime(
            "All the list arguments to FOREACH must be the same length.",
        ));
    }
    Ok(len)
}

/// The world's size or an edge of it, for `world-width` and its kin.
pub(crate) fn world_bound(prim: Prim, topology: &crate::topology::Topology) -> f64 {
    match prim {
        Prim::WorldWidth => f64::from(topology.width()),
        Prim::WorldHeight => f64::from(topology.height()),
        Prim::MinPxcor => f64::from(topology.min_pxcor),
        Prim::MaxPxcor => f64::from(topology.max_pxcor),
        Prim::MinPycor => f64::from(topology.min_pycor),
        _ => f64::from(topology.max_pycor),
    }
}

impl Machine<'_> {
    /// The commands of `carefully`'s first block, counted as open while they run.
    fn careful_block(&mut self, block: &[Stmt], env: Env) -> Exec {
        self.careful += 1;
        let ran = self.aside(|m| m.exec_block(block, env));
        self.careful -= 1;
        ran
    }

    /// `run` once its first input is worked out: text, given alone, runs as commands with
    /// copies of the locals in `scope` ([`Machine::run_text`]); an anonymous command runs
    /// with the other `more` inputs, which `rest` works out in turn (by their place after the
    /// first); anything else is the error `run` gives, in NetLogo 7.0.4's words (recorded,
    /// `tests/run_text.rs`). The tree and compiled code (`closure.rs`) both run `run` through
    /// here.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_value(
        &mut self,
        prim: Prim,
        first: Value,
        more: usize,
        mut rest: impl FnMut(&mut Self, usize) -> Result<Value>,
        scope: &[(Arc<str>, Slot)],
        own: Option<u16>,
        env: Env,
    ) -> Exec {
        let closure = match first {
            Value::String(text) if more == 0 => return self.run_text(&text, scope, own, env),
            Value::String(_) => return Err(further_inputs("run")),
            Value::Anonymous(c) => c,
            other => {
                return Err(self.type_error(prim, "a string or anonymous command", &other));
            }
        };
        let mut inputs = Vec::with_capacity(more);
        for i in 0..more {
            inputs.push(rest(self, i)?);
        }
        self.run_closure(&closure, &inputs, env)
    }

    /// `runresult` once its first input is worked out, as [`Machine::run_value`]: text runs
    /// as a reporter ([`Machine::report_text`]), an anonymous reporter with the other inputs.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_result_value(
        &mut self,
        prim: Prim,
        first: Value,
        more: usize,
        mut rest: impl FnMut(&mut Self, usize) -> Result<Value>,
        scope: &[(Arc<str>, Slot)],
        own: Option<u16>,
        env: Env,
    ) -> Result<Value> {
        let closure = match first {
            Value::String(text) if more == 0 => return self.report_text(&text, scope, own, env),
            Value::String(_) => return Err(further_inputs("runresult")),
            Value::Anonymous(c) => c,
            other => {
                return Err(self.type_error(prim, "a string or anonymous reporter", &other));
            }
        };
        let mut inputs = Vec::with_capacity(more);
        for i in 0..more {
            inputs.push(rest(self, i)?);
        }
        self.report_closure(&closure, &inputs, env)
    }

    pub(crate) fn exec_control(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        match prim {
            Prim::If => {
                if self.bool_arg(prim, args, 0, env)? {
                    return self.exec_block(commands(args, 1)?, env);
                }
            }
            Prim::IfElse => return self.if_else(prim, args, env),
            Prim::Repeat => return self.repeat(prim, args, env),
            Prim::While => return self.while_loop(prim, args, env),
            Prim::Loop => return self.loop_forever(args, env),
            Prim::Stop => return Ok(Flow::Stop),
            Prim::StopLambda => return self.stop_in_lambda(),
            Prim::CheckAgent(who) => crate::eval::refuse_agent_running(env.agent, who)?,
            Prim::Every => return self.every(prim, args, env),
            Prim::Report => return Ok(Flow::Report(self.arg(args, 0, env)?)),
            Prim::Ask => {
                let target = self.arg(args, 0, env)?;
                self.ask(prim, target, commands(args, 1)?, env)?;
            }
            Prim::AskConcurrent => {
                let target = self.arg(args, 0, env)?;
                self.ask_concurrent(
                    prim,
                    target,
                    commands(args, 1)?,
                    super::concurrent::Own::of(args),
                    env,
                )?;
            }
            Prim::Carefully => {
                match block_stop(self.careful_block(commands(args, 0)?, env), args.len() > 2) {
                    // A Java exception (`precision`'s ArithmeticException) is no NetLogo error:
                    // `carefully` doesn't catch it, and it ends the command.
                    Err(Error::Runtime(message)) if !message.starts_with("java.") => {
                        self.caught.push(*message);
                        let handled = self.exec_block(commands(args, 1)?, env);
                        self.caught.pop();
                        return handled;
                    }
                    other => return other,
                }
            }
            Prim::Foreach => return self.foreach(prim, args, env),
            Prim::Run => {
                let (args, scope) = split_scope(args);
                let first = self.arg(args, 0, env)?;
                let more = args.len().saturating_sub(1);
                let rest = |m: &mut Self, i: usize| m.arg(args, i + 1, env);
                return self.run_value(prim, first, more, rest, scope, None, env);
            }
            Prim::ErrorCommand => {
                let v = self.arg(args, 0, env)?;
                return Err(Error::runtime(dump(self.world, &v, false)));
            }
            Prim::WithLocalRandomness => return self.with_local_randomness(args, env),
            Prim::WithoutInterruption => {
                let block = commands(args, 0)?;
                return block_stop(
                    self.aside(|m| m.exclusively(|m| m.exec_block(block, env))),
                    args.len() > 1,
                );
            }
            _ => unreachable!("{prim:?} is not a control command"),
        }
        Ok(Flow::Next)
    }

    fn if_else(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        // `ifelse c1 [a] [b]`, or `(ifelse c1 [a] c2 [b] ... [else])`.
        let mut i = 0;
        while i + 1 < args.len() {
            if self.bool_arg(prim, args, i, env)? {
                return self.exec_block(commands(args, i + 1)?, env);
            }
            i += 2;
        }
        if i < args.len() {
            return self.exec_block(commands(args, i)?, env);
        }
        Ok(Flow::Next)
    }

    fn repeat(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let n = self.number_arg(prim, args, 0, env)?;
        let block = commands(args, 1)?;
        // The count's integer part, as NetLogo takes it.
        let mut left = n.trunc();
        while left > 0.0 {
            // A halt is seen in each turn, so a body with nothing in it still halts.
            if self.io.halted() {
                return Err(Error::Halted);
            }
            self.frame_turn();
            match self.exec_block(block, env)? {
                Flow::Next => {}
                other => return Ok(other),
            }
            left -= 1.0;
        }
        Ok(Flow::Next)
    }

    fn while_loop(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let condition = reporter(args, 0)?;
        let block = commands(args, 1)?;
        loop {
            if self.io.halted() {
                return Err(Error::Halted);
            }
            self.frame_turn();
            let c = self.eval(condition, env)?;
            if !self.bool_of(prim, &c)? {
                break;
            }
            match self.exec_block(block, env)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn loop_forever(&mut self, args: &[Node], env: Env) -> Exec {
        let block = commands(args, 0)?;
        loop {
            if self.io.halted() {
                return Err(Error::Halted);
            }
            self.frame_turn();
            match self.exec_block(block, env)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
    }

    /// NetLogo's dictionary, `every`; the context is as `Io::every_due` says.
    fn every(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        // The place of the written `every`, which compiled code passes on (its own
        // copy of the statement is somewhere else).
        let site = self.io.every_site.take().unwrap_or(args.as_ptr() as usize);
        let seconds = self.number_arg(prim, args, 0, env)?;
        let block = commands(args, 1)?;
        if self.io.every_due(site, seconds) {
            return self.exec_block(block, env);
        }
        Ok(Flow::Next)
    }

    fn foreach(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let (lists, closure) = args.split_at(args.len().saturating_sub(1));
        let closure = self.closure_arg(prim, closure, 0, env)?;
        let mut items = Vec::with_capacity(lists.len());
        for i in 0..lists.len() {
            items.push(self.list_arg(prim, lists, i, env)?);
        }
        self.foreach_items(&items, &closure, env)
    }

    fn with_local_randomness(&mut self, args: &[Node], env: Env) -> Exec {
        // The commands draw from a copy of the model's generator, which is left as it was. As
        // in NetLogo, a block inside another starts from a copy of the model's generator too,
        // not from where the enclosing block's draws have taken it; when it ends, the
        // enclosing block goes on from where it was.
        let block = commands(args, 0)?;
        // In a plot's code too the copy is of the model's generator, not of the plots' (NetLogo
        // 7.0.4, measured: `tests/measured.rs` in the native bridge).
        let plotting = std::mem::replace(&mut self.io.plotting, false);
        if plotting {
            self.world.swap_generators();
        }
        let saved = self.world.rng().clone();
        let outermost = self.io.local_randomness == 0;
        if outermost {
            self.io.local_main = Some(saved.clone());
        } else if let Some(main) = &self.io.local_main {
            let main = main.clone();
            self.world.rng().put_back(main);
        }
        self.io.local_randomness += 1;
        let result = self.aside(|m| m.exec_block(block, env));
        self.io.local_randomness -= 1;
        if outermost {
            self.io.local_main = None;
        }
        self.world.rng().put_back(saved);
        if plotting {
            self.world.swap_generators();
        }
        self.io.plotting = plotting;
        block_stop(result, args.len() > 1)
    }

    /// `foreach` once its lists are worked out: `f` run with the lists' items at each place in
    /// turn, until it ends with `stop` or `report`, which end the `foreach` too.
    pub(crate) fn foreach_items(
        &mut self,
        items: &[crate::value::List],
        f: &crate::value::Closure,
        env: Env,
    ) -> Exec {
        let len = foreach_length(items)?;
        let mut inputs = Vec::with_capacity(items.len());
        for i in 0..len {
            self.frame_turn();
            inputs.clear();
            inputs.extend(items.iter().map(|l| l[i].clone()));
            match self.run_closure(f, &inputs, env)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    /// Ends the perspective when its subject has died: the perspective stays ended, even when a
    /// link between the same turtles is made again.
    pub(crate) fn end_perspective_if_dead(&mut self) {
        if self
            .io
            .perspective
            .subject()
            .is_some_and(|a| !self.world.agent_alive(a))
        {
            self.io.perspective = Perspective::Observe;
        }
    }

    pub(crate) fn exec_world(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        match prim {
            // The events and interrupts of `logos-time.nls` are in its globals (`prims::time`).
            // `clear-all`, `clear-turtles` and a `resize-world` that changes the world end the
            // perspective, whatever its subject is.
            Prim::ClearAll => {
                self.world.clear_all();
                self.io.perspective = Perspective::Observe;
                self.io.output.clear();
                if let Some(area) = &mut self.io.area {
                    area.clear();
                }
                self.io.schedule.clear();
                // The `time` extension's events go, as its own `clear-all` does.
                self.io.events.clear();
                // The `landscape` extension's water between steps goes with the patches' own.
                if let Some(landscape) = &mut self.io.landscape {
                    landscape.cleared();
                }
                #[cfg(feature = "llm-and-publishing")]
                self.io.llm_cleared(true);
                for p in &mut self.io.plots {
                    p.clear();
                }
            }
            Prim::ClearOutput => {
                if let Some(area) = &mut self.io.area {
                    area.clear();
                }
            }
            Prim::ClearGlobals => {
                self.world.clear_globals();
                self.io.schedule.clear();
            }
            Prim::ClearTurtles => {
                self.world.clear_turtles();
                self.io.perspective = Perspective::Observe;
                self.io.schedule.drop_turtles();
                #[cfg(feature = "llm-and-publishing")]
                self.io.llm_cleared(false);
            }
            Prim::ClearPatches => self.world.clear_patches(),
            Prim::ClearLinks => {
                self.world.clear_links();
                self.end_perspective_if_dead();
            }
            Prim::ClearTicks => self.world.clear_ticks(),
            // `reset-ticks` sets up every plot, then updates every plot; `tick` updates them
            // (NetLogo's dictionary).
            Prim::ResetTicks => {
                self.world.reset_ticks();
                self.run_plots(true)?;
                self.run_plots(false)?;
            }
            Prim::Tick => {
                self.world
                    .tick_advance(1.0)
                    .map_err(|_| ticks_not_started())?;
                if !self.io.tick_skips_plots {
                    self.run_plots(false)?;
                }
            }
            Prim::SetupPlots => self.run_plots(true)?,
            Prim::UpdatePlots => self.run_plots(false)?,
            Prim::TickAdvance => {
                let n = self.number_arg(prim, args, 0, env)?;
                if n < 0.0 {
                    return Err(Error::runtime(
                        "Cannot advance the tick counter by a negative amount.",
                    ));
                }
                self.world
                    .tick_advance(n)
                    .map_err(|_| ticks_not_started())?;
            }
            Prim::RandomSeed => {
                let n = self.number_arg(prim, args, 0, env)?;
                let seed = random::seed(n)?;
                // The model's own code starts the plots' generator again too. In a plot's code
                // and in `with-local-randomness` only the generator in use there starts again
                // (NetLogo 7.0.4, measured: `tests/measured.rs` in the native bridge).
                if self.io.plotting || self.io.local_randomness > 0 {
                    self.world.rng().set_seed(seed);
                } else {
                    self.world.seed(seed);
                }
            }
            Prim::SetDefaultShape => {
                let breed = self.arg(args, 0, env)?;
                let shape = self.string_arg(prim, args, 1, env)?;
                let id = match breed {
                    Value::AgentSet(AgentSet::Turtles) => BreedId::TURTLES,
                    Value::AgentSet(AgentSet::Links) => BreedId::LINKS,
                    Value::AgentSet(AgentSet::TurtleBreed(b) | AgentSet::LinkBreed(b)) => b,
                    other => return Err(self.type_error(prim, "a breed", &other)),
                };
                self.world.set_default_shape(id, &shape);
            }
            Prim::Ignore | Prim::Display => {
                for a in args {
                    if !matches!(a, Node::Commands(_) | Node::Reporter(_)) {
                        self.eval(a, env)?;
                    }
                }
                if prim == Prim::Display {
                    self.hubnet_display();
                    self.at_display();
                }
            }
            Prim::Print
            | Prim::Show
            | Prim::Type
            | Prim::Write
            | Prim::OutputPrint
            | Prim::OutputShow
            | Prim::OutputType
            | Prim::OutputWrite => {
                let v = self.arg(args, 0, env)?;
                let readable = matches!(
                    prim,
                    Prim::Show | Prim::Write | Prim::OutputShow | Prim::OutputWrite
                );
                let mut text = String::new();
                if matches!(prim, Prim::Show | Prim::OutputShow) {
                    text.push_str(&self.speaker(env.agent));
                    text.push_str(": ");
                }
                // `write` is "prepended with a space" (the NetLogo Dictionary; NetLogo 7.0.4's
                // output area, `tests/world_files.rs` in the native bridge), as `file-write` is.
                if matches!(prim, Prim::Write | Prim::OutputWrite) {
                    text.push(' ');
                }
                text.push_str(&dump(self.world, &v, readable));
                if let Some(e) = super::data::stack_overflow() {
                    return Err(e);
                }
                if matches!(
                    prim,
                    Prim::Print | Prim::Show | Prim::OutputPrint | Prim::OutputShow
                ) {
                    text.push('\n');
                }
                let output_area = matches!(
                    prim,
                    Prim::OutputPrint | Prim::OutputShow | Prim::OutputType | Prim::OutputWrite
                );
                self.io.print(&text, output_area);
            }
            Prim::Wait => {
                let seconds = self.number_arg(prim, args, 0, env)?;
                self.io.wait(seconds)?;
            }
            Prim::Watch | Prim::Follow | Prim::Ride => {
                let agent = match self.arg(args, 0, env)? {
                    Value::Turtle(w) => Agent::Turtle(w),
                    Value::Patch(p) if prim == Prim::Watch => Agent::Patch(p),
                    Value::Link(k) if prim == Prim::Watch => Agent::Link(k),
                    other => {
                        let what = if prim == Prim::Watch {
                            "an agent"
                        } else {
                            "a turtle"
                        };
                        return Err(self.type_error(prim, what, &other));
                    }
                };
                self.io.perspective = match prim {
                    Prim::Watch => Perspective::Watch(agent),
                    Prim::Follow => Perspective::Follow(agent),
                    _ => Perspective::Ride(agent),
                };
            }
            Prim::WatchMe | Prim::FollowMe | Prim::RideMe => {
                let agent = env.agent;
                self.io.perspective = match prim {
                    Prim::WatchMe => Perspective::Watch(agent),
                    Prim::FollowMe => Perspective::Follow(agent),
                    _ => Perspective::Ride(agent),
                };
            }
            Prim::ResetPerspective => self.io.perspective = Perspective::Observe,
            Prim::ResetTimer => self.io.timer_start = Some(self.io.now()),
            Prim::ResizeWorld => {
                // Each bound toward zero, as the NetLogo Dictionary says.
                let mut b = [0i32; 4];
                for (i, slot) in b.iter_mut().enumerate() {
                    *slot = self.number_arg(prim, args, i, env)?.trunc() as i32;
                }
                if b[0] > 0 || b[1] < 0 || b[2] > 0 || b[3] < 0 {
                    return Err(Error::runtime(
                        "You must include the point (0, 0) in the world.",
                    ));
                }
                let before = *self.world.topology();
                self.world.resize(b[0], b[1], b[2], b[3]);
                if *self.world.topology() != before {
                    self.io.schedule.drop_turtles();
                    self.io.perspective = Perspective::Observe;
                }
            }
            Prim::UserMessage => {
                let v = self.arg(args, 0, env)?;
                let text = dump(self.world, &v, false);
                if self.io.user_dialog.is_some() {
                    self.ask_user(prim, UserRequest::Message(text))?;
                } else {
                    self.io.print(&format!("{text}\n"), false);
                }
            }
            Prim::SetTopology => {
                // The edges wrap or not from now on; agents and patches stay where they are.
                let wrap_x = self.bool_arg(prim, args, 0, env)?;
                let wrap_y = self.bool_arg(prim, args, 1, env)?;
                self.world.set_wrapping(wrap_x, wrap_y);
            }
            Prim::SetPatchSize => {
                let size = self.number_arg(prim, args, 0, env)?;
                if size <= 0.0 {
                    return Err(Error::runtime("Patch size must be greater than zero."));
                }
                self.world.set_patch_size(size);
            }
            Prim::Stamp | Prim::StampErase => {
                if let Agent::Patch(_) = env.agent {
                    return Err(Error::runtime("this code can't be run by a patch"));
                }
                self.world.stamp(env.agent, prim == Prim::StampErase)?;
            }
            Prim::ClearDrawing => self.world.draw(DrawEvent::Clear),
            Prim::ExportView => {
                let name = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&name);
                let perspective = self.io.perspective;
                let Some(exporter) = self.io.view_exporter.as_mut() else {
                    return Err(Error::runtime(
                        "EXPORT-VIEW needs a view, and the native engine draws one only in the \
                         Logos app, logos serve and logos mcp.",
                    ));
                };
                if let Err(text) = (exporter.0)(self.world, perspective, &path) {
                    // A file that can't be written is said as NetLogo says it.
                    return Err(
                        match std::fs::OpenOptions::new()
                            .write(true)
                            .create(true)
                            .truncate(false)
                            .open(&path)
                        {
                            Err(e) => super::world_file::export_error("export-view", &path, &e),
                            Ok(_) => Error::runtime(text),
                        },
                    );
                }
            }
            // As NetLogo without its window says (recorded): the engine has no interface to
            // draw.
            Prim::ExportInterface => {
                self.string_arg(prim, args, 0, env)?;
                return Err(Error::runtime(
                    "export-interface can only be used in the GUI",
                ));
            }
            Prim::SetCurrentPlot => {
                let name = self.string_arg(prim, args, 0, env)?;
                let i = self
                    .io
                    .plots
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(&name))
                    .ok_or_else(|| Error::runtime(format!("no such plot: \"{name}\"")))?;
                self.io.current_plot = Some(i);
            }
            _ => unreachable!("{prim:?} is not a world command"),
        }
        Ok(Flow::Next)
    }

    /// The agent as `show` names it.
    pub(super) fn speaker(&self, agent: Agent) -> String {
        match agent {
            Agent::Observer => "observer".into(),
            Agent::Turtle(w) => dump(self.world, &Value::Turtle(w), true),
            Agent::Patch(p) => dump(self.world, &Value::Patch(p), true),
            Agent::Link(k) => dump(self.world, &Value::Link(k), true),
        }
    }

    pub(crate) fn eval_control(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let topology = *self.world.topology();
        Ok(match prim {
            // `if` and `ifelse` give a value in a call written out (`closure/calls.rs`).
            Prim::IfElseValue | Prim::IfElse | Prim::If => {
                let mut i = 0;
                while i + 1 < args.len() {
                    if self.bool_arg(prim, args, i, env)? {
                        return self.eval(reporter(args, i + 1)?, env);
                    }
                    i += 2;
                }
                if i < args.len() {
                    return self.eval(reporter(args, i)?, env);
                }
                return Err(Error::runtime(
                    "IFELSE-VALUE found no true conditions and no else branch.",
                ));
            }
            Prim::RunResult => {
                let (args, scope) = split_scope(args);
                let first = self.arg(args, 0, env)?;
                let more = args.len().saturating_sub(1);
                let rest = |m: &mut Self, i: usize| m.arg(args, i + 1, env);
                return self.run_result_value(prim, first, more, rest, scope, None, env);
            }
            // The text compiled as the observer's commands with the model's declarations, as
            // NetLogo checks it (recorded): "" or the first error's message.
            Prim::CheckSyntax => {
                let text = self.string_arg(prim, args, 0, env)?;
                match self.compile_text(&text, false, &[]) {
                    Ok(_) => Value::string(""),
                    Err(Error::Runtime(message)) => Value::string(&message),
                    Err(e) => return Err(e),
                }
            }
            Prim::ErrorMessage => match self.caught.last() {
                Some(m) => Value::string(m),
                None => {
                    return Err(Error::runtime(
                        "ERROR-MESSAGE can only be used in the second block of CAREFULLY.",
                    ));
                }
            },
            Prim::Ticks => Value::Number(self.world.ticks().ok_or_else(ticks_not_started)?),
            Prim::Timer => Value::Number(self.io.timer_start.map_or(0.0, |t| {
                self.io.now().saturating_duration_since(t).as_secs_f64()
            })),
            Prim::BehaviorspaceRunNumber => {
                Value::Number(self.io.behaviorspace.as_ref().map_or(0.0, |b| b.0 as f64))
            }
            Prim::BehaviorspaceExperimentName => {
                Value::string(self.io.behaviorspace.as_ref().map_or("", |b| b.1.as_str()))
            }
            // The agent watched, followed or ridden; nobody when there is none or it died.
            Prim::Subject => match self.io.perspective.subject() {
                Some(a) if self.world.agent_alive(a) => match a {
                    Agent::Turtle(w) => Value::Turtle(w),
                    Agent::Patch(p) => Value::Patch(p),
                    Agent::Link(k) => Value::Link(k),
                    Agent::Observer => Value::Nobody,
                },
                _ => Value::Nobody,
            },
            Prim::PatchSize => Value::Number(self.world.patch_size()),
            // The NetLogo Dictionary's form: "01:19:36.685 PM 19-Sep-2002", local time.
            Prim::DateAndTime => Value::string(
                &crate::platform::local_now()
                    .format("%I:%M:%S%.3f %p %d-%b-%Y")
                    .to_string(),
            ),
            Prim::NewSeed => Value::Number(f64::from(new_seed())),
            Prim::UserInput | Prim::UserYesOrNo => {
                let v = self.arg(args, 0, env)?;
                let text = dump(self.world, &v, false);
                if prim == Prim::UserInput {
                    match self.ask_user(prim, UserRequest::Input(text))? {
                        UserAnswer::Text(t) => Value::string(&t),
                        other => return Err(odd_answer(prim, &other)),
                    }
                } else {
                    match self.ask_user(prim, UserRequest::YesOrNo(text))? {
                        UserAnswer::YesOrNo(b) => Value::Boolean(b),
                        other => return Err(odd_answer(prim, &other)),
                    }
                }
            }
            Prim::UserOneOf => {
                let v = self.arg(args, 0, env)?;
                let text = dump(self.world, &v, false);
                let items = self.list_arg(prim, args, 1, env)?;
                if items.is_empty() {
                    return Err(Error::runtime(format!(
                        "{} needs a list of at least one choice.",
                        prim.name().to_uppercase()
                    )));
                }
                let choices = items.iter().map(|i| dump(self.world, i, false)).collect();
                match self.ask_user(prim, UserRequest::OneOf(text, choices))? {
                    UserAnswer::Choice(i) if i < items.len() => items[i].clone(),
                    other => return Err(odd_answer(prim, &other)),
                }
            }
            Prim::UserFile | Prim::UserNewFile | Prim::UserDirectory => {
                let request = match prim {
                    Prim::UserFile => UserRequest::File,
                    Prim::UserNewFile => UserRequest::NewFile,
                    _ => UserRequest::Directory,
                };
                // A path, or false when the user cancels (the NetLogo Dictionary).
                match self.ask_user(prim, request)? {
                    UserAnswer::Path(Some(p)) => Value::string(&p),
                    UserAnswer::Path(None) => Value::Boolean(false),
                    other => return Err(odd_answer(prim, &other)),
                }
            }
            Prim::HomeDirectory => Value::string(
                &std::env::var("USERPROFILE")
                    .or_else(|_| std::env::var("HOME"))
                    .unwrap_or_default(),
            ),
            Prim::Shapes => self.io.shapes.list(),
            Prim::LinkShapes => self.io.link_shapes.list(),
            Prim::WorldWidth
            | Prim::WorldHeight
            | Prim::MinPxcor
            | Prim::MaxPxcor
            | Prim::MinPycor
            | Prim::MaxPycor => Value::Number(world_bound(prim, &topology)),
            Prim::NetLogoWeb => Value::Boolean(false),
            Prim::NetLogoVersion => Value::string("7.0.4"),
            // The host's view, read through the journal that lets a run be replayed exactly
            // (`crate::mouse`); without a view, NetLogo's workspace without one reports false,
            // false, 0 and 0.
            Prim::MouseDown | Prim::MouseInside | Prim::MouseXcor | Prim::MouseYcor => {
                let (m, _) = self.io.mouse.read();
                match prim {
                    Prim::MouseDown => Value::Boolean(m.down),
                    Prim::MouseInside => Value::Boolean(m.inside),
                    Prim::MouseXcor => Value::Number(m.x),
                    _ => Value::Number(m.y),
                }
            }
            Prim::PlotXMin | Prim::PlotXMax | Prim::PlotYMin | Prim::PlotYMax | Prim::PlotName => {
                let plot = self.current_plot()?;
                match prim {
                    Prim::PlotXMin => Value::Number(plot.x_min),
                    Prim::PlotXMax => Value::Number(plot.x_max),
                    Prim::PlotYMin => Value::Number(plot.y_min),
                    Prim::PlotYMax => Value::Number(plot.y_max),
                    _ => Value::string(&plot.name),
                }
            }
            _ => unreachable!("{prim:?} is not a control reporter"),
        })
    }
}

pub(crate) fn ticks_not_started() -> Error {
    Error::runtime("The tick counter has not been started yet. Use RESET-TICKS.")
}

/// `new-seed`: a seed from the clock in milliseconds, in the generator's range of seeds, never
/// the same twice in a row in this process; it draws nothing from the model's generator (the
/// NetLogo Dictionary).
fn new_seed() -> i32 {
    use std::sync::atomic::{AtomicI64, Ordering};
    static LAST: AtomicI64 = AtomicI64::new(i64::MIN);
    let millis = (crate::platform::unix_nanos() / 1_000_000) as i64;
    let mut seed = millis as i32;
    loop {
        let last = LAST.load(Ordering::SeqCst);
        if i64::from(seed) == last {
            seed = seed.wrapping_add(1);
        }
        if LAST
            .compare_exchange(last, i64::from(seed), Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            return seed;
        }
    }
}

/// An answer of the wrong kind from the host, for a question it was asked.
fn odd_answer(prim: Prim, answer: &UserAnswer) -> Error {
    Error::runtime(format!(
        "{} got an answer it can't use: {answer:?}",
        prim.name().to_uppercase()
    ))
}

impl Machine<'_> {
    /// Asks the user through the host and waits; `Halt` halts the code. Without a host (the
    /// command line, MCP, experiments) the question can't be asked: an error that says so.
    pub(super) fn ask_user(&mut self, prim: Prim, request: UserRequest) -> Result<UserAnswer> {
        let Some(dialog) = self.io.user_dialog.as_mut() else {
            return Err(Error::runtime(format!(
                "{} asks the user a question, which needs the Logos app; this run has no window \
                 to ask in.",
                prim.name().to_uppercase()
            )));
        };
        match (dialog.0)(request) {
            UserAnswer::Halt => Err(Error::Halted),
            answer => Ok(answer),
        }
    }
}
