# Mobile companion slider colors

The phone companion uses the same control color as the desktop for its speed and model
sliders: the default light and dark themes' `control` (`#2f7f78` and `#6cc4bb`).

A model slider that the model's code colors with a `; @widget-color <variable> <color>` line
(see [widget-colors.md](widget-colors.md)) uses that color instead: a NetLogo color name, a NetLogo
color number, or `#rrggbb`. A name or number becomes the theme's shade of that color, a
`var(--wc-<name>)` that the phone's stylesheet defines in a light and a dark shade, and a hex is
used as given. Other slider behavior is unchanged, and a slider whose bounds are reporters (typed
in a box instead of dragged) has no bar to color.

The phone keeps its own copy of the 14 shades and of the control colors, because it is a separate
page with its own stylesheet. `app/tests/mobilewidgetcolors.test.ts` fails if they drift from the
desktop's (`app/src/styles.css`) or from the default themes (`app/src/themes.ts`).
