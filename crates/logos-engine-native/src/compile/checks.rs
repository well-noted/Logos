//! NetLogo's checks while it compiles: the types of a primitive's inputs, and which agents
//! can run a primitive and its blocks (its `AgentTypeChecker`), with the errors they raise
//! and where.

use super::*;

impl Lower<'_> {
    /// The first error of the types of the inputs of a primitive in the code, as NetLogo's parser
    /// finds it, and where.
    pub(super) fn first_type_error(&self, order: &ParseOrder) -> Option<(usize, SyntaxError)> {
        for (rank, node, slots) in &order.checks {
            let parts = parts(node);
            let (head, args): (SyntaxToken, Vec<SyntaxNode>) = match parts.first() {
                Some(SyntaxElement::Token(t)) => (
                    t.clone(),
                    parts[1..]
                        .iter()
                        .filter_map(|e| e.as_node().cloned())
                        .collect(),
                ),
                Some(SyntaxElement::Node(left)) => {
                    let Some(SyntaxElement::Token(t)) = parts.get(1) else {
                        continue;
                    };
                    let mut args = vec![left.clone()];
                    args.extend(parts[2..].iter().filter_map(|e| e.as_node().cloned()));
                    (t.clone(), args)
                }
                None => continue,
            };
            let Ok(Target::Primitive(name)) = self.target(&head) else {
                continue;
            };
            if let Err(CompileError::Invalid(message)) = self.type_check(&name, &head, &args) {
                let start = token_start(&head);
                // At the input that is refused, when NetLogo has taken it.
                let rank = self
                    .type_arg
                    .take()
                    .and_then(|i| slots.get(i).copied())
                    .unwrap_or(*rank);
                return Some((
                    rank,
                    SyntaxError {
                        span: start..start + head.text().len(),
                        message,
                    },
                ));
            }
        }
        None
    }

    /// The types of the inputs of a primitive, as NetLogo names them.
    pub(super) fn input_types(&self, key: &str) -> Vec<String> {
        self.scope
            .language
            .agent_info
            .get(key)
            .map(|i| i.inputs.clone())
            .unwrap_or_default()
    }

    /// NetLogo's check that a primitive can be run by the agents that run the code around it
    /// (`AgentTypeChecker`, at compile time, also for code that never runs): it takes away who
    /// the primitive is not for, and when no one is left the code is refused. The primitives
    /// after it are checked against who is left.
    pub(super) fn narrow(&mut self, key: &str, head: &SyntaxToken) -> Result<()> {
        let Some(info) = self.scope.language.agent_info.get(key) else {
            return Ok(());
        };
        let allowed = agent_mask(&info.class);
        let left = self.ctx & allowed;
        // The narrowing is kept for all code, as it says who a block is for; the refusals are
        // raised for code typed or observed and for a model's own code (plot code is not held
        // to them).
        if left == 0 {
            if !self.strict() {
                return Ok(());
            }
            // NetLogo checks contexts after it has parsed everything, so the errors of names
            // and types in the code after this come first: the first of these is kept until the
            // whole code has been lowered.
            if self.ctx_error.is_none() {
                let name = head.text().to_ascii_uppercase();
                let now = agent_names(self.ctx);
                let article = if now.starts_with('o') { "an" } else { "a" };
                self.ctx_error = Some((
                    token_span(head),
                    format!(
                        "You can't use {name} in {article} {now} context, because {name} is {}-only.",
                        agent_names(allowed)
                    ),
                ));
            }
            return Ok(());
        }
        self.ctx = left;
        Ok(())
    }

    /// NetLogo's check of the types of a primitive's inputs when it compiles, for an input that
    /// is a literal or a primitive reporting a number, text, TRUE/FALSE or a list, where the
    /// primitive takes none of those: "OF expected this input to be an agent or agentset, but got
    /// a list instead". It is a compile error, so also in code that never runs.
    pub(super) fn type_check(
        &self,
        key: &str,
        head: &SyntaxToken,
        args: &[SyntaxNode],
    ) -> Result<()> {
        if !self.strict() && !self.scope.snippet {
            return Ok(());
        }
        // The inputs of the extensions only Logos has are checked as they say when they run
        // (`landscape:set-outlets turtles`).
        // `turtle-set patch 0 0` compiles, and says so when it runs.
        if matches!(key, "turtle-set" | "patch-set" | "link-set") {
            return Ok(());
        }
        if ["landscape:", "multiplex:", "llm:"]
            .iter()
            .any(|ext| key.starts_with(ext))
        {
            return Ok(());
        }
        const KNOWN: [&str; 13] = [
            "number",
            "TRUE/FALSE",
            "string",
            "list",
            "agent",
            "agentset",
            "turtle",
            "patch",
            "link",
            "turtle agentset",
            "patch agentset",
            "link agentset",
            "NOBODY",
        ];
        let Some(info) = self.scope.language.agent_info.get(key) else {
            return Ok(());
        };
        for (at, (arg, expected)) in args.iter().zip(&info.inputs).enumerate() {
            let expected = expected.trim_end_matches(" (optional)");
            // An anonymous procedure of the other kind: `map [ [] -> ] ...`.
            let other = match (expected, arg.kind()) {
                ("anonymous reporter", ANON_COMMAND) => {
                    Some(("an anonymous reporter", "an anonymous command"))
                }
                ("anonymous command", ANON_REPORTER) => {
                    Some(("an anonymous command", "an anonymous reporter"))
                }
                _ => None,
            };
            if let Some((want, got)) = other {
                self.type_arg.set(Some(at));
                return self.type_error_at(
                    arg,
                    format!(
                        "{} expected this input to be {want}, but got {got} instead",
                        head.text().to_ascii_uppercase(),
                    ),
                );
            }
            // A reporter block that is known to report one kind: `with [ 5 ]`, `with-max [ a > 3 ]`.
            if arg.kind() == REPORTER_BLOCK
                && matches!(expected, "number block" | "TRUE/FALSE block")
            {
                let Some(got) = arg.children().next().and_then(|e| self.static_kind(&e)) else {
                    continue;
                };
                if got == expected.trim_end_matches(" block") {
                    continue;
                }
                let phrase = match got {
                    "number" => "a number block",
                    "TRUE/FALSE" => "a TRUE/FALSE block",
                    _ => "a different kind of block",
                };
                self.type_arg.set(Some(at));
                return self.type_error_at(
                    arg,
                    format!(
                        "{} expected this input to be a {expected}, but got {phrase} instead",
                        head.text().to_ascii_uppercase(),
                    ),
                );
            }
            let Some(got) = self.static_kind(arg) else {
                continue;
            };
            let parts: Vec<&str> = expected.split(" or ").collect();
            // An agentset of one kind is an agentset, and a turtle, a patch or a link an agent.
            let accepted = |part: &&str| {
                *part == got
                    || (*part == "agentset" && got.ends_with(" agentset"))
                    || (*part == "agent" && matches!(got, "turtle" | "patch" | "link"))
            };
            if parts.iter().any(accepted) || !parts.iter().all(|p| KNOWN.contains(p)) {
                continue;
            }
            // `turtle 0`, `patch-ahead 1`, `link-with x` report an agent or NOBODY, so an input
            // that takes NOBODY takes them (NetLogo 7.0.4: `ls:ask 0 [ ... ] turtle 0` compiles).
            if parts.contains(&"NOBODY") && self.may_report_nobody(arg) {
                continue;
            }
            let article = |name: &str| {
                if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
                    "an"
                } else {
                    "a"
                }
            };
            self.type_arg.set(Some(at));
            return self.type_error_at(
                arg,
                format!(
                    "{} expected this input to be {} {expected}, but got {} {got} instead",
                    head.text().to_ascii_uppercase(),
                    article(expected),
                    article(got),
                ),
            );
        }
        Ok(())
    }

    /// A type error of an input: a model's own code says where it is (the input), as NetLogo
    /// does; typed code gets its place from the caller.
    pub(super) fn type_error_at<T>(&self, input: &SyntaxNode, message: String) -> Result<T> {
        if self.scope.model {
            at(node_span(input), message)
        } else {
            invalid(message)
        }
    }

    /// The kind of value an input is known to give before the code runs: a literal, or a
    /// primitive that reports one kind.
    /// Whether the input is a primitive that reports one agent or NOBODY (everything but
    /// `patch-here`, among those `static_kind` calls a turtle, a patch or a link).
    pub(super) fn may_report_nobody(&self, node: &SyntaxNode) -> bool {
        match node.kind() {
            PARENS => node
                .children()
                .next()
                .is_some_and(|n| self.may_report_nobody(&n)),
            REPORTER_APP => {
                let parts = parts(node);
                let head = match parts.first() {
                    Some(SyntaxElement::Token(t)) => t.clone(),
                    _ => return false,
                };
                matches!(self.target(&head), Ok(Target::Primitive(name)) if name != "patch-here")
                    && matches!(self.static_kind(node), Some("turtle" | "patch" | "link"))
            }
            _ => false,
        }
    }

    pub(super) fn static_kind(&self, node: &SyntaxNode) -> Option<&'static str> {
        match node.kind() {
            PARENS => self.static_kind(&node.children().next()?),
            LITERAL_LIST => Some("list"),
            LITERAL => {
                let t = parts(node).into_iter().find_map(|e| e.into_token())?;
                match self.token_value(&t).ok()? {
                    Value::Number(_) => Some("number"),
                    Value::String(_) => Some("string"),
                    Value::Boolean(_) => Some("TRUE/FALSE"),
                    _ => None,
                }
            }
            REPORTER_APP => {
                let parts = parts(node);
                let head = match parts.first()? {
                    SyntaxElement::Token(t) => t.clone(),
                    SyntaxElement::Node(_) => match parts.get(1)? {
                        SyntaxElement::Token(t) => t.clone(),
                        _ => return None,
                    },
                };
                let name = match self.target(&head) {
                    Ok(Target::Primitive(name)) => name,
                    // `pi`, `white`, `true`: constants.
                    Ok(Target::Constant) => {
                        return match self.token_value(&head).ok()? {
                            Value::Number(_) => Some("number"),
                            Value::Boolean(_) => Some("TRUE/FALSE"),
                            _ => None,
                        };
                    }
                    // The variables every turtle or patch has, whose kind is fixed.
                    Ok(Target::AgentVariable { name, .. }) => {
                        return match name.as_str() {
                            "WHO" | "XCOR" | "YCOR" | "HEADING" | "SIZE" | "PXCOR" | "PYCOR" => {
                                Some("number")
                            }
                            "HIDDEN?" => Some("TRUE/FALSE"),
                            "SHAPE" => Some("string"),
                            _ => None,
                        };
                    }
                    _ => return None,
                };
                match self
                    .scope
                    .language
                    .agent_info
                    .get(&name)?
                    .returns
                    .as_deref()?
                {
                    "number" => Some("number"),
                    "TRUE/FALSE" => Some("TRUE/FALSE"),
                    "string" => Some("string"),
                    "list" => Some("list"),
                    "turtle" => Some("turtle"),
                    "patch" => Some("patch"),
                    "link" => Some("link"),
                    "turtle agentset" => Some("turtle agentset"),
                    "patch agentset" => Some("patch agentset"),
                    "link agentset" => Some("link agentset"),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Who runs the blocks of a primitive: who it says, or for `?` the agents its first input
    /// reports.
    pub(super) fn block_context(&self, key: &str, args: &[SyntaxNode]) -> Option<u8> {
        // An extension runs its blocks where it likes (LevelSpace's in another model).
        if key.contains(':') {
            return Some(ALL_AGENTS);
        }
        let info = self.scope.language.agent_info.get(key)?;
        match info.block.as_deref()? {
            "?" => Some(args.first().map_or(ANY_AGENT, |a| self.reported_agents(a))),
            who => Some(agent_mask(who)),
        }
    }

    /// NetLogo refuses to run the reporter of an `of` for an agent it isn't for, before anything
    /// in it runs ("this code can't be run by a patch, only by a turtle"): who it is for is
    /// what the primitives and variables in it leave of those the target can be. A target that
    /// may be one it isn't for is wrapped to check ([`Prim::ForAgents`]); one of a kind that is
    /// right, or an `of` of one variable alone (which says it its own way), is not. (The
    /// commands of an `ask` are refused statement by statement: [`Lower::statements`].)
    pub(super) fn guard_target(
        &mut self,
        p: Prim,
        args: &[SyntaxNode],
        block: Option<u8>,
        mut nodes: Box<[Node]>,
    ) -> Box<[Node]> {
        let classes = std::mem::take(&mut self.arg_blocks);
        let (block_at, target_at) = match p {
            Prim::Of => (0, 1),
            _ => return nodes,
        };
        let (Some(Some(class)), Some(target)) =
            (classes.get(block_at).copied(), args.get(target_at))
        else {
            return nodes;
        };
        if class == ANY_AGENT || nodes.len() <= target_at {
            return nodes;
        }
        let kinds = self.reported_kinds(target, true);
        let alone = matches!(&nodes[0], Node::Reporter(inner) if matches!(**inner, Node::Var(_)));
        let wrap = !alone && block == Some(ANY_AGENT) && kinds & !class != 0;
        if wrap {
            let inner = std::mem::replace(&mut nodes[target_at], Node::Const(Value::Nobody));
            nodes[target_at] = Node::Prim(Prim::ForAgents(class), vec![inner].into());
        }
        nodes
    }

    /// The agents an expression reports, as NetLogo's checker reads them off its type: those of
    /// an agentset of one kind, those of its first input for a primitive that reports an agent or
    /// an agentset (`with`, `min-one-of`), and any agent for anything else.
    pub(super) fn reported_agents(&self, node: &SyntaxNode) -> u8 {
        self.reported_kinds(node, false)
    }

    /// [`Lower::reported_agents`]; with `exact`, an agent reported by a primitive that says its
    /// kind (`turtle 0`, `end1`) is of that kind: for which targets need a runtime check of the
    /// block they are given.
    pub(super) fn reported_kinds(&self, node: &SyntaxNode, exact: bool) -> u8 {
        match node.kind() {
            PARENS => node
                .children()
                .next()
                .map_or(ANY_AGENT, |inner| self.reported_kinds(&inner, exact)),
            REPORTER_APP => {
                let parts = parts(node);
                let (head, first) = match parts.first() {
                    Some(SyntaxElement::Token(t)) => (
                        t.clone(),
                        parts[1..].iter().find_map(|e| e.as_node().cloned()),
                    ),
                    Some(SyntaxElement::Node(left)) => match parts.get(1) {
                        Some(SyntaxElement::Token(t)) => (t.clone(), Some(left.clone())),
                        _ => return ANY_AGENT,
                    },
                    None => return ANY_AGENT,
                };
                let Ok(Target::Primitive(name)) = self.target(&head) else {
                    return ANY_AGENT;
                };
                match self
                    .scope
                    .language
                    .agent_info
                    .get(&name)
                    .and_then(|i| i.returns.as_deref())
                {
                    Some("turtle agentset") => TURTLE,
                    Some("patch agentset") => PATCH,
                    Some("link agentset") => LINK,
                    Some("turtle") if exact => TURTLE,
                    Some("patch") if exact => PATCH,
                    Some("link") if exact => LINK,
                    Some("agent" | "agentset") => {
                        first.map_or(ANY_AGENT, |f| self.reported_kinds(&f, exact))
                    }
                    _ => ANY_AGENT,
                }
            }
            _ => ANY_AGENT,
        }
    }
}
