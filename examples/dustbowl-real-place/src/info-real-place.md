# DUST BOWL ON A REAL PLACE: MORTON COUNTY, KANSAS

Wheat farm families on the High Plains in the 1930s: drought, dust storms, debt and the New Deal programs, on a real 12-mile square of Morton County, in the southwest corner of Kansas. The land, its soils and the farms' numbers come from the records. The wind takes soil from the plowed fields and lays it down downwind, and families that can no longer carry their debt leave.

## WHAT IS IT?

The 1930s on the Plains are remembered as the Dirty Thirties, the decade of the Dust Bowl. The model asks what the wind took from the plowed land of the High Plains in those years, where it went, and how that, with drought, wheat prices, debt and the New Deal programs, drove families to hold on, plow more, conserve or leave.

One tick is a month. One patch is a quarter of a quarter section of the Public Land Survey: 40 acres, a quarter of a mile on a side.

## HOW TO USE IT

1. Press `setup`. The county's land and soils are read, and 79 farm families (the white houses) claim and plow their first quarter sections.

2. Press `go`. The months run from January 1930; the run stops at December 1939 (`end-with-period?`).

3. Watch the map turn brown in the dry years, and the **Topsoil**, **Land use** and **Homesteads** plots.

The notes on the Interface say what each group of settings does. The main settings:

- **`data-period`**: the Dust Bowl decade (1930-39), or a decade without its drought to compare: the 1920s, or 2013-22.

- **`wind-record`**: whose wind blows: Dodge City's record of 1935, the Dust Bowl's own (the default), or of 2017.

- **`storm-wind-factor`**: how hard the wind blows on dust storm days, as a multiple of the month's mean wind. Raise it and more soil blows away.

- **`suspension-share`**: the share of the soil the wind lifts that rises as dust and leaves; the rest moves along the ground.

- **`soil-drying`**: how fast the soil dries after rain: by default with the coefficient every printing of the equation gives but one (see "How fast soil dries after rain" below).

- **`homesteads-paradigm`**: how families choose each August: by utility, satisficing, prospect theory, Q-learning, imitation of neighbors, the consumat approach or planned behavior.

- **The New Deal programs**: `aaa?`, `farm-credit?`, `soil-conservation?` and `shelterbelts?`, with `policy-years`.

## THINGS TO NOTICE

**The map.** Green is prairie grass. A plowed field shows its soil, dark brown on full topsoil and pale where it has blown away, under wheat that greens over the winter and turns gold by July. In a month of dust storms an amber haze lies over everything.

**When a family leaves.** Its house comes off the map. Its plowed fields are left untended: they turn **dark gray**, bare soil that nobody tends, and the patch where the house stood turns **near black**. The monitors count `homesteads` still farming and the `families left`.

![The map at the start and at the end of one run: 79 white houses at month 0; at month 120 the houses of the families that left are gone, their land dark gray and their house sites near black.](file:info/families-leave.png)

*Month 0 (left) and month 120 (right) of one run, in NetLogo's own view.*

**Settings.** `random-seed 1935`; every setting at its default (`wind-record` "Dodge City 1935", `soil-drying` "ten times faster (0.0162)", `end-with-period?` on); `show-wind?` off, since it only draws.

**What happened to the families.** Nine families left: three in 1934, one in 1935, three in 1937 and two in 1938. Their houses are gone from the month-120 map.

**What the colors mean.**

<table>
<tr><th style="background-color:#e8e8e8;color:#111111">On the map</th><th style="background-color:#e8e8e8;color:#111111">Means</th></tr>
<tr><td style="background-color:#f4f4f4;color:#111111">White house</td><td style="background-color:#f4f4f4;color:#111111">A family still farming</td></tr>
<tr><td style="background-color:#c9dfb4;color:#111111">Green</td><td style="background-color:#c9dfb4;color:#111111">Prairie grass</td></tr>
<tr><td style="background-color:#f0d9a0;color:#111111">Brown, gold</td><td style="background-color:#f0d9a0;color:#111111">A plowed field: its soil, under wheat</td></tr>
<tr><td style="background-color:#56565e;color:#ffffff">Dark gray</td><td style="background-color:#56565e;color:#ffffff">Abandoned land: the fields a family left</td></tr>
<tr><td style="background-color:#1c1a1a;color:#ffffff">Near black</td><td style="background-color:#1c1a1a;color:#ffffff">Where a family that left had its house</td></tr>
</table>

December 1939 had dust storms; their amber haze is left off the month-120 picture so that the colors read as this key gives them.

**The wind.** The arrow in the corner shows the wind.

**The plots.** **Dust storm days** sets the model's storm days beside Dodge City's record, and **Wheat yield** its harvests beside Kansas's. **August choices** shows what the families chose each year.

## THINGS TO TRY

- Run the 1930s, then set `data-period` to "1920-29 (control)" and run again. How many families leave, and how much soil blows?

- Turn on `soil-conservation?` and `shelterbelts?`, run the 1930s again with the same seed, and compare the **Topsoil** plot.

- Set `storm-wind-factor` to 1.5, then to 2.5. Nothing in the record says how hard the storms blew; this is the setting that moves the result most.

- Change `homesteads-paradigm` and see whether families who learn from their own harvests leave sooner than families who copy their neighbors.

## PICTURES

![The Morton County window over ten years: six frames, month 0 to month 120, from a run of this model. Native grass is green, plowed wheat gold, fields going back to grass pale green, abandoned bare soil dark gray, and the patches where a family that left had its house near black.](file:info/ten-years.gif)

*Ten model years from one run of this model in NetLogo 7.0.4, headless: `random-seed 1935`, every setting at its default (`wind-record` "Dodge City 1935", `soil-drying` "ten times faster (0.0162)", `end-with-period?` on), `show-wind?` off (it only draws), `soil-conservation?` and `shelterbelts?` off, 120 months. Each frame is the land use at that month (0, 24, 48, 72, 96 and 120), in the classes of the 3D view; the hills are shaded from the USGS elevation.*

![Two maps of the window at month 120 side by side: this run with the model's default settings, and a run with soil conservation and shelterbelts on. The legend is the same as above.](file:info/without-and-with-conservation.png)

*Month 120 of two NetLogo runs, both `random-seed 1935`, every setting at its default (`wind-record` "Dodge City 1935", `soil-drying` "ten times faster (0.0162)", `end-with-period?` on), `show-wind?` off (it only draws). Left: `soil-conservation?` and `shelterbelts?` off (the run above). Right: the same with both on. The two differ in those two switches only. In both runs 70 of the 79 families are still farming at the end.*

![The same land at month 120 drawn as a tilted surface with the elevation exaggerated, colored by land use.](file:info/tilt-3d.png)

*The month-120 land of the run above (switches off), tilted with the relief exaggerated.*

**The land in three dimensions**

![The land at month 0 (January 1930), month 60 (December 1934) and month 120 (December 1939): random-seed 1935, every other setting at its default, 3D view colored by land use.](file:info/dust-bowl-3d-over-time.png)

*Rendered by Logos modeling software*

![The month-120 land of that run seen from three sides by turning the 3D view: random-seed 1935, every other setting at its default.](file:info/dust-bowl-3d-angles.png)

*Rendered by Logos modeling software*

![A month with dust storms (December 1934, 8 days; the amber haze is on) beside a month without (August 1931): random-seed 1935, every other setting at its default.](file:info/dust-bowl-3d-storm-haze.png)

*Rendered by Logos modeling software*

## WHAT IS REAL

- **The land.** A 12-mile square of Morton County: townships 32 and 33 south, ranges 41 and 42 west of the sixth principal meridian, north of the Cimarron River around Richfield. A section is 4 by 4 patches and a quarter section 2 by 2. The survey is not quite square, so the patches are 38.6 to 40.5 real acres (`data/morton-plss.csv` names each patch's township, range, section and quarter).

- **Elevation**, from the U.S. Geological Survey's 3D Elevation Program: 998 to 1,089 m.

- **The soils**, from the Natural Resources Conservation Service's soil survey: for each patch the main soil at its middle, with its wind erodibility group and index, its land capability class, and the texture, organic matter, carbonate, depth and density of its surface horizon and of the horizon below. The commonest are Wagonbed, Richfield, Atchison and Ulysses.

- **The county's farms**, from the Censuses of Agriculture of 1930, 1935 and 1940: 393 farms in 1930, 475 in 1935 and 334 in 1940; land and buildings worth $21.85 an acre in 1930 and $8.10 in 1940; in 1934 more cropland failed (99,936 acres) than was harvested (75,877).

- **The days with rain** in each month at Elkhart, the weather station in the county, 1900 to 1939.

Each file in `data/` has a `.dictionary.toml` beside it with its source, the day it was fetched and its license. All of it is the work of U.S. government agencies and in the public domain.

## WHAT IS DRAWN, NOT RECORDED

- **The farms.** Who owned which quarter section in 1930 is not public data, so the families are drawn to fit the census: as many as the window's share of the county's farms (79), each with the county's average cropland (3 quarter sections), sited at random on land the soil survey rates fit for crops. **No family, farm or owner in this model is a real one.**

- **The wind.** No wind speeds were recorded in Morton County in the 1930s. The wind here is Dodge City's, about 180 km to the northeast: each calendar month's mean speed, the spread of its speeds and the directions of its strong winds. `wind-record` picks the record of 1935 (the default; about four observations a day, so its counts of strong winds are small) or of 2017 (one an hour). *This wind was recorded at Dodge City. It shows what the wind did there, not what it did here.* Dodge City's spring of 1935 was windier than its spring of 2017: April's mean wind was 7.9 m/s against 6.8.

- **The dust storm days**: a year's count follows the rain of the three years before (Chepil, Siddoway and Armbrust 1963, fitted to Dodge City's record). What a storm day does to the land is worked out on the patches.

## HOW THE WIND TAKES AND LAYS DOWN SOIL

The wind's work is the **Revised Wind Erosion Equation** (RWEQ: Fryrear and others 1998; equations as in Fryrear, Chen and Lester 2001), written from the papers.

For each patch RWEQ gives the most soil the wind can carry over it and how quickly the wind fills, from the month's wind, rain and warmth, and from the patch's soil (its erodible fraction and crust, from texture), its cover (grass and wheat protect it), its ridges (listing) and its shelter (shelterbelts).

In symbols, for one patch and a period of at most 15 days. The most soil the wind can carry over a meter of width comes from the product of five factors:

![latex: x = \mathrm{WF}\cdot \mathrm{EF}\cdot \mathrm{SCF}\cdot K^{\prime}\cdot \mathrm{COG}](file:info/eq-rweq-x.png)

Here WF is the weather factor (wind, air density, soil wetness, snow cover), EF the erodible fraction of the soil, SCF its crust factor, K′ its roughness (ridges) and COG the crop and cover factor. Then:

![latex: Q_{\max} = 109.8\\,x, \qquad s = 150.71\\,x^{-0.3711}](file:info/eq-rweq-qmax.png)

Here Qmax is the most soil the wind can carry, in kg per meter of width, and `s` is the critical field length in meters. Over uniform ground, the soil carried a distance `d` downwind of the field's edge is:

![latex: Q(d) = Q_{\max}\left(1 - e^{-(d/s)^{2}}\right)](file:info/eq-rweq-q.png)

The model then carries the soil from patch to patch along the wind. Over bare ground the wind picks soil up until it is full; where it reaches grass, wheat or shelter it can carry less and lays the rest down. So a plowed field loses soil and the grass downwind of it gains it, and a field that gains soil has its wheat buried (`drift`). Carrying the soil from patch to patch is this model's own extension of RWEQ, which is published for one field of uniform ground.

- Each month the ordinary wind blows on the days without a dust storm, with the month's spread of speeds and directions.

- On dust storm days the wind is `storm-wind-factor` times the month's mean, from one direction drawn from the month's wind rose.

- A share of what the wind lifts (`suspension-share`, an assumption) goes into the air as dust: the dust clouds. The rest moves along the ground.

- `topsoil` is the share of the surface horizon that is left, from 0 to 1. A topsoil of 1 weighs the horizon's depth times its density: 110 to 500 kg for each square meter, about 220 on average (surface horizons here are 13 to 20 cm thick). As it wears away, the soil at the surface becomes more like the horizon below. Where soil is laid down, `topsoil` can pass 1.

- Every kilogram is accounted for: what the wind took is laid down on another patch, carried out of the area, or lifted as dust (`wind-account`, and the reporter `wind-balance`, which stays at zero but for rounding).

Worn soil blows more because its subsoil comes up, and abandoned fields blow because they are bare.

## HOW FAST SOIL DRIES AFTER RAIN

RWEQ sets how wet the soil is by how much of a period's rain the sun can evaporate again (its equations 4 and 5). Fryrear, Chen and Lester (2001), the paper this model takes its equations from, print the coefficient of that evaporation as 0.00162. The model uses 0.0162 by default, ten times more, so soil dries ten times faster after rain; `soil-drying` "as printed (0.00162)" is the other choice.

- **Every other printing gives 0.0162.** Jarrah, Mayel, Tatarko, Funk and Kuka (2020), a review of wind erosion models with an author from the USDA's wind erosion unit, and the RWEQ studies since print the same equation with 0.0162. None but the 2001 paper prints 0.00162.

- **The physics gives about 0.0162.** The equation has the form of Hargreaves's radiation formula, whose coefficient is 0.0135: 0.0162 is that times 1.2, and 0.00162 is a tenth of it.

- **The check against the weather here agrees.** At Garden City, Kansas, the equation evaporates 130 mm in April and 183 mm in May with 0.0162, and 13 and 18 mm with 0.00162. A pan of water there loses 208 and 268 mm in those months, and land loses roughly half to most of what a pan does.

- **The original was not checked.** Samani and Pessarakli (1986), where the equation comes from, was not available, so whether its coefficient is 0.0162 or 0.0135 is not settled. Either is about ten times the printed one.

The sources are in the references below; the full evidence is in the model's ODD description (Soil drying).

## THINGS TO KNOW

- **The storm days' wind is counted twice over, a little.** The month's ordinary wind takes its speeds from all the month's hours, the strongest among them; the storm days then blow a steady strong wind besides.

- **Listing ridges** are laid across the wind that does the damage by the wind data (north and south). Against a wind from another heading they protect less than half.

- **`debt-tolerance`** was fitted before the model was placed here, on 25 farms with land at $15 an acre, so that about 80% of the families stay. That fit is not this place's: land here is worth what the census says ($21.85 an acre), so the same debt weighs less, and there are 79 farms.

- **The AAA's allotment** takes whole quarter sections out of wheat, so up to three patches more than the limit asks.

- **The numbers are not calibrated.** RWEQ was fitted to fields in the 1990s; how much soil a 1930s storm took from Morton County's fields is not known well enough to check it against. The model's README says what was compared and what came out.
