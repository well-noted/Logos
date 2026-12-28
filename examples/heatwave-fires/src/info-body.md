## What is it?

In July 1941, a heatwave as fierce as almost any on record settled over British Columbia, Washington, and Oregon. On the evening of July 17, thunderstorms after days of heat lit hundreds of fires around Vancouver. Then the weather turned cool and wet, and the fires were out within days.

Eighty years later, in June 2021, an even hotter heatwave broke Canada's temperature record at Lytton. On June 30 a fire started there that destroyed the village. This time the weather after the heat stayed hot and dry, and the fire grew to more than 80,000 hectares.

This model puts fire on the real ground of both places, 100 m to a patch, and lets it spread hour by hour under each summer's real weather. It also lets you swap them: the 1941 lightning under the weather of 2021, and the reverse. The historians who brought 1941 back to light called the combination a warning: a summer's ignitions like 1941's followed by weather like 2021's (Anderson and Chartrand 2026, p. 9).

**This is a teaching and research model, not a fire forecast.** It is not for planning or for any decision about real fires.

![The 1941 lightning on the North Shore under the weather that followed the 2021 heat (`fixed-seed?` on, seed 1, day +6, 2026 fuel grid, other settings at their default). Charcoal brown is burned ground; red and orange are burning.](file:info/near-miss-day6.png)

*Rendered by Logos modeling software*


## How it works

**The ground.** Each patch is 100 m square.

- Its height comes from the Copernicus GLO-30 elevation model, as a mean over the patch.

- Its fuel is the type of the Canadian Fire Behavior Prediction (FBP) System, from a national fuel grid of Natural Resources Canada. The `fuel-source` setting chooses the grid:

  - **`2026 grid`** (the setting it starts on) is the 2026 national grid; each patch takes the commonest of the 30 m cells inside it. It already shows the land after the 2021 fire.
  - **`2014b pre-fire grid (internal)`** is the Canadian Forest Service's national grid, version 2014b, 250 m cells, made from satellite land cover of about 2011 and forest inventories. It predates the 2021 Lytton Creek fire, so it shows the fuels that burned.

  The 2014b grid comes with an end-user agreement that allows internal use only, so **it is not distributed with this model.** The model reads it from the folder named in `internal-data-folder` if you have the grid and have prepared it. With no file there, the model reads the 2026 grid, and `fuel-source-used` says so.

- Slope comes from the height of the patch and its eight neighbors (Horn's rule).

**The weather.** Every hour of April to August of both years comes from ERA5, the European reanalysis of the global weather since 1940: temperature, humidity, wind, and rain over the window.

From that weather the model computes the Canadian Fire Weather Index System, from April 1 onward. The six codes are worth knowing:

<table>
<tr><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Code</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">What it is</th></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px"><code>FFMC</code></td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">the dryness of the litter on the forest floor. It changes hour by hour.</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px"><code>DMC</code></td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">the dryness of the loose duff below it. It changes over days.</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px"><code>DC</code></td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">deep drought. It changes over weeks.</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px"><code>ISI</code></td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">how fast fire would spread, from <code>FFMC</code> and the wind.</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px"><code>BUI</code></td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">how much fuel is dry enough to burn, from <code>DMC</code> and <code>DC</code>.</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px"><code>FWI</code></td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">the two together: the fire weather index you see on roadside signs.</td></tr>
</table>

The `ISI`, written out (the Canadian system's equations, as the model computes them each hour):

![latex: \mathrm{ISI} = 0.208\\, e^{0.05039\\,W}\\, f(F), \qquad f(F) = 91.9\\, e^{-0.1386\\,m}\left(1 + \frac{m^{5.31}}{4.93\times 10^{7}}\right), \qquad m = \frac{147.2\\,(101 - F)}{59.5 + F}](file:info/eq-isi.png)

Here `W` is the hour's wind speed, `F` is the `FFMC`, and `m` is the litter's moisture content that `F` stands for. A drier litter and a stronger wind raise the `ISI`.

**The fire.** A burning patch passes fire to its neighbors at the FBP System's rate for its fuel.

- The rate depends on the hour's `ISI`, `BUI`, the wind, and the slope.

- Fire runs fastest with the wind and up the slope, and spreads as an ellipse.

- The model finds, for every patch, the earliest time fire can reach it, along straight steps to 16 directions. This is the minimum-travel-time method used in fire modeling.

- No dice are rolled in the spreading. Only where lightning strikes is random.

The rate of spread, written out (FBP System):

![latex: R_{\mathrm{SI}} = a\left\[1 - e^{-b\\,\mathrm{ISI}}\right\]^{c}, \qquad R = R_{\mathrm{SI}} \cdot \mathrm{BE}, \qquad \mathrm{BE} = \exp\\!\left(50 \ln q \left(\frac{1}{\mathrm{BUI}} - \frac{1}{\mathrm{BUI}_0}\right)\right)](file:info/eq-ros.png)

Here RSI is the initial rate of spread for the hour's `ISI`, for a fuel type with constants `a`, `b` and `c`. The final rate `R` multiplies it by the buildup effect BE, where `q` and BUI0 are constants of the fuel type and `BUI` is the hour's buildup index. The wind and the slope then shape the fire into an ellipse.

The picture below shows that on the simplest ground: one start, flat land, one fuel, and a steady wind. It has no firefighting in it.

![One start spreading on flat ground in a steady wind, fuel type C-7, FFMC 90, BUI 80, wind 15 km/h blowing east, 100 m patches, 16 directions. Each square is a patch, colored by the hour in which fire reaches it; the blue ellipse is the shape the FBP System predicts after 4 hours. Nothing in it is random, so no seed applies. Drawn with matplotlib.](file:info/ellipse.png)

**Firefighting** is off unless you switch it on. Then crews reach each fire `attack-hours` after it starts, and catch it if it is no larger than `catch-ha`. Both numbers are assumptions.

## How to use it

1. Choose a `place`. The world changes with it: each place loads its own terrain, fuels and weather.
   - **North Shore (1941 fires)** is the mountains above Vancouver, from Howe Sound to Indian Arm, where the 1941 lightning fires burned. It is 44 km by 27 km.
   - **Lytton (2021 fire)** is the canyon around the village, where the 2021 fire burned. It is 65 km by 43 km.

   ![North Shore (1941 fires), left, and Lytton (2021 fire), right, after setup: fixed-seed? on, seed 1, background fuels, 2026 fuel grid, ignitions none, other settings at their default.](file:info/place-north-shore-and-lytton.png)

   *Rendered by Logos modeling software*

2. Choose the `weather`: `1941`, `2021`, or a splice that uses one summer up to the hottest day (day 0) and the other after it.
   - `weather-source`: `ERA5`, or `station records`. The second scales ERA5's hours to a weather station's daily highs and lows and uses its daily rain (the Vancouver airport for the North Shore, Lytton's stations for Lytton). Wind and humidity stay ERA5's.
   - `day-0`: the design's (Lytton's hottest day in 2021, June 29), or each window's own hottest day in ERA5. On the North Shore that moves 2021's day 0 to June 28 and 1941's to July 17.

3. Choose the `ignitions`:
   - `1941 lightning` is 22 starts on the evening after the hottest day, as the newspapers counted on the North Shore (Anderson and Chartrand 2026, Fig. 4).
   - `2021 Lytton start` is the recorded origin of the Lytton Creek fire.
   - Or click to light your own.

4. Press `setup`, then `go`. One tick is one hour; a run covers day −2 to day +12.

5. Choose how random the run is. The only dice are where lightning strikes. With `fixed-seed?` off (the default), every `setup` starts from a new random seed, so the strikes differ from run to run. Turn `fixed-seed?` on and the run starts from the number in `seed`, so the same settings give the same run every time.

**The color key for the settings** (in tools that color them):

<table>
<tr><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Color of the control</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">What it holds</th></tr>
<tr><td style="background-color:#d4f0b0;color:#1a1a1a;padding:4px 10px">lime</td><td style="background-color:#d4f0b0;color:#1a1a1a;padding:4px 10px">the place</td></tr>
<tr><td style="background-color:#b8ecf0;color:#1a1a1a;padding:4px 10px">cyan</td><td style="background-color:#b8ecf0;color:#1a1a1a;padding:4px 10px">the weather</td></tr>
<tr><td style="background-color:#bcd0f5;color:#1a1a1a;padding:4px 10px">blue</td><td style="background-color:#bcd0f5;color:#1a1a1a;padding:4px 10px">ignitions and firefighting</td></tr>
<tr><td style="background-color:#dcdcdc;color:#1a1a1a;padding:4px 10px">gray</td><td style="background-color:#dcdcdc;color:#1a1a1a;padding:4px 10px">the run</td></tr>
<tr><td style="background-color:#f5c0c0;color:#1a1a1a;padding:4px 10px">red</td><td style="background-color:#f5c0c0;color:#1a1a1a;padding:4px 10px">take it apart (off is the real model)</td></tr>
</table>

**In the view:**

<table>
<tr><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Color in the view</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">What it means</th></tr>
<tr><td style="background-color:#1f6b2a;color:#ffffff;padding:4px 10px">dark green</td><td style="background-color:#1f6b2a;color:#ffffff;padding:4px 10px">forest fuels (the conifers)</td></tr>
<tr><td style="background-color:#3cb44b;color:#111111;padding:4px 10px">green</td><td style="background-color:#3cb44b;color:#111111;padding:4px 10px">mixedwood</td></tr>
<tr><td style="background-color:#8fd18f;color:#111111;padding:4px 10px">light green</td><td style="background-color:#8fd18f;color:#111111;padding:4px 10px">deciduous forest</td></tr>
<tr><td style="background-color:#c8f08a;color:#111111;padding:4px 10px">pale lime</td><td style="background-color:#c8f08a;color:#111111;padding:4px 10px">grass</td></tr>
<tr><td style="background-color:#2f5fb3;color:#ffffff;padding:4px 10px">blue</td><td style="background-color:#2f5fb3;color:#ffffff;padding:4px 10px">water</td></tr>
<tr><td style="background-color:#c8c8c8;color:#111111;padding:4px 10px">light gray</td><td style="background-color:#c8c8c8;color:#111111;padding:4px 10px">ground that doesn't burn</td></tr>
<tr><td style="background-color:#ff9a3c;color:#111111;padding:4px 10px">orange</td><td style="background-color:#ff9a3c;color:#111111;padding:4px 10px">burning this hour</td></tr>
<tr><td style="background-color:#c0392b;color:#ffffff;padding:4px 10px">red</td><td style="background-color:#c0392b;color:#ffffff;padding:4px 10px">burning in the last six hours</td></tr>
<tr><td style="background-color:#3b2f2a;color:#ffffff;padding:4px 10px">charcoal brown</td><td style="background-color:#3b2f2a;color:#ffffff;padding:4px 10px">burned</td></tr>
</table>

![North Shore after setup with the 1941 lightning starts shown as white crosses: fixed-seed? on, seed 1, background fuels, 2026 fuel grid, neighborhood 16, other settings at their default. The greens, pale lime, blue and light gray are the fuel colors of the key above.](file:info/view-fuels-north-shore.png)

*Rendered by Logos modeling software*

![North Shore, 1941 lightning under 2021 weather, fixed-seed? on, seed 1, tick 108 (day +2, 12:00 local): orange, red and charcoal brown together, the fire colors of the key above.](file:info/view-burning-north-shore.png)

*Rendered by Logos modeling software*

**The 3D view** (a 3D tab that NetLogo does not have) shows the same run on the ground itself, with the mountains raised to their real height.

![North Shore, 1941 lightning under 2021 weather, fixed-seed? on, seed 1, tick 192 (day +6), tilted: the real ground in 3D, colored by fuel, with the burned ground and the white crosses of the ignitions on it. The legend at the top left is the app's own.](file:info/view-3d-north-shore.png)

*Rendered by Logos modeling software*

## Things to notice

- The `FWI` plot draws both summers on one axis, lined up on the hottest day. At Lytton, 2021's `FWI` is the higher one from day −2 to day +4. On the North Shore it is the other way round: ERA5's coast had already cooled in 2021 when the interior peaked, and 1941's `FWI` stays above 2021's until day +5.

- Fires slow almost to a stop at night, when the litter takes up moisture and `FFMC` drops. They run again in the afternoon.

- Fire climbs. Watch a start at the foot of a slope.

- On the North Shore, much of the ground is wet coastal forest (`C-5` in the fuel grid). It burns slowly even in a heatwave.

## Things to try

- **The near miss:** North Shore, the 1941 lightning, weather `2021`. Then the same with `1941`.

![The near miss as it runs: the 1941 lightning under 2021 weather, fixed-seed? on, seed 1, every third hour from the evening of day +1 to day +8. Watch the fires run in the afternoons and stall at night. Rendered by NetLogo 7.0.4.](file:info/near-miss.gif)

![The same 22 starts under 1941's own weather (fixed-seed? on, seed 1, day +6, 2026 fuel grid, other settings at their default). Compare it with the first picture: in this model, ERA5's 1941 burns more.](file:info/own-weather-day6.png)

*Rendered by Logos modeling software*

- **Which part of the summer matters?** Try `1941 then 2021` and `2021 then 1941`.

- **Take it apart:** `no-wind?`, `no-slope?`, `no-drought-memory?`. Which changes the burned area most?

- **Firefighting:** turn on `suppression?`. How many fires are caught under each summer's weather?

- **Lytton:** set `place` to `Lytton (2021 fire)`, set `background` to "1941 fires and the 2021 perimeter", and press `setup`. The map then draws the area that actually burned in the 2021 fire (the final perimeter described above, in yellow) and the mapped 1941 fires (in orange) under the model's fire, so you can compare them.

![Lytton, 2021 weather and the recorded start (moved 300 m to ground that can burn), fixed-seed? on, seed 1, end of day +12, on the 2026 fuel grid, background 1941 fires and the 2021 perimeter. Charcoal brown is the model's fire, yellow the mapped 2021 perimeter, and orange the 1941 fires the BC Wildfire Service holds. Look at how little of the perimeter the model reaches.](file:info/lytton-run.png)

*Rendered by Logos modeling software*

## What the runs gave

Every claim was fixed in advance, and each is reported as it came out, pass or fail.

- **The spread code** reproduces exactly the 18 test grids of a separate reference program (six small cases at 8, 16, and 32 directions), and 15 published test cases of the FBP System (net wind, buildup effect, and rate of spread) to the printed digits.

**North Shore, the 1941 lightning** (22 starts, 20 seeds, 1 to 20, with `fixed-seed?` on):

<table>
<tr><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Run</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Burned under 1941 weather</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Burned under 2021 weather</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Ratio of the two</th></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">ERA5 weather and the design's day 0 (a median of the 20 seeds)</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">5798 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">2356 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">0.40, the median ratio of the two, seed by seed</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">Each window's own hottest day as day 0 (North Shore: July 17, 1941 and June 28, 2021)</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">3979 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">2806 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">0.71</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">Temperatures and rain from the Vancouver airport's daily records</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">9966 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">8362 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">0.85</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">On the 2014b grid (a median)</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">4864 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">1882 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">0.38 (0.40 on the 2026 grid)</td></tr>
</table>

- **Three follow-up checks of that ratio,** fixed in advance after it failed. The claim was a ratio of at least 5. Each check failed. The first two are the second and third rows of the table above; the third, NOAA's 20th Century Reanalysis, was not tried: it ends in 2015.

- **The 1941 and 2021 comparison on the 2014b grid** (last row above): the finding below does not change.

**The splices:**

<table>
<tr><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Weather</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Burned, as a share of the full 2021 area</th></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">1941 up to day 0, then 2021</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">1.080</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">2021 then 1941</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">2.331</td></tr>
</table>

- **In ERA5's weather for the North Shore,** the days after the 1941 heat were not as wet as the newspapers' coast was: about 1.4 mm of rain over days +2 to +4. The coast's 2021 heat peaked on June 26 to 28, one to three days before day 0, which is set by Lytton's peak (June 29).

**Lytton 2021:**

<table>
<tr><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Fuel grid</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Burned</th><th style="background-color:#e6e6e6;color:#111111;padding:4px 10px">Against the mapped perimeter</th></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">2026 (post-fire)</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">8887 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">only 29 ha of them inside the mapped perimeter</td></tr>
<tr><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">2014b pre-fire</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">148,504 ha, 1.78 times the mapped 83,607 ha</td><td style="background-color:#f4f4f4;color:#1a1a1a;padding:4px 10px">71,297 ha of the mapped perimeter burned (85%); the overlap with it is 0.61; the fire reached the village 1.4 hours after the start</td></tr>
</table>

- **On the 2026 grid,** the run does not come close to the mapped fire. About 27% of the ground inside the perimeter, including the fire's origin, is mapped as ground that no longer burns. Most of the perimeter is still mapped as fuel, and why the run stays so small on it has not been established. It is reported, not tuned.

- **On the 2014b grid,** the run overshoots the perimeter, and ERA5's weather there runs about 7 degrees cold. One run on one grid.

- **Initial attack (the `suppression?` switch, off in every other run):** it caught at least one fire in every seed under 1941 weather, but under 2021 weather it caught every fire in 13 of 20 seeds, with a median of 100% of the fires caught, the opposite of the claim made in advance.

The question the model asks is whether the weather after the heat decides how much burns. In this model, with ERA5's weather, it did, but the other way round from the claim: the 1941 weather burned about two and a half times as much as 2021's from the same starts (the 2021 total is 0.40 of the 1941 total, seed by seed), and handing the fires to 1941's weather after day 0 burned more than 2021's full run did.

On the North Shore, ERA5's 1941 fire weather stays above 2021's for five days after day 0, because ERA5's 2021 coast had already cooled by then. With each window's own day 0, or with the airport's temperatures and rain, the gap narrows, but 1941 still burns more. That is a finding about these weather series and about this model, to be checked against the mapped 1941 fires, not a verdict on history.

## What is real, and what is a stand-in

**Real:**

- the ground's height;

- the hourly weather (a reanalysis, about 30 km across, so it has no valley winds);

- the recorded origin and final perimeter of the 2021 fire;

- the 1941 fire perimeters the BC Wildfire Service holds;

- the newspaper count of 22 flare-ups.

**Stand-ins:**

- **Today's fuels stand in for 1941's.** Both grids are from after 1941. The 2026 national grid already shows the land after the 2021 fire: inside the Lytton Creek perimeter about 27% of it is mapped as ground that doesn't burn, including the fire's own origin. On it, the model starts that fire on the nearest ground that can burn (300 m away), and its 2021 hindcast does not match the mapped fire.

  The 2014b grid predates that fire, but it is coarser (250 m) and has no slash and no C-6.

- **The 1941 lightning falls at random places.** The newspapers counted fires by area, not by point.

- **One weather series for each window.** ERA5's temperatures are those of 30 km cells of mountains, several degrees cooler than the valley floors.

## Assumptions

- the hour of the 2021 start (16:00 local standard time on June 30);

- the grass curing;

- the rain caught by the canopy each day (the first 0.5 mm);

- the firefighting settings, `attack-hours` and `catch-ha`;

- the mixedwood class of the 2014b grid, run as green (M-2) mixedwood with 50% conifer.

## Limits

- No crown fire, spotting or fire-made wind. The FBP System's surface spread only.

- With `grass-curing` above 0, rates never reach exactly zero, so a fire "stops" when it grows less than a patch in a day.

- Set `grass-curing` to 5 or more. At 0, grass has no rate of spread, and the run stops with a "Division by zero" error when fire reaches grass.

- The fire weather is the same over the whole window.

## Extending the model

<sup>*This model has several ways of being extended: a third place, another weather series, a fuller fire (crown fire, spotting), and a firefighting rule of your own. The tools that built the data are in `analysis/tools`, and the code is in `src/code.nls`.*</sup>

## Indigenous data and the land

Both worlds lie on Indigenous lands, and the model uses data about them. It follows the **CARE Principles for Indigenous Data Governance**: Collective Benefit, Authority to Control, Responsibility, and Ethics (Carroll et al. 2020; Global Indigenous Data Alliance).

**The data that concern Indigenous lands:**

- Indigenous Services Canada's *First Nations Location* points: each band's name and community location.

- The fire perimeters and the fuel, elevation and weather grids, which cover reserve lands and the nations' traditional territories.

**How the model uses them:**

- The First Nations locations are used only to name the communities in this section. They don't enter the simulation.

- The grids are used only to place and spread fire on the ground.

- No community-specific or traditional knowledge is used, and the model says nothing about territories or boundaries.

- Nothing in the model speaks for any nation. Its results are not findings about any community.

**Whose lands these are**, from the sources named:

- **Lytton:** the [Nlaka’pamux](https://www.nntc.ca/who-we-are). Lytton and Skuppah, two of the communities in this world, are members of the Nlaka’pamux Nation Tribal Council. The dataset also places Cook's Ferry, Kanaka Bar, Lower Nicola, Nicomen, Nooaitch, Shackan, and Siska in this world; they are named here as the dataset names them.

- **North Shore:**
  - the [Sḵwx̱wú7mesh](https://www.squamish.net/) (Squamish Nation), most of whose community lives on the North Shore;
  - the [Tsleil-Waututh Nation](https://twnation.ca/), People of the Inlet, whose territory centers on Burrard Inlet;
  - the [xʷməθkʷəy̓əm](https://www.musqueam.bc.ca/) (Musqueam), whose territory is what is now Vancouver and the surrounding areas, along this world's southern edge.

The names are the ones provided by the nations' own websites. Place names in the model are the current ones. Indigenous place names will be added, with the current name once, when they come from a source.

---

### Land acknowledgement

**As an individual living and working out of Mesa, Arizona, I recognize the land of the [Akimel
O'odham](https://www.gilariver.org/) and [Pipatsje](https://www.srpmic-nsn.gov/) people, as well as the ongoing colonization and displacement of Indigenous
people around the world and the theft of their lands.**

**I reject any state authority to claim ownership over these, or any, lands -- and argue that Indigenous sovereignty predates and supersedes any government jurisdiction.**

**I commit myself to actively working toward dismantling the systems of oppression that perpetuate
the colonization of Indigenous lands and the displacement of Indigenous peoples.**

**To support Indigenous self-determination in all forms, I personally advocate, in the US, for the
establishment of constitutionally defined federal autonomy for tribes, ending the government
status of "wardship" by granting reservations representation in both the House and Senate, and
abolishing the Bureau of Indian Affairs.**

---

## How to cite

Tuoti, T. (2026). *Heatwave fires, 1941 and 2021* (version 1.0.0) [NetLogo model]. GitHub: https://github.com/well-noted/heatwave-fires-abm.

Please also cite the article the model is built on:

Anderson, S. and Chartrand, S. M. (2026). Extreme North American heatwaves in 1941 and 2021 drove widespread but contrasting impacts. *Communications Earth & Environment* 7:856. doi:10.1038/s43247-026-04055-0

## Credits and references

**Sources for the model**

- Anderson, S. and Chartrand, S. M. (2026). Extreme North American heatwaves in 1941 and 2021 drove widespread but contrasting impacts. *Communications Earth & Environment* 7:856. doi:10.1038/s43247-026-04055-0 (CC BY-NC-ND 4.0).

- Forestry Canada Fire Danger Group (1992). *Development and Structure of the Canadian Forest Fire Behavior Prediction System*, Information Report ST-X-3.

- Wotton, B. M., Alexander, M. E., and Taylor, S. W. (2009). *Updates and Revisions to the 1992 Canadian Forest Fire Behavior Prediction System*, Information Report GLC-X-10.

- Van Wagner, C. E. (1987). *Development and Structure of the Canadian Forest Fire Weather Index System*, Forestry Technical Report 35.

- Van Wagner, C. E. and Pickett, T. L. (1985). *Equations and FORTRAN Program for the Canadian Forest Fire Weather Index System*, Forestry Technical Report 33.

- Van Wagner, C. E. (1977). *A Method of Computing Fine Fuel Moisture Content Throughout the Diurnal Cycle*, Information Report PS-X-69.

- Hersbach, H. et al. (2020). The ERA5 global reanalysis. *Quarterly Journal of the Royal Meteorological Society* 146: 1999-2049. doi:10.1002/qj.3803

**Data**

- **Weather:** ERA5 hourly time series (Hersbach et al. 2020), Copernicus Climate Change Service, CC BY 4.0. Contains modified Copernicus Climate Change Service information.

- **Elevation:** Copernicus DEM GLO-30, produced by DLR and Airbus, provided under COPERNICUS by the European Union and ESA.

- **Fuels, 2026 grid:** Canadian National FBP Fuel Type Layer 2026, Natural Resources Canada, Canadian Forest Service. Open Government Licence - Canada.

- **Fuels, 2014b pre-fire grid (internal use only, not distributed with the model):** Canadian Forest Service, National FBP Fuels grid version 2014b. Used under the CFS End-User Agreement for Digital Data.

- Canadian Forest Service. 2018. Canadian Wildland Fire Information System (CWFIS), Natural Resources Canada, Canadian Forest Service, Northern Forestry Centre, Edmonton, Alberta. http://cwfis.cfs.nrcan.gc.ca/ (the citation the agreement asks for).

- **Land cover:** ESA WorldCover 2021, CC BY 4.0 (c) ESA WorldCover project 2021.

- **Fires:** BC Wildfire Service historical fire perimeters and incident locations. Open Government Licence - British Columbia.

- **Stations:** Data Source: Environment and Climate Change Canada.

- **First Nations:** Indigenous Services Canada, First Nations Location (open.canada.ca), Open Government Licence - Canada.

Each data set has a dictionary file in the model's `data` folder.

**Indigenous data governance and the nations**

- Carroll, S. R., Garba, I., Figueroa-Rodríguez, O. L., Holbrook, J., Lovett, R., Materechera, S., Parsons, M., Raseroka, K., Rodriguez-Lonebear, D., Rowe, R., Sara, R., Walker, J. D., Anderson, J., and Hudson, M. (2020). The CARE Principles for Indigenous Data Governance. *Data Science Journal* 19: 43. doi:10.5334/dsj-2020-043 (CC BY 4.0).

- Global Indigenous Data Alliance, *The CARE Principles for Indigenous Data Governance*, https://www.gida-global.org/careprinciples (read 2026-11-16).

- Nlaka’pamux Nation Tribal Council, *Who We Are*, https://www.nntc.ca/who-we-are (read 2026-11-16).

- Squamish Nation, https://www.squamish.net/ (read 2026-11-16).

- Tsleil-Waututh Nation, https://twnation.ca/ (read 2026-11-16).

- Musqueam Indian Band, https://www.musqueam.bc.ca/ (read 2026-11-16).

**Software**

- NetLogo 7.0.4 (Wilensky 1999), Northwestern University.

- Logos modeling software, for the pictures marked as rendered by it: https://github.com/well-noted/Logos

## Copyright and license

Copyright 2026 Thomas Tuoti.

This model is free software: you can redistribute it and modify it under the terms of the GNU General Public License, version 3 or (at your option) any later version. It comes without any warranty. The data sets keep their own licenses, listed above.
