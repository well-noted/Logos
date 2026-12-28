# Morton County, Kansas, 1886 to today

*Info-tab text for the real-place Dust Bowl model, as NetLogo Info markdown. Every claim names the
source in brackets, numbered as in "References" at the end. "(to verify)" marks what could not be
sourced yet. Short quotes only.*

## The place

Morton County is in the far southwest corner of Kansas, where Kansas, Colorado, and Oklahoma meet.
It was established on February 20, 1886 and organized on November 18, 1886, and the Cimarron Route of
the Santa Fe Trail crosses it [1]. The natural vegetation is short-grass prairie of blue grama and
buffalograss, with sand sagebrush and prickly pear in the sandy country along the Cimarron River [2].

**In the model:** the grass patches are this prairie; "topsoil" is the surface layer the grass held.

## Settlement and the wheat boom

Richfield, a trading post, was the first county seat; railroad building around 1913 led to the
founding of Elkhart, and a long dispute over the seat ended with Elkhart winning [1]. Across western Kansas, wartime demand for wheat, mechanized farm
machinery and, in the 1920s, falling wheat prices led to "millions of acres" of native grass being plowed [3].
Hurt's history of Kansas wheat farmers counts the change statewide: wheat grew from about 3.8 million acres in 1899 to 13.1 million
planted in 1929, and farmers in the southwestern counties "particularly contributed to the great plow up"
(Morton is one of the 25 counties of the survey he draws on); farms there averaged 283 acres by 1930 across Kansas, and the farm tractors and combines
that made it possible grew from 286 tractors in 1915 to 9,727 in 1930 in the survey area [15, pp. 72-73].
The county's own counts show the boom: 304 people in 1900, 1,333 in 1910, 3,177 in 1920 and 4,092 in
1930 [4]. Morton's own farm numbers, land in farms, and farm values for 1930, 1935, and 1940 are in the
Censuses of Agriculture; the model's `data/morton-county-census.csv` was read by hand from the 1935 and
1940 volumes' county tables (its dictionary gives the pages). The NASS archive page for the 1935 Kansas
volume lists six county tables (farms, land use, crops, farm size) [16].

**In the model:** the first wave of homesteads plows land in the 1920s' plow-up (`initial-farm-size`);
the price file is Kansas wheat's, not Morton's.

## The drought and the storms, 1931 to 1939

Western Kansas had known dry spells, but the drought that began in 1931 was worse than anyone could
remember, and four dry years left loose topsoil exposed to the wind [3]. On Black Sunday, April 14,
1935, a front with winds of about 60 miles per hour lifted topsoil into dust clouds hundreds of feet
high, and transport, schools, mills, and hospitals stopped [3]. A Kansas Historical Society archivist
writes that twenty deaths in Kansas were attributed to dust pneumonia and suffocation [5]. A National
Register nomination, citing Worster, says the most severe erosion in Morton County came between 1935
and 1938 [2].
The Dodge City record of dust-storm days (123 in 1937 in the model's file, from Chepil and others 1963)
is 100 miles from Morton, so it is a regional check, not Morton's own record [6].
Hurt reports that federal officials judged 78 percent of Morton County's land "highly susceptible" to wind
erosion in the early 1930s [15, pp. 74-75]; the model's soil-erodibility layer (the wind erodibility group) is the modern
counterpart of that judgment.

**In the model:** monthly rain and heat from the weather stations; dust-storm days from the three-year
rain shortfall; Black Sunday is not a scripted event, the model has no single day.

## Elkhart and Rolla

Elkhart, founded about 1913 with the railroad, is today's county seat [1]. Rolla's first post office opened in 1907
and the town was laid out in 1913; its population was 437 in 1930 and 284 in 1940, a 35% loss, a little smaller than the county's [17]
(Wikipedia's summary of the census and of Kansas Historical Society sources; the underlying sources were
not opened, so treat as to verify). Rolla appears in the Kansas Historical Society's Black Sunday
commentary only as the place in a photograph's caption [5]. Beyond that, what
happened in each town (businesses, schools, who left) was not sourced (to verify; the Morton County
Historical Museum in Elkhart exists [7], its holdings were not checked).

**In the model:** towns do not exist; families are the only people.

## Population loss

The Kansas census counts for Morton County fall from 4,092 in 1930 to 2,186 in 1940, 47% fewer, the largest drop
among Clark, Gray, Stevens, Haskell, and Morton counties in the file (the other four fell 15 to 31%) [4].
Kansas as a whole lost about 80,000 people over the decade, and 61% of its 1,851,024 people in 1930
lived on family farms [8]. Morton's count recovered to 2,610 in 1950 and 3,354 in 1960 [4]. Counts are
all residents, not farm families.

**In the model:** families leave when debt outgrows their land (`leave-chance`); the model's
departures are compared with the census change in relative terms, not as totals.

## The federal response

- **Land purchase.** Congress passed laws from 1932 allowing the government to buy land from farmers who "wanted out" [9].
  Under the National Industrial Recovery Act (1933) and the Emergency Relief Appropriations Act (1935)
  the purchases were first called Land Utilization Projects; the Bankhead-Jones Act of 1937 gave
  the Department of Agriculture custody [10][11]. In all about 11.3 million acres were held by the program, bought
  at an average of $4.40 an acre [12]; the Department of Agriculture's counsel adds that the Soil Conservation Service ran it
  from 1938 to 1954, that 2.6 million acres were acquired between 1938 and 1946, and that the whole cost $47.5 million [18].

- **Soil Conservation Service.** It managed the projects from 1938; the Secretary of Agriculture
  transferred them to the Forest Service in 1954 (19 Fed. Reg. 74, January 6, 1954, as the USDA counsel's primer cites it), and in 1960 about
  3.8 million acres, mostly on the Great Plains, were designated national grasslands (25 Fed. Reg. 5845, June 24, 1960) [18]. This settles
  1954 (one encyclopedia says 1953 [12]); the 1960 day is given as June 20 [10][12] and June 23 [19], so "June 1960" is used here. On the Cimarron grassland, the
  Tunnerville Work Center was the SCS's base for revegetating the "denuded prairie" [9]. Its advice
  to Kansas farmers: strip and contour farming, restored pasture, and windbreaks [3].
  The Soil Conservation Act followed Black Sunday in Kansas accounts [5]
  (its date, April 27, 1935, is from NRCS pages seen only as search results: to verify).

- **Agricultural Adjustment Administration.** The Agricultural Adjustment Act was approved May 12, 1933 [13][15].
  For wheat, Hurt describes a benefit payment of about 30 cents a bushel on 54 percent of a farm's 1928-32
  base production, paid for by a 30-cent processing tax announced July 9, 1933, in return for a pledge to reduce
  acreage by up to 20 percent, a cut not imposed in 1933 because drought ruined the crop [15, pp. 74-77]. Kansas wheat farmers had received
  $7.4 million in benefit checks by the end of 1933 and more than $93.1 million before the Supreme Court
  struck the Act down on January 6, 1936 (as a production control disguised as a tax); the Soil Conservation
  and Domestic Allotment Act, law on February 29, 1936, then paid farmers for planting soil-conserving crops [15, pp. 80-83]. The ERS history
  gives the same Act's May 12, 1933 approval and the 1936 Act's purpose [13]. These are the numbers behind
  the model's `aaa-rate` (30), `aaa-share` (54) and `aaa-cut` (20).

- **Listing and shelterbelts.** The model's listing payment and shelterbelts (the Prairie States
  Forestry Project) are from its own sources; their reach in Morton County is unknown (to verify).


**In the model:** switches for the AAA, farm credit, soil conservation, and shelterbelts; homesteads that
leave abandon their fields, and the model does **not** buy land: the buy-out is outside it.

## The Cimarron National Grassland

The Cimarron National Grassland, about 108,175 acres, is the only land in Kansas managed by the Forest Service,
and lies in Morton and Stevens counties [19] (the split between the two was not found). Its land is the land the federal government bought from failed farms
and rebuilt as grass; the National Grasslands were set up on June 20, 1960 from about 3.8 million acres
of former Land Utilization Projects [10][12]. The Forest Service's brochure records that the purchased
lands were "rejuvenated" by "the hard work of thousands" [9].

**In the model:** a later version can mark the buy-out with a land class "federal grass" (to verify the
parcel boundaries from the Forest Service's data before use).

## Recovery since

Kansas Historical Society: with effort and favorable weather the land recovered and Kansas again
became a major producer of food [3]. The Grassland is now managed by the Forest Service for wildlife, water conservation, livestock grazing, recreation and
mineral production [19]. Natural gas was found in the county in the 1950s [1].
Later farming change: in the 1950s and 1960s large-scale pumping and center-pivot irrigation opened new land
in southwest Kansas, and water-table declines of 100 feet or more followed in parts of it [20]
(not specific to Morton County: to verify county well records). The Conservation Reserve Program, created by the Food Security Act of 1985 and
enrolling farmland from 1986, aimed first at reducing erosion on highly erodible cropland [21]; Morton County's
enrollment is not sourced.

## What the model leaves out

Black Sunday as an event; people moving to other places and where they went (McLeman and others
review the evidence [14]); the Resettlement Administration's and Land Utilization Program's buying;
the Santa Fe Trail and the Ogallala; towns, schools, and railroads; cattle; the farms' real owners
and borders (starting farms are drawn to fit the census); and every personal story.

## References (accessed 2026-11-10)

1. Kansas Historical Society. "Morton County, Kansas." Kansapedia, created Feb 2010, modified Aug 2023. https://www.kansashistory.gov/kansapedia/morton-county-kansas/15320

2. Barry, John R., and Amanda K. Loughlin. National Register of Historic Places Registration Form, "Santa Fe Trail, Cimarron National Grassland Segment 3," listed April 3, 2013; cites Worster, *Dust Bowl: The Southern Plains in the 1930s* (Oxford University Press, 2004), 28 and 30. https://www.kansashistory.gov/resource/national_register/nominationsNRDB/Morton_sft_cimarron_national_grassland_segment3_NR.pdf

3. Kansas Historical Society. "Dust Bowl." Kansapedia, created June 2003, modified March 2016. https://www.kansashistory.gov/kansapedia/dust-bowl/12040

4. Forstall, Richard L. 1995. *Kansas: Population of Counties by Decennial Census, 1900 to 1990.* U.S. Bureau of the Census, March 27, 1995 (the project's file `census_county_population_kansas_1900_1990.csv`, from the Internet Archive's copy; read locally, not re-fetched).

5. Keckeisen, Katie. "Remembering Black Sunday, April 14, 1935." Kansas Public Radio, April 14, 2023. https://kansaspublicradio.org/commentaries/2023-04-14/remembering-black-sunday-april-14-1935

6. Chepil, W.S., F.H. Siddoway, and D.V. Armbrust. 1963. Climatic index of wind erosion conditions in the Great Plains. *Soil Science Society of America Proceedings* 27(4): 449-452 (the project's file `dodge_city_dust_storms_1924_1961.csv`, from its dictionary).

7. USDA Forest Service. *The Sea of Grass Auto Tour*, Cimarron National Grassland brochure (names the Morton County Historical Museum, Elkhart). https://www.fs.usda.gov/media/260131

8. Kansas Historical Society. "Kansas - 1930s." Kansapedia, created March 2009, modified July 2017. https://www.kansashistory.gov/kansapedia/kansas-1930s/11961

9. USDA Forest Service, as 7 (history section; Tunnerville Work Center).

10. Putz, Michelle. "More than meets the eye." USDA Forest Service, Rocky Mountain Region, August 16, 2024. https://www.fs.usda.gov/about-agency/features/more-meets-eye

11. USDA Forest Service. *National Grasslands Management: A Primer*, Appendix I, "Legislative History, Public Law 210, 75th Cong." (Bankhead-Jones Farm Tenant Act; the digest was read to Title I only). https://fs.usda.gov/grasslands/documents/primer/App_I_Pos_Legis_History.pdf

12. Moul, Francis. "National Grasslands." *Encyclopedia of the Great Plains*, University of Nebraska-Lincoln (no entry date shown). https://plainshumanities.unl.edu/encyclopedia/doc/egp.sr.039.html

13. Bowers, Douglas, Wayne D. Rasmussen, and Gladys L. Baker. 1984. *History of Agricultural Price-Support and Adjustment Programs, 1933-84.* USDA Economic Research Service, AIB-485 (catalog page only). https://www.ers.usda.gov/publications/41994

14. McLeman, Robert A., Juliette Dupre, Lea Berrang Ford, James Ford, Konrad Gajewski, and Gregory Marchildon. 2014. What we learned from the Dust Bowl: lessons in science, policy, and adaptation. *Population and Environment* 35(4): 417-440. https://doi.org/10.1007/s11111-013-0190-z (the project's copy; cited for the topic only, no page numbers).

15. Hurt, R. Douglas. "Prices, Payments, & Production: Kansas Wheat Farmers and the Agricultural Adjustment Administration, 1933-1939." *Kansas History* (Spring/Summer 2000), beginning p. 72 (pages as the spreads' headers number them; volume and issue not shown in the file read; page numbers of individual points are to the nearest two-page spread). https://www.kansashistory.gov/publicat/history/2000springsummer_hurt.pdf

16. USDA NASS. "1935 - Kansas - AgCensus," Census of Agriculture historical archive (page listing six county tables; the table PDFs were not opened). https://www.nass.usda.gov/publications/agcensus/archive/census-parts/1935-kansas

17. "Rolla, Kansas." Wikipedia (secondary; opened 2026-11-11). https://en.wikipedia.org/wiki/Rolla,_Kansas

18. Olson, Eric. *National Grasslands Management: A Primer.* USDA Office of the General Counsel, November 1997, pp. 6-7 and notes 10, 14, 15. https://www.fs.usda.gov/grasslands/documents/primer/NG_Primer.pdf

19. USDA Forest Service. "Cimarron National Grassland," Pike-San Isabel National Forests and Cimarron and Comanche National Grasslands, and "The National Grasslands Story." https://www.fs.usda.gov/r02/psicc/about-area/cimarron-national-grassland and https://www.fs.usda.gov/managing-land/national-forests-grasslands/national-grasslands/about-us

20. Buchanan, Rex C., B. Brownie Wilson, Robert R. Buddemeier, and James J. Butler, Jr. "The High Plains Aquifer." Kansas Geological Survey Public Information Circular 18, revised January 2015. https://www.kgs.ku.edu/Publications/pic18/

21. USDA Economic Research Service. *The Conservation Reserve Program: Economic Implications for Rural America*, AER-834 (year and authors not shown in the text read). https://ers.usda.gov/sites/default/files/_laserfiche/publications/41665/18594_aer834a_1_.pdf

Books named but **not used for any claim above** (catalog records only, via Open Library): Donald Worster, *Dust Bowl* (Oxford University Press, first published 1979); R. Douglas Hurt, *The Dust Bowl* (Nelson-Hall, 1981); Timothy Egan, *The Worst Hard Time* (Houghton Mifflin, 2006).
