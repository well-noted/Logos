# Fishery: a concept chart to build code from

A neutral example for Build code and Fill in with the assistant. `Fishery.nlogox` is a blank
model; `Fishery.flow.json` holds its concept chart: weather and a fish stock, fishers who
decide each year whether to go out, mending nets, and selling the catch.

The chart has marks, shown on its blocks and edges and in the legend:
- Weather varies at random (a die on the block): Storminess, which its description puts from
  0 to 1, takes a random value in that range each year.
- Sliders (a slider on the block or edge): how many Fishers there are at the start, what Fish
  stock starts at, and the rate at which fishing lowers Fish stock. Everything else the chart
  doesn't give (other rates, thresholds, Fish price's base value and how much Fish stock lowers
  it) is a value set in `setup`. The Chart button's "Rates and thresholds" makes them all
  sliders instead.

Fish price isn't changed by any process, so Build code works it out each year from Fish stock,
after the fishers' year.

1. Open `Fishery.nlogox` in Logos (copy the folder first, so the example stays blank).
2. Flowchart tab, Build code. The preview lists the three sliders to place before NetLogo can
   compile the model. Build code in the preview.
3. Interface tab: the drawer (Widgets to add) lists the three sliders with the chart's values,
   buttons for `setup` and `go`, and, under "From the flowchart", monitors of how many fishers
   there are and how many go out fishing, and plots of each state and of the decision. Drag
   them onto the Interface (the sliders and the buttons at least).
4. Press setup and go. Each plot draws a point per year. Savings and Fish price change, but
   Fish price starts each run at 0, because the chart doesn't say what it starts at.
5. Fill in with the assistant proposes code for the two lines marked "TODO (fill in)": what
   Fish price starts at, and what Mend nets does.

Once the sliders are placed, the built
model compiles in NetLogo 7.0.4 and runs, before and after the fill.
