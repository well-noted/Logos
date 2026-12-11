//! `export-plot` and `export-output` on the native engine against NetLogo 7.0.4's file (recorded
//! 2026-12-03): the interface's sliders, switches and choosers under "MODEL SETTINGS" (an input
//! box's text is left out), and "Can't export to empty pathname." for `export-output ""`.
//! The date line is masked.

use std::time::Duration;

const WIDGETS: &str = "    <plot x=\"120\" autoPlotX=\"true\" yMax=\"10.0\" autoPlotY=\"true\" yAxis=\"y\" y=\"10\" xMin=\"0.0\" height=\"100\" legend=\"true\" xMax=\"10.0\" yMin=\"0.0\" width=\"100\" xAxis=\"x\" display=\"p\">
      <setup></setup>
      <update></update>
      <pen interval=\"1.0\" mode=\"0\" display=\"main\" color=\"-2674135\" legend=\"true\"><setup></setup><update></update></pen>
      <pen interval=\"1.0\" mode=\"1\" display=\"second, pen\" color=\"-13345367\" legend=\"true\"><setup></setup><update></update></pen>
    </plot>
    <output x=\"230\" y=\"10\" width=\"100\" height=\"60\" fontSize=\"12\"></output>
    <slider x=\"10\" step=\"1\" y=\"120\" max=\"100\" width=\"100\" display=\"sl\" height=\"50\" min=\"0\" direction=\"Horizontal\" default=\"42.0\" variable=\"sl\"></slider>
    <switch x=\"10\" y=\"170\" height=\"40\" on=\"true\" variable=\"sw\" width=\"100\" display=\"sw\"></switch>
    <chooser x=\"10\" y=\"210\" height=\"45\" variable=\"ch\" width=\"100\" display=\"ch\" current=\"1\"><choice type=\"string\" value=\"a b\"></choice><choice type=\"double\" value=\"2.0\"></choice></chooser>
    <inputBox x=\"10\" y=\"260\" height=\"60\" variable=\"ib\" width=\"100\" multiline=\"true\" type=\"String\">line1
line2</inputBox>
";

const EXPECTED: &str = "\"export-plot data (NetLogo 7.0.4)\"
\"null\"
\"@STAMP@\"

\"MODEL SETTINGS\"
\"sl\",\"sw\",\"ch\"
\"42\",\"true\",\"2\"

\"\"\"p\"\"\"
\"x min\",\"x max\",\"y min\",\"y max\",\"autoplot?\",\"current pen\",\"legend open?\",\"number of pens\"
\"0\",\"10\",\"0\",\"10\",\"true\",\"\"\"main\"\"\",\"true\",\"2\"

\"pen name\",\"pen down?\",\"mode\",\"interval\",\"color\",\"x\"
\"\"\"main\"\"\",\"true\",\"0\",\"1\",\"15\",\"0\"
\"\"\"second, pen\"\"\",\"true\",\"1\",\"1\",\"105\",\"0\"

\"\"\"main\"\"\",,,,\"\"\"second, pen\"\"\"
\"x\",\"y\",\"color\",\"pen down?\",\"x\",\"y\",\"color\",\"pen down?\"
";

fn model() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">
  <code><![CDATA[globals [ x ]]]></code>
  <widgets>
    <view x=\"210\" wrappingAllowedX=\"true\" y=\"10\" frameRate=\"30.0\" minPycor=\"-2\" height=\"143\" showTickCounter=\"true\" patchSize=\"13.0\" fontSize=\"10\" wrappingAllowedY=\"true\" width=\"143\" tickCounterLabel=\"ticks\" maxPycor=\"2\" updateMode=\"1\" maxPxcor=\"2\" minPxcor=\"-2\"></view>
{WIDGETS}
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"
    )
}

#[test]
fn export_plot_lists_the_model_settings_as_netlogo_does() {
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let ws = bridge.open_string(&model()).expect("open").workspace;
    let dir = std::env::temp_dir().join(format!("logos-export-plot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ep1.csv");
    let path = file.display().to_string().replace('\\', "/");
    bridge
        .command_with_timeout(
            ws,
            &format!("export-plot \"p\" \"{path}\""),
            Duration::from_secs(60),
        )
        .expect("export-plot");
    let got = String::from_utf8(std::fs::read(&file).unwrap()).unwrap();
    // The date of the export, and NetLogo's CR LF on Windows only.
    let stamp = got.lines().nth(2).unwrap().to_owned();
    let got = got.replace(&stamp, "\"@STAMP@\"").replace("\r\n", "\n");
    let want = EXPECTED
        .replace("\r\n", "\n")
        .replace("@STAMP@", "\"@STAMP@\"");
    let want = want.replace("\"\"@STAMP@\"\"", "\"@STAMP@\"");
    assert_eq!(got, want);
    let err = bridge
        .command_with_timeout(ws, "export-output \"\"", Duration::from_secs(60))
        .unwrap_err()
        .to_string();
    assert!(err.contains("Can't export to empty pathname."), "{err}");
    let _ = bridge.dispose(ws);
    let _ = std::fs::remove_dir_all(&dir);
}
