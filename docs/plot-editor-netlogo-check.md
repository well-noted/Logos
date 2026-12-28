# Checking the plot editor's files in NetLogo 7.0.4

The plot editor writes `<pen interval mode display color legend>` elements with `<setup>` and
`<update>` children, and the plot's own `<setup>`, `<update>`, axis, and range attributes, in the form
NetLogo saves (see any model in `examples/`). To check a file the editor wrote against NetLogo:

1. Make one: `LOGOS_PEN_IN=<model.nlogox> LOGOS_PEN_OUT=<out.nlogox> cargo test -p logos-nlogox --lib -- --ignored writes_a_model_with_edited_pens_for_netlogo`.
2. Open it in NetLogo 7.0.4's `HeadlessWorkspace` (`open`, `command "setup"`, `command "repeat 5 [ go ]"`) and list each plot's pens
   (`plotManager().plots()`, each pen's `name`, `mode`, `interval`, `color`, `inLegend`, and number of points).

A pen name that holds quotes, `&`, or `<` and commands that hold `<` and new lines survive the round trip.
