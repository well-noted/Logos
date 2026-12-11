# HOW THE FAMILIES, THE MONEY AND THE PROGRAMS WORK

These rules were written first for a homestead on an abstract grid of 40-acre patches, then placed the model on Morton County. Where this part and the part above differ, the part above rules: it says what the real place changes.

## Background

Most homesteaders of the time farmed under the belief that "rain follows the plow". A drought in the 1890s was followed by a wet period into the 1920s; then drought hit the region in the 1930s.

- **Wheat farms** spread over the grassland in "the great plow-up".

- **Rain** fell 15 to 25% short of normal and stayed below average for almost a decade, and varied from year to year.

- **Dust storms** eroded the soil and covered everything; farm animals suffocated, and people died of "dust pneumonia". In 1934 one storm carried dust as far as New York and Washington, DC, 2,000 miles away.

- **Wheat prices** doubled during the First World War and fell afterward, from about $1.00 a bushel in 1930 to $0.25 in 1931.

- **Debts** grew, and as people moved away the banks left the land unmanaged.

Regular rain returned by the end of 1939. For more, see Ken Burns's documentary *The Dust Bowl* (PBS, 2012).

## One month, step by step

![One month, step by step: the model's go procedure drawn as a flowchart from its code. Settings: model defaults (the flowchart is the same for any seed).](file:info/dust-bowl-one-month-flowchart.png)

*Rendered by Logos modeling software*

### Setup

The first wave of homesteaders: each claims land and plows it, `initial-farm-size` quarter sections (3 here, 480 acres, as wheat farms had grown to by 1930 in the plow-up of the 1920s), with a mortgage of $800 a quarter. Prairie is green.

### Data

The model reads its data at setup from the files in `dustbowl-data`, by their paths relative to the model, with NetLogo's own `csv` extension. Setup keeps what it read and reads the files again only when `data-period` changes. Each file's citation and retrieval date are in its `.dictionary.toml`.

- `dust_bowl_weather_daily_1930s.csv`: daily rain and maximum temperature, 1930-1939, at Dodge City, Ashland, Cimarron and Hugoton (NOAA GHCN-Daily, retrieved 2026-10-27).

- `ghcnd_baseline_1900_1929.csv`: the same stations, 1900-1929 (NOAA GHCN-Daily, retrieved 2026-10-28): the normal rain and heat of each month before the drought, and the 1920s.

- `ghcnd_recent_2013_2022.csv`: the same stations, 2013-2022, with Dodge City's wind speeds (NOAA GHCN-Daily, retrieved 2026-10-28).

- Each daily weather file has two monthly files beside it, which the model reads: `<file>.station-months.csv` (each station's rain in each month) and `<file>.months.csv` (the stations' mean maximum temperature, and wind where recorded). Each one's dictionary cites its daily file and says how it was summed.

- `kansas_wheat_history_1866_2023.csv`: Kansas's acres planted and harvested, yield and price received each crop year (USDA NASS Kansas Field Office, *Kansas Wheat History*, 2023).

- `dodge_city_dust_storms_1924_1961.csv`: dust storm days at Dodge City each year (Chepil, Siddoway and Armbrust 1963, Table 1).

- `fred_cpiaucns_1913_2026.csv`: the Consumer Price Index (BLS, via FRED), to deflate modern prices.

- `census_county_population_kansas_1900_1990.csv`: every Kansas county's population at each census (U.S. Census Bureau), to compare with the families that stay.

- `farm_mortgage_interest_rates.csv`: the average interest rate on farm mortgages each year, and the Federal Land Banks' from 1933 (Federal Reserve FEDS 2013-33; Federal Reserve Bank of Kansas City, Agricultural Credit Survey, for Kansas in 2013-22; earlier years from three documented averages, interpolated; the file's dictionary gives each year's basis).

### The decade

`data-period` picks the decade whose recorded weather drives the model: the Dust Bowl, "1930-39 (Dust Bowl)", or a control, "1920-29 (control)" (the decade before, from the 1900-1929 file) or "2013-22 (control)" (the latest complete decade). The years shown follow it.

### Weather

With `rain-source` at "recorded (data)" (the default), each month's rain is the period's recorded rain (the mean of the stations' monthly totals) and its heat the recorded mean daily maximum temperature. With "normal with drought (sliders)", and after the period, each month gets its 1900-1929 normal rain, reduced by `drought-severity` and varied at random by `rain-variability`, and its normal heat.

With `wind-source` at "recorded (data)" (the default), each month's windiness is its measured mean wind speed against the year's mean: the month itself in the 2013-22 period, and otherwise Dodge City's 2013-2022 mean for that calendar month, since no wind speeds were recorded here before. With "seasonal sliders", `storm-chance-winter`, `storm-chance-spring`, `storm-chance-summer` and `storm-chance-fall` set each season's windiness instead. The windiness spreads the year's dust storm days over its months and scales the month's wind.

### Wheat

Winter wheat is sown in September, greens over the winter, ripens to amber by June and is harvested in July. A field's harvest follows its topsoil and its spring (March to June) moisture, and a field buried by drifting soil gives less.

### Money

The crop sells at Kansas's price received for its crop year (the Kansas marketing season begins in June), or at `fixed-wheat-price` with `price-source` at "slider". `control-prices` picks whose prices: "the period's own", or the 1930s' or the 1920s' for the same year of the decade.

Prices after 1941 are deflated to 1930 dollars with the Consumer Price Index, since the model's costs are those of around 1930. Modern yields and costs are not modeled, so modern prices alone leave 1930s farms far short.

The crop pays the year's costs (each acre farmed, the family's living, interest on debt), and the rest pays down debt. Interest, with `interest-source` at "recorded (data)" (the default), is the year's average farm mortgage rate: 6.1% to 6.4% in the 1920s, falling from 6.1% in 1933 to 5.4% in 1939 (the private lenders' average), and Kansas's own 4.5% to 5.8% in 2013-22; or `interest-rate` with "slider". The rates are of their own time, not deflated, so in the 2013-22 control they are charged on debts in 1930 dollars, an approximation.

### Plowing more, or less

Every August each family chooses:

- **expand**: borrow to plow another quarter section within `farm-radius` patches of its house;

- **hold**: keep its fields;

- **retire**: let its most worn quarter section go back to grass;

- **conserve**: once the Soil Conservation Service offers it, keep its fields and list them against the wind.

Its behavior paradigm (`homesteads-paradigm`) makes the choice: from the options' utilities (next year's income counted up to the family's target, less `debt-aversion` times its debt against its land), by learning from what its choices earned, or by copying neighbors. Cheap wheat leaves families short of their target, so more land is worth more to them. A house's size shows how much land it plows.

### Leaving

After the harvest, the chance that a family leaves rises with its debt against the value of its land: half would leave in a year at a debt load of `debt-tolerance`. When a family leaves, its house comes off the map, its plowed fields are left untended (bare, with no grass coming back: dark gray on the map), and the patch where its house stood is drawn near black. A field it had already retired goes on going back to grass. No new family takes its place.

### Soil

The wind's work is described above. Grass rebuilds topsoil slowly where nobody plows (`restore-rate`, a percent of the missing topsoil a year).

### Dust storms

Counted in days, as the Weather Bureau did. Chepil, Siddoway and Armbrust (1963) found that a year's dust storms at Dodge City follow the climate of the three years before. Fitted to their counts against the stations' rain, a year's dust storm days are about 654 times the square of the last 36 months' rain shortfall (1 less their rain as a share of normal): near none in a normal decade, about 50 a year a third below normal. The days are spread over the months by windiness cubed, as wind erosion grows with the cube of the wind's speed. `dust-storm-intensity` scales the days: 50 is the fitted level.

In a month with dust storms, the storm days run together as one storm. The wind blows from a direction drawn from the month's wind rose (or from `wind-from`, in degrees, 0 from the north, with `wind-source` at "seasonal sliders"), give or take 20 degrees, shown by the vane in the view's corner. Patches send what the storm lifts up as dust clouds, which blow downwind a patch at a time, dropping part of their soil at each step, most where grass or wheat slows the wind. Soil that settles on a field buries the wheat (sandy on the map) until it is plowed in after the harvest. Dust blown past the edge, or still in the air at the end of the day, is carried off (a monitor counts it).

With `show-wind?` on, the view is redrawn at each step of the wind so the dust can be watched; it slows the model, and BehaviorSpace runs ignore it. Each patch's `wind-x` and `wind-y` hold the storm's wind there, for drawing it; they change nothing in the model's results.

### Checking against the record

The **Dust storm days** plot shows Dodge City's recorded days beside the model's (1924-1961), and the **Wheat yield** plot Kansas's recorded yield beside the model's. Kansas's yields are statewide, the wetter east included, so the southwest's were lower. The **Homesteads** plot shows Morton County's population at the censuses at the start and end of the period, scaled to the families at the start; population counts every resident, not only farm families.

### Comparing paradigms

The experiment "Homesteads paradigm tournament" runs every paradigm with matched seeds, so their trajectories can be compared.

### Values to check

- The dust storm fit uses 1924-1939, the same years the 1930s and 1920s periods run, so it is a calibration, not a test; 1940-1961 in the record could test it with more weather data. The 2013-22 period starts with normal rain before it, as the data has no earlier months.

- The farm economics (yield, costs, land and loan, living costs) are round figures for western Kansas around 1930, set at the top of `setup`.

## THE NEW DEAL PROGRAMS

Four federal programs of the 1930s, each with its own switch, all off to begin with, so runs with and without each can be compared. The experiment "New Deal policies" runs every combination of the four on the same ten seeds.

`policy-years` says when they apply:

- **"historical years"** (the default): each from its historical month (in the control decades, as many years into the decade as it began into the 1930s), with shelterbelts planted only through 1942. This needs `end-with-period?` on, so the run ends with its decade (setup stops with a message otherwise).

- **"whole run"**: each from the run's first month to its last, with or without `end-with-period?`.

`interest-source` picks interest on debt, and farm credit's rate, from `farm_mortgage_interest_rates.csv` ("recorded (data)", the default) or from `interest-rate` and `farm-credit-rate` ("slider").

### The Agricultural Adjustment Act: `aaa?`

**In force:** from May 1933. The Supreme Court struck it down in January 1936 (*United States v. Butler*); the Soil Conservation and Domestic Allotment Act (1936) and the AAA of 1938 followed.

**What it did:** paid wheat farmers about 30 cents a bushel on 54% of their 1928-32 production for cutting their acreage 20%.

**In the model:** each family's base is the acres it farms at its first harvest under the program. Then it decides, once, whether to sign a contract, by its behavior paradigm (the same one it follows in August), from two utilities: signing (its wheat cut to its limit, plus the payment) and declining (farming on as it is). That year's income is what the decision learns from. One that declines is not paid and has no limit; the monitor "homesteads under AAA contract" counts those that signed.

Each July a family under contract is paid `aaa-rate` (30 cents a bushel) on `aaa-share` (54%) of its base production (USDA ERS): its base acres at its own average yield over its harvests before the program, as the AAA paid on each farm's 1928-32 production. In return it keeps its wheat acres `aaa-cut` (20%) below its base (Hurt), so it can't expand past that, and fields beyond it go back to grass.

After 1936 the model carries on the same payments and limit, which is an assumption, as no rate for the Plains was found.

### Farm credit: `farm-credit?`

**In force:** from May 1933 (Emergency Farm Mortgage Act).

**What it did:** the Federal Land Banks and the Land Bank Commissioner refinanced farm mortgages at lower rates.

**In the model:** each July, before the year's interest, a family decides whether to refinance with a Federal Land Bank. It does when the land banks' rate is below what it pays and its debt is at most half the value of its land, the most a land bank lent (Federal Farm Loan Act of 1916). From then on it pays the land banks' rate: with `interest-source` at "recorded (data)", the land banks' and the Land Bank Commissioner's average each year (4.5% in 1934, 3.7% from 1938; Federal Reserve), and with "slider", `farm-credit-rate` (4.5%). The monitor "homesteads refinanced" counts them. The Land Bank Commissioner's second mortgages and the foreclosure moratoriums are not modeled.

### Soil conservation: `soil-conservation?`

**In force:** from April 1935 (Soil Conservation Service).

**What it did:** emergency wind erosion programs paid farmers to list their fields against the wind, 20 cents an acre in 1936.

**In the model:** each August a family may choose a fourth option of its behavior paradigm, **conserve**: keep its fields and list them against the wind for the coming year. Its utility is what the program pays, `listing-payment` (20 cents an acre in 1936; Rothstein), less what the work costs, `listing-cost` (an assumption), plus the wheat that the topsoil it would keep is worth: half of what the wind took from its fields over the last twelve months, at the base yield and this year's price.

The imitation and social paradigms spread the practice from neighbor to neighbor, as the demonstration farms and the soil conservation districts did (Hansen and Libecap). Listed ridges cut what the wind takes from a field by RWEQ's roughness factor (about 6 cm of ridge across the wind halves it). Rain wears them down (Lyles and Tatarko), by `ridge-wear` (an assumption) for each normal month's rain.

### Shelterbelts: `shelterbelts?`

**In force:** planted each April, 1935 to 1942 (Prairie States Forestry Project).

**What it did:** planted more than 18,500 miles of tree rows across the Plains to break the wind.

**In the model:** each spring a family without a belt plants one to windward of its fields, with a chance of an eighth of `shelterbelt-share`, so that over the eight years about that share of them do. A belt cuts the wind by up to `belt-wind-cut` beside it, and by less farther off, to nothing at 20 times the trees' height (Agriculture and Agri-Food Canada). The trees grow `belt-growth` a year to `belt-height`. Southwest Kansas lay near the western edge of the Prairie States Forestry Project's zone, so `shelterbelt-share` is small (all four are assumptions).

### What the programs change

Monitors show what the programs paid this year, the fields listed and behind shelterbelts, and the families that chose to conserve last August. With every switch off, none of the programs acts, but the paradigms still have the fourth option: when conservation isn't offered, a family that picks it holds its fields instead, and the extra option can still change which random numbers a paradigm draws.

The model's README gives a run of the 1930s with soil conservation and shelterbelts on against one with them off, over 30 seeds each.

#
