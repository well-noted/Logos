//! Edits to the Interface's widgets in the model file's XML: one [`WidgetOp`] per kind of change
//! the Interface editor makes (bounds, attributes, text, chooser choices, adding and deleting
//! widgets and plot pens), applied to the model's `Nlogox` by [`apply_widget_op`].

#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub(crate) enum WidgetOp {
    Bounds {
        index: usize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    Attr {
        index: usize,
        name: String,
        value: String,
    },
    Text {
        index: usize,
        text: String,
    },
    Add {
        kind: String,
        x: i32,
        y: i32,
        name: String,
    },
    Delete {
        index: usize,
    },
    World {
        index: usize,
        world: logos_nlogox::widgets::World,
    },
    Part {
        index: usize,
        part: String,
        text: String,
    },
    Choices {
        index: usize,
        choices: Vec<String>,
        current: usize,
    },
    /// Adds a pen to a plot (the plot editor).
    PenAdd {
        index: usize,
        name: String,
        color: i32,
    },
    PenDelete {
        index: usize,
        pen: usize,
    },
    PenAttr {
        index: usize,
        pen: usize,
        name: String,
        value: String,
    },
    Batch {
        ops: Vec<WidgetOp>,
    },
    /// Sets each slider's and chooser's label to its variable, as one step: NetLogo 7.0.4 names
    /// such a widget by its label.
    RepairLabels,
    /// The whole code section, as one step with other edits (search and replace).
    Code {
        text: String,
    },
    /// The whole Info text.
    Info {
        text: String,
    },
}

fn set_chooser_choices_xml(
    n: &mut logos_nlogox::Nlogox,
    index: usize,
    choices: &[String],
    current: usize,
) -> Result<(), logos_nlogox::WidgetEditError> {
    let path = n
        .widget_path(index)
        .ok_or(logos_nlogox::WidgetEditError::NoSuchWidget(index))?;
    let count = n
        .widgets()
        .get(index)
        .map(|w| w.elements().count())
        .unwrap_or(0);
    for i in (0..count).rev() {
        let mut child_path = path.clone();
        child_path.push(i);
        n.remove_element(&child_path)?;
    }
    for c in choices {
        let trimmed = c.trim();
        let (ty, val) =
            if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
                || trimmed.parse::<f64>().is_err() && trimmed != "true" && trimmed != "false"
            {
                let inner = trimmed
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .unwrap_or(trimmed);
                ("string", inner.to_string())
            } else if trimmed == "true" || trimmed == "false" {
                ("boolean", trimmed.to_string())
            } else {
                ("double", trimmed.to_string())
            };
        let escaped = logos_nlogox::text::encode_attribute(&val, b'"');
        let xml = format!("<choice type=\"{ty}\" value=\"{escaped}\"/>");
        n.insert_element(&path, None, &xml)?;
    }
    let cur = if choices.is_empty() {
        0
    } else {
        current.min(choices.len() - 1)
    };
    n.set_attribute(&path, "current", &cur.to_string())?;
    Ok(())
}

pub(crate) fn apply_widget_op(n: &mut logos_nlogox::Nlogox, op: WidgetOp) -> Result<(), String> {
    let r = match op {
        WidgetOp::Bounds {
            index,
            x,
            y,
            width,
            height,
        } => n.set_widget_bounds(index, x, y, width.max(10), height.max(10)),
        WidgetOp::Attr { index, name, value } => n.set_widget_attribute(index, &name, &value),
        WidgetOp::Text { index, text } => n.set_widget_text(index, &text),
        WidgetOp::Part { index, part, text } => n.set_widget_part(index, &part, &text),
        WidgetOp::Choices {
            index,
            choices,
            current,
        } => set_chooser_choices_xml(n, index, &choices, current),
        WidgetOp::Add { kind, x, y, name } => {
            let xml = logos_nlogox::widgets::new_widget_xml(&kind, x, y, &name)
                .ok_or_else(|| format!("unknown widget kind {kind}"))?;
            n.add_widget(&xml).map(|_| ())
        }
        WidgetOp::Delete { index } => n.delete_widget(index),
        WidgetOp::PenAdd { index, name, color } => n.add_pen(index, &name, color).map(|_| ()),
        WidgetOp::PenDelete { index, pen } => n.delete_pen(index, pen),
        WidgetOp::PenAttr {
            index,
            pen,
            name,
            value,
        } => n.set_pen_attribute(index, pen, &name, &value),
        WidgetOp::RepairLabels => n.repair_labels().map(|_| ()),
        WidgetOp::World { index, world } => n.set_world(index, &world),
        WidgetOp::Code { text } => return n.set_code(&text).map_err(|e| e.to_string()),
        WidgetOp::Info { text } => return n.set_info(&text).map_err(|e| e.to_string()),
        WidgetOp::Batch { ops } => {
            for op in ops {
                apply_widget_op(n, op)?;
            }
            Ok(())
        }
    };
    r.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A primitive table with one primitive; the built-in list covers this test's code.
    fn table() -> logos_syntax::Language {
        let t: logos_protocol::PrimitivesResult = serde_json::from_value(json!({
            "netlogoVersion": "test", "constants": [], "keywords": ["to", "end"],
            "primitives": [{
                "name": "stop", "kind": "command", "left": null, "args": [], "returns": null,
                "defaultArgCount": 0, "minimumArgCount": 0, "variadic": false, "precedence": 0,
                "isRightAssociative": false, "agentClass": "OTPL", "blockAgentClass": null,
                "introducesContext": false, "canBeConcise": false, "extension": null
            }],
            "typeMasks": {
                "number": 1, "list": 8, "command": 0x100, "reporter": 0x200, "reference": 0x400,
                "commandBlock": 0x800, "reporterBlock": 0x1000, "repeatable": 0x2000,
                "optional": 0x4000, "codeBlock": 0x8000, "symbol": 0x10000, "wildcard": 0xff,
                "commandPrecedence": 0, "normalPrecedence": 10
            }
        }))
        .unwrap();
        logos_syntax::Language::from_table(&t).unwrap()
    }

    #[test]
    fn u1_placing_inferred_widgets_clears_unbound_and_diagnostics() {
        let xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<model version=\"NetLogo 7.0.4\" snapToGrid=\"false\">\n  \
<code><![CDATA[\nto setup\n  if enable-logging? [\n    if strategy = \"greedy\" or strategy = \"random\" [\n      if mutation-rate > 0.05 [ ]\n    ]\n  ]\nend\n\nto go\n  tick\nend\n]]></code>\n  \
<widgets>\n    \
<view x=\"20\" y=\"20\" width=\"400\" height=\"400\" minPxcor=\"-16\" maxPxcor=\"16\" minPycor=\"-16\" maxPycor=\"16\" patchSize=\"12.0\" frameRate=\"30.0\" wrappingAllowedX=\"true\" wrappingAllowedY=\"true\" showTickCounter=\"true\" tickCounterLabel=\"ticks\" fontSize=\"10\"/>\n  \
</widgets>\n  \
<info/>\n\
</model>\n";
        let mut model = logos_nlogox::Nlogox::parse(xml).unwrap();
        let rep0 = logos_lsp::unbound::infer_unbound(&model, &[], Some(&table()));
        assert_eq!(rep0.parameters.len(), 3);
        assert_eq!(rep0.commands.len() + rep0.reporters.len(), 2);

        let idx_switch = model.widgets().len();
        apply_widget_op(
            &mut model,
            WidgetOp::Batch {
                ops: vec![
                    WidgetOp::Add {
                        kind: "switch".into(),
                        x: 440,
                        y: 20,
                        name: "enable-logging?".into(),
                    },
                    WidgetOp::Attr {
                        index: idx_switch,
                        name: "on".into(),
                        value: "true".into(),
                    },
                ],
            },
        )
        .unwrap();

        let idx_chooser = model.widgets().len();
        apply_widget_op(
            &mut model,
            WidgetOp::Batch {
                ops: vec![
                    WidgetOp::Add {
                        kind: "chooser".into(),
                        x: 440,
                        y: 80,
                        name: "strategy".into(),
                    },
                    WidgetOp::Choices {
                        index: idx_chooser,
                        choices: vec!["\"greedy\"".into(), "\"random\"".into()],
                        current: 0,
                    },
                ],
            },
        )
        .unwrap();

        let idx_slider = model.widgets().len();
        apply_widget_op(
            &mut model,
            WidgetOp::Batch {
                ops: vec![
                    WidgetOp::Add {
                        kind: "slider".into(),
                        x: 440,
                        y: 150,
                        name: "mutation-rate".into(),
                    },
                    WidgetOp::Attr {
                        index: idx_slider,
                        name: "min".into(),
                        value: "0".into(),
                    },
                    WidgetOp::Attr {
                        index: idx_slider,
                        name: "max".into(),
                        value: "1".into(),
                    },
                    WidgetOp::Attr {
                        index: idx_slider,
                        name: "step".into(),
                        value: "0.01".into(),
                    },
                ],
            },
        )
        .unwrap();

        apply_widget_op(
            &mut model,
            WidgetOp::Add {
                kind: "button".into(),
                x: 440,
                y: 220,
                name: "setup".into(),
            },
        )
        .unwrap();

        let idx_go = model.widgets().len();
        apply_widget_op(
            &mut model,
            WidgetOp::Batch {
                ops: vec![
                    WidgetOp::Add {
                        kind: "button".into(),
                        x: 440,
                        y: 280,
                        name: "go".into(),
                    },
                    WidgetOp::Attr {
                        index: idx_go,
                        name: "forever".into(),
                        value: "true".into(),
                    },
                ],
            },
        )
        .unwrap();

        let rep1 = logos_lsp::unbound::infer_unbound(&model, &[], Some(&table()));
        assert!(
            rep1.parameters.is_empty(),
            "expected all parameters bound, got {:?}",
            rep1.parameters
        );
        assert!(
            rep1.commands.is_empty(),
            "expected all commands bound, got {:?}",
            rep1.commands
        );
        assert!(
            rep1.reporters.is_empty(),
            "expected all reporters bound, got {:?}",
            rep1.reporters
        );
    }

    /// NetLogo 7.0.4 names a slider or chooser by its label, so the file's label stays the
    /// variable and the user's own label is a Logos-only comment line; a file that already differs
    /// is repaired only when the user asks, keeping the old text as the Logos label.
    #[test]
    fn labels_are_logos_only_and_repair_is_an_operation_of_its_own() {
        let xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\">\n  <code><![CDATA[to setup end]]></code>\n  <widgets>\n    \
<slider x=\"1\" step=\"1\" y=\"1\" max=\"9\" width=\"5\" display=\"ridge-wear (assumption)\" height=\"5\" min=\"0\" direction=\"Horizontal\" default=\"1\" variable=\"ridge-wear\" units=\"%/month\"></slider>\n    \
<switch x=\"1\" y=\"1\" height=\"4\" on=\"true\" variable=\"b?\" width=\"5\" display=\"b? (free)\"></switch>\n  \
</widgets>\n  <info/>\n</model>\n";
        let mut model = logos_nlogox::Nlogox::parse(xml).unwrap();
        assert_eq!(model.label_mismatches().len(), 1);
        // The property sheet's Label field sets the Logos-only label: the file's display stays.
        apply_widget_op(
            &mut model,
            WidgetOp::Attr {
                index: 0,
                name: "display".into(),
                value: "ridge-wear (more)".into(),
            },
        )
        .unwrap();
        assert_eq!(model.label_mismatches().len(), 1, "no new mismatch");
        assert_eq!(
            model.typed_widgets()[0].label.as_deref(),
            Some("ridge-wear (more)")
        );
        // A switch's label is free.
        apply_widget_op(
            &mut model,
            WidgetOp::Attr {
                index: 1,
                name: "display".into(),
                value: "another".into(),
            },
        )
        .unwrap();
        // Repair is its own step, and it is the only thing that changes the existing label.
        assert_eq!(model.label_mismatches().len(), 1);
        apply_widget_op(&mut model, WidgetOp::RepairLabels).unwrap();
        assert!(model.label_mismatches().is_empty());
        let text = model.text();
        // The user's label was there already, so it is kept and the old text is reported dropped.
        assert_eq!(
            model.typed_widgets()[0].label.as_deref(),
            Some("ridge-wear (more)")
        );
        assert!(text.contains("display=\"ridge-wear\" "), "{text}");
        assert!(text.contains("display=\"another\""), "{text}");
    }
}
