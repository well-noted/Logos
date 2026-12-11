//! The commands a button runs and a widget's new value sets, as NetLogo gives them from its
//! interface.

use logos_nlogox::WidgetValue;
use logos_nlogox::widgets::{WidgetData, netlogo_string};
use logos_protocol::{NlValue, display};

/// Wraps commands for an agent kind, as NetLogo does for buttons and the Command Center.
pub fn for_agents(kind: &str, source: &str) -> String {
    match kind {
        "turtles" | "Turtle" => format!("ask turtles [\n{source}\n]"),
        "patches" | "Patch" => format!("ask patches [\n{source}\n]"),
        "links" | "Link" => format!("ask links [\n{source}\n]"),
        _ => source.to_string(),
    }
}

/// The `set` command that gives a widget's variable a value.
pub fn set_command(data: &WidgetData, value: &WidgetValue) -> Option<String> {
    let variable = data.variable()?;
    let literal = match (data, value) {
        (WidgetData::Slider { .. }, WidgetValue::Number(v)) => display::number(*v),
        (WidgetData::Switch { .. }, WidgetValue::Bool(b)) => b.to_string(),
        (WidgetData::Chooser { choices, .. }, WidgetValue::Choice(i)) => {
            choices.get(*i)?.code.clone()
        }
        (WidgetData::Input { input_type, .. }, WidgetValue::Text(t)) => match input_type.as_str() {
            "number" | "color" => {
                let t = t.trim();
                t.parse::<f64>().ok()?;
                t.to_string()
            }
            _ => netlogo_string(t),
        },
        _ => return None,
    };
    Some(format!("set {variable} {literal}"))
}

/// The value a widget shows when its variable holds `v`: the reverse of [`set_command`]. A
/// value the widget can't show (a chooser's variable holding something that isn't one of its
/// choices, a number in a switch's variable) gives `None`, so the widget keeps what it had.
pub fn widget_value_of(data: &WidgetData, v: &NlValue) -> Option<WidgetValue> {
    match (data, v) {
        (WidgetData::Slider { .. }, NlValue::Number(n)) => Some(WidgetValue::Number(*n)),
        (WidgetData::Switch { .. }, NlValue::Boolean(b)) => Some(WidgetValue::Bool(*b)),
        (WidgetData::Chooser { choices, .. }, v) => {
            let shown = display::display(v, None);
            choices
                .iter()
                .position(|c| c.label == shown)
                .map(WidgetValue::Choice)
        }
        (WidgetData::Input { input_type, .. }, v) => match (input_type.as_str(), v) {
            ("number" | "color", NlValue::Number(n)) => {
                Some(WidgetValue::Text(display::number(*n)))
            }
            ("string" | "reporter" | "command", NlValue::String(s)) => {
                Some(WidgetValue::Text(s.clone()))
            }
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use logos_nlogox::widgets::Choice;

    fn choice(label: &str, code: &str) -> Choice {
        Choice {
            kind: "string".into(),
            code: code.into(),
            label: label.into(),
        }
    }

    #[test]
    fn a_variable_shows_in_its_widget() {
        let slider = WidgetData::Slider {
            variable: "density".into(),
            min: "0".into(),
            max: "99".into(),
            step: "1".into(),
            value: 57.0,
            units: None,
            vertical: false,
        };
        assert_eq!(
            widget_value_of(&slider, &NlValue::Number(62.0)),
            Some(WidgetValue::Number(62.0))
        );
        assert_eq!(widget_value_of(&slider, &NlValue::Boolean(true)), None);

        let switch = WidgetData::Switch {
            variable: "on?".into(),
            on: false,
        };
        assert_eq!(
            widget_value_of(&switch, &NlValue::Boolean(true)),
            Some(WidgetValue::Bool(true))
        );

        let chooser = WidgetData::Chooser {
            variable: "mode".into(),
            choices: vec![choice("a", "\"a\""), choice("b", "\"b\"")],
            current: 0,
        };
        assert_eq!(
            widget_value_of(&chooser, &NlValue::String("b".into())),
            Some(WidgetValue::Choice(1))
        );
        assert_eq!(
            widget_value_of(&chooser, &NlValue::String("c".into())),
            None
        );

        let number_box = WidgetData::Input {
            variable: "n".into(),
            input_type: "number".into(),
            value: "1".into(),
            multiline: false,
        };
        assert_eq!(
            widget_value_of(&number_box, &NlValue::Number(2.5)),
            Some(WidgetValue::Text("2.5".into()))
        );
        let text_box = WidgetData::Input {
            variable: "s".into(),
            input_type: "string".into(),
            value: String::new(),
            multiline: false,
        };
        assert_eq!(
            widget_value_of(&text_box, &NlValue::String("hi".into())),
            Some(WidgetValue::Text("hi".into()))
        );
    }
}
