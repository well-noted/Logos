# Moran's I on patch grids

`logos_landscape::morans_i` measures spatial autocorrelation for one value per
patch. It accepts `Neighborhood::Rook` (four edge neighbors) or
`Neighborhood::Queen` (eight edge and corner neighbors). Set wrapping on the
`Grid` with `grid.wrapping(true, true)` when the patch world wraps.

The statistic is

`I = (n / W) * (sum(wij * zi * zj) / sum(zi^2))`

where `zi` is a patch value minus the mean, and `W` is the number of directed
neighbor links. Missing patches are left out. A constant field has no defined
Moran's I.

For example, a 3 by 3 rook-neighbor checkerboard has `I = -1`: every neighbor
has the opposite deviation. A field containing `0, 1, ..., 8` row by row has
`I = 1/2` with non-wrapping rook neighbors.

Present patches that have no present neighbors still count in `n`. On a wrapping grid
narrower than three cells, distinct directions that reach the same cell each count as a link. It
is an error to give fewer than two patches with data, a constant field (including one whose
values are equal but not exactly representable, such as 0.1), or a grid with no pair of
neighboring patches with data. The statistic is Moran (1950) as in Cliff and Ord (1981).

## From the command line, notebooks and the assistant

The same function is the capability `analysis.morans_i`, so the assistant, the local API, MCP
and notebooks (`client.analysis_morans_i(...)` in Python) give the numbers this page describes, and
`logos analyze morans_i` prints them as JSON:

```powershell
logos analyze morans_i --json '{"width": 3, "height": 3, "values": [0, 1, 2, 3, 4, 5, 6, 7, 8]}'
```

`values` is one number per patch, row by row, with `null` for a patch without data;
`neighborhood` is `rook` (the default) or `queen`; `wrap_x` and `wrap_y` join the edges. The
call returns `i` and the number of `patches` with data. The example gives `I = 1/2`. The
errors above come back as an invalid-parameters error with the same words.
