use super::*;

const FILE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="false">
  <code><![CDATA[to setup end]]></code>
  <widgets>
    <view x="480" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="0" height="484" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="324" tickCounterLabel="year" maxPycor="119" updateMode="1" maxPxcor="79" minPxcor="0"></view>
    <slider x="15" step="0.001" y="65" max="0.2" width="181" display="fertility" height="50" min="0" direction="Horizontal" default="0.155" variable="fertility"></slider>
    <button x="210" y="70" height="35" disableUntilTicks="true" forever="true" kind="Observer" width="90">go</button>
    <switch x="305" y="75" height="40" on="true" variable="historic-view?" width="147" display="historic-view?"></switch>
    <chooser x="310" y="120" height="60" variable="map-view" current="1" width="147" display="map-view">
      <choice type="string" value="zones"></choice>
      <choice type="double" value="2.5"></choice>
      <choice type="list">[1 2]</choice>
    </chooser>
    <monitor x="210" precision="3" y="180" height="60" fontSize="11" width="100" display="sites available">farm-sites-available</monitor>
    <plot x="20" autoPlotX="true" yMax="10.0" autoPlotY="true" y="465" xMin="0.0" height="260" legend="true" xMax="10.0" yMin="0.0" width="455" display="Population">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="sim" color="-2674135" legend="true">
        <setup></setup>
        <update><![CDATA[ifelse x > 1 [ plot 1 ] [ plot 0 ]]]></update>
      </pen>
    </plot>
    <input x="8" y="996" width="208" height="80" variable="prompt" multiline="true" type="string">Hello &amp; welcome</input>
    <note x="1" y="2" width="3" height="4" fontSize="12" markdown="true">**bold**</note>
    <output x="1" y="2" width="3" height="4" fontSize="12"></output>
    <view3d x="0" y="0" width="1" height="1"></view3d>
  </widgets>
  <info></info>
</model>
"#;

#[test]
fn reads_every_kind() {
    let f = Nlogox::parse(FILE).unwrap();
    let w = f.typed_widgets();
    assert_eq!(w.len(), 11);
    assert!(w.iter().all(|w| w.problems.is_empty()), "{w:#?}");
    assert!(matches!(
        w[0].data,
        WidgetData::View {
            max_pxcor: 79,
            max_pycor: 119,
            ..
        }
    ));
    assert_eq!(
        w[1].data,
        WidgetData::Slider {
            variable: "fertility".into(),
            min: "0".into(),
            max: "0.2".into(),
            step: "0.001".into(),
            value: 0.155,
            units: None,
            vertical: false,
        }
    );
    assert!(
        matches!(&w[2].data, WidgetData::Button { source, forever: true, .. } if source == "go")
    );
    let WidgetData::Chooser {
        choices, current, ..
    } = &w[4].data
    else {
        panic!()
    };
    assert_eq!(*current, 1);
    assert_eq!(choices[0].code, "\"zones\"");
    assert_eq!(choices[1].code, "2.5");
    assert_eq!(choices[2].code, "[1 2]");
    assert!(
        matches!(&w[5].data, WidgetData::Monitor { source, precision: 3, .. } if source == "farm-sites-available")
    );
    assert_eq!(w[5].display.as_deref(), Some("sites available"));
    let WidgetData::Plot { pens, .. } = &w[6].data else {
        panic!()
    };
    assert_eq!(pens[0].update, "ifelse x > 1 [ plot 1 ] [ plot 0 ]");
    assert_eq!(pens[0].color, -2674135);
    assert!(
        matches!(&w[7].data, WidgetData::Input { value, multiline: true, .. } if value == "Hello & welcome")
    );
    assert!(matches!(
        &w[8].data,
        WidgetData::Note { markdown: true, .. }
    ));
    assert!(matches!(w[9].data, WidgetData::Output { font_size: 12 }));
    assert_eq!(w[10].data, WidgetData::Unknown);
}

#[test]
fn missing_attributes_are_reported() {
    let f =
        Nlogox::parse("<model><widgets><slider x=\"a\" variable=\"v\"></slider></widgets></model>")
            .unwrap();
    let w = f.typed_widget(0).unwrap();
    assert!(w.problems.iter().any(|p| p.starts_with("x=\"a\"")));
    assert!(w.problems.iter().any(|p| p.starts_with("missing default")));
}

#[test]
fn value_edits_change_only_their_bytes() {
    let mut f = Nlogox::parse(FILE).unwrap();
    f.set_widget_value(1, &WidgetValue::Number(0.2)).unwrap();
    f.set_widget_value(3, &WidgetValue::Bool(false)).unwrap();
    f.set_widget_value(4, &WidgetValue::Choice(2)).unwrap();
    f.set_widget_value(7, &WidgetValue::Text("a < b".into()))
        .unwrap();
    let expected = FILE
        .replace("default=\"0.155\"", "default=\"0.2\"")
        .replace(
            "on=\"true\" variable=\"historic-view?\"",
            "on=\"false\" variable=\"historic-view?\"",
        )
        .replace("current=\"1\"", "current=\"2\"")
        .replace("Hello &amp; welcome", "<![CDATA[a < b]]>");
    assert_eq!(f.text(), expected);
    assert!(matches!(
        f.set_widget_value(4, &WidgetValue::Choice(3)),
        Err(WidgetEditError::NoSuchChoice { .. })
    ));
    assert!(matches!(
        f.set_widget_value(2, &WidgetValue::Bool(true)),
        Err(WidgetEditError::WrongKind { .. })
    ));
}

#[test]
fn whole_numbers_are_written_like_netlogo() {
    let mut f = Nlogox::parse(FILE).unwrap();
    f.set_widget_value(1, &WidgetValue::Number(34.0)).unwrap();
    assert!(f.text().contains("default=\"34.0\""));
}

#[test]
fn bounds() {
    let mut f = Nlogox::parse(FILE).unwrap();
    f.set_widget_bounds(2, 1, 2, 3, 4).unwrap();
    let w = f.typed_widget(2).unwrap();
    assert_eq!((w.x, w.y, w.width, w.height), (1, 2, 3, 4));
}

#[test]
fn aa4_reads_without_problems() {
    let text = include_str!("../../../../corpus/own/aa4-combined/AA4-Combined.nlogox");
    let f = Nlogox::parse(text).unwrap();
    let w = f.typed_widgets();
    assert_eq!(w.len(), f.widgets().len());
    for w in &w {
        assert!(w.problems.is_empty(), "{w:#?}");
        assert_ne!(w.data, WidgetData::Unknown);
    }
    assert_eq!(
        w.iter().filter(|w| w.data.variable().is_some()).count(),
        w.iter()
            .filter(|w| matches!(
                w.element.as_str(),
                "slider" | "switch" | "chooser" | "input"
            ))
            .count()
    );
}

#[test]
fn add_and_delete_widgets_keep_the_rest() {
    let mut f = Nlogox::parse(FILE).unwrap();
    let n = f.widgets().len();
    for kind in [
        "button", "slider", "switch", "chooser", "input", "monitor", "plot", "output", "note",
    ] {
        let xml = new_widget_xml(kind, 10, 20, "new-thing").unwrap();
        let i = f.add_widget(&xml).unwrap();
        let w = f.typed_widget(i).unwrap();
        assert!(w.problems.is_empty(), "{kind}: {w:?}");
        assert_ne!(w.data, WidgetData::Unknown, "{kind}");
        assert_eq!((w.x, w.y), (10, 20));
    }
    assert_eq!(f.widgets().len(), n + 9);
    // The new lines are indented like the others.
    assert!(f.text().contains("\n    <button x=\"10\""));
    assert!(
        f.text()
            .contains("\n      <choice type=\"string\" value=\"first\">")
    );
    for _ in 0..9 {
        f.delete_widget(n).unwrap();
    }
    assert_eq!(f.text(), FILE);
}

#[test]
fn widget_text_and_attributes() {
    let mut f = Nlogox::parse(FILE).unwrap();
    f.set_widget_text(2, "go\nif ticks > 5 [ stop ]").unwrap();
    f.set_widget_attribute(2, "display", "Run <fast>").unwrap();
    let w = f.typed_widget(2).unwrap();
    assert_eq!(w.display.as_deref(), Some("Run <fast>"));
    assert!(
        matches!(&w.data, WidgetData::Button { source, .. } if source == "go\nif ticks > 5 [ stop ]")
    );
    assert!(f.delete_widget(99).is_err());
}

#[test]
fn crlf_files_get_crlf() {
    let crlf = FILE.replace('\n', "\r\n");
    let mut f = Nlogox::parse(crlf.clone()).unwrap();
    let i = f
        .add_widget(&new_widget_xml("chooser", 1, 1, "c").unwrap())
        .unwrap();
    assert!(!f.text().replace("\r\n", "").contains('\n'));
    f.delete_widget(i).unwrap();
    assert_eq!(f.text(), crlf);
}

#[test]
fn world_size_resizes_the_view() {
    let mut f = Nlogox::parse(FILE).unwrap();
    let world = World {
        min_pxcor: -20,
        max_pxcor: 20,
        min_pycor: 0,
        max_pycor: 59,
        patch_size: 5.0,
    };
    f.set_world(0, &world).unwrap();
    let w = f.typed_widget(0).unwrap();
    // 41 by 60 patches of 5 pixels, plus the 4 pixels the file had around the world.
    assert_eq!((w.width, w.height), (209, 304));
    assert!(f.text().contains(r#"patchSize="5.0""#));
    assert!(matches!(
        w.data,
        WidgetData::View {
            min_pxcor: -20,
            max_pycor: 59,
            ..
        }
    ));
    // Back to the original gives the original bytes.
    let back = World {
        min_pxcor: 0,
        max_pxcor: 79,
        min_pycor: 0,
        max_pycor: 119,
        patch_size: 4.0,
    };
    f.set_world(0, &back).unwrap();
    assert_eq!(f.text(), FILE);
    let bad = World {
        min_pxcor: 1,
        ..back
    };
    assert!(f.set_world(0, &bad).is_err());
    assert!(f.set_world(1, &back).is_err());
}

#[test]
fn plot_parts() {
    let mut f = Nlogox::parse(FILE).unwrap();
    let plot = f
        .typed_widgets()
        .iter()
        .position(|w| w.element == "plot")
        .unwrap();
    f.set_widget_part(plot, "update", "plot count turtles")
        .unwrap();
    f.set_widget_part(plot, "pen.0/update", "plot 1 < 2")
        .unwrap();
    let w = f.typed_widget(plot).unwrap();
    let WidgetData::Plot { update, pens, .. } = &w.data else {
        panic!()
    };
    assert_eq!(update, "plot count turtles");
    assert_eq!(pens[0].update, "plot 1 < 2");
    assert!(f.set_widget_part(plot, "pen.9/update", "x").is_err());
    assert!(f.set_widget_part(plot, "nothing", "x").is_err());
}

#[test]
fn pens_are_added_edited_and_removed() {
    let mut f = Nlogox::parse(FILE).unwrap();
    let plot = f
        .typed_widgets()
        .iter()
        .position(|w| w.element == "plot")
        .unwrap();
    let before = f.text().to_string();
    let n = f.add_pen(plot, "rate <&>", -2674135).unwrap();
    assert_eq!(n, 1);
    assert!(
        f.add_pen(plot, "RATE <&>", 0).is_err(),
        "names are unique, ignoring case"
    );
    assert!(f.add_pen(plot, "  ", 0).is_err());
    assert!(f.add_pen(0, "x", 0).is_err(), "the view has no pens");
    f.set_pen_attribute(plot, 1, "mode", "1").unwrap();
    f.set_pen_attribute(plot, 1, "interval", "5").unwrap();
    f.set_pen_attribute(plot, 1, "legend", "false").unwrap();
    f.set_pen_attribute(plot, 1, "color", "-955883").unwrap();
    f.set_pen_attribute(plot, 1, "display", "births").unwrap();
    f.set_widget_part(plot, "pen.1/setup", "plot-pen-down")
        .unwrap();
    f.set_widget_part(plot, "pen.1/update", "plot count turtles > 1")
        .unwrap();
    for (name, bad) in [
        ("mode", "3"),
        ("interval", "0"),
        ("interval", "x"),
        ("legend", "yes"),
        ("color", "red"),
        ("shape", "1"),
        ("display", "SIM"),
    ] {
        assert!(
            f.set_pen_attribute(plot, 1, name, bad).is_err(),
            "{name}={bad}"
        );
    }
    assert!(f.set_pen_attribute(plot, 7, "mode", "1").is_err());
    let WidgetData::Plot { pens, .. } = f.typed_widget(plot).unwrap().data else {
        panic!()
    };
    assert_eq!(pens.len(), 2);
    assert_eq!(
        pens[1],
        Pen {
            display: "births".into(),
            interval: 5.0,
            mode: 1,
            color: -955883,
            legend: false,
            setup: "plot-pen-down".into(),
            update: "plot count turtles > 1".into(),
        }
    );
    assert!(
        f.text().contains(
            r#"<pen interval="5.0" mode="1" display="births" color="-955883" legend="false">"#
        ),
        "{}",
        f.text()
    );
    f.delete_pen(plot, 1).unwrap();
    assert_eq!(f.text(), before, "removing the pen restores the file");
    assert!(f.delete_pen(plot, 1).is_err());
    // The file stays well formed, and another reader sees the same pens.
    f.add_pen(plot, "a&b \"q\"", -1).unwrap();
    let again = Nlogox::parse(f.text().to_string()).unwrap();
    let WidgetData::Plot { pens, .. } = again.typed_widget(plot).unwrap().data else {
        panic!()
    };
    assert_eq!(pens[1].display, "a&b \"q\"");
}

/// Writes a copy of the model named by `LOGOS_PEN_IN` with pens and commands added the way
/// the plot editor does, to `LOGOS_PEN_OUT`, for opening in NetLogo 7.0.4 (see
/// `docs/plot-editor-netlogo-check.md`). Ignored: it needs the two variables.
#[test]
#[ignore]
fn writes_a_model_with_edited_pens_for_netlogo() {
    let (Ok(input), Ok(output)) = (
        std::env::var("LOGOS_PEN_IN"),
        std::env::var("LOGOS_PEN_OUT"),
    ) else {
        panic!("set LOGOS_PEN_IN and LOGOS_PEN_OUT");
    };
    let mut f = Nlogox::parse(std::fs::read_to_string(input).unwrap()).unwrap();
    let plot = f
        .typed_widgets()
        .iter()
        .position(|w| w.element == "plot")
        .unwrap();
    f.set_widget_part(plot, "setup", "set-plot-y-range 0 200")
        .unwrap();
    f.set_widget_part(
        plot,
        "update",
        "if ticks > 1000 [ set-plot-x-range 0 1000 ]",
    )
    .unwrap();
    f.set_widget_attribute(plot, "xAxis", "time & <step>")
        .unwrap();
    f.set_widget_attribute(plot, "legend", "true").unwrap();
    let bars = f.add_pen(plot, "bars \"q\" <&>", -2674135).unwrap();
    f.set_pen_attribute(plot, bars, "mode", "1").unwrap();
    f.set_pen_attribute(plot, bars, "interval", "2").unwrap();
    f.set_widget_part(
        plot,
        &format!("pen.{bars}/setup"),
        "set-plot-pen-color red\nplot-pen-up",
    )
    .unwrap();
    f.set_widget_part(
        plot,
        &format!("pen.{bars}/update"),
        "plot ifelse-value (1 < 2) [ ticks * 2 ] [ 0 ]",
    )
    .unwrap();
    let dots = f.add_pen(plot, "dots", -13345367).unwrap();
    f.set_pen_attribute(plot, dots, "mode", "2").unwrap();
    f.set_pen_attribute(plot, dots, "legend", "false").unwrap();
    f.set_widget_part(plot, &format!("pen.{dots}/update"), "plot ticks + 1")
        .unwrap();
    std::fs::write(output, f.text()).unwrap();
}

#[test]
fn netlogo_strings() {
    assert_eq!(netlogo_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
}
