"""Read a window of a tiled GeoTIFF (Copernicus DEM COGs, ESA WorldCover) with tifffile for the
structure and zlib for the tiles, so no image-codec package is needed. Handles deflate (8) and no
compression (1), with no predictor (1), horizontal differencing (2) or the floating-point
predictor (3, TIFF Technical Note 3: byte planes, most significant first, differenced along the row).
Only the geographic (EPSG:4326) pixel-is-area grids these products use.
"""
import zlib

import numpy as np
import tifffile


class Grid:
    def __init__(self, path):
        self.tif = tifffile.TiffFile(path)
        p = self.tif.pages[0]
        self.page = p
        self.height, self.width = p.shape[:2]
        sx, sy, _ = p.tags[33550].value
        _, _, _, x0, y0, _ = p.tags[33922].value
        self.west, self.north, self.dx, self.dy = x0, y0, sx, sy
        self.dtype = np.dtype(p.dtype)
        self.tw, self.th = p.tilewidth, p.tilelength
        self.compression = int(p.compression)
        self.predictor = int(p.predictor)
        self.fh = self.tif.filehandle
        self.cache = {}

    def _tile(self, ti, tj):
        key = (ti, tj)
        if key in self.cache:
            return self.cache[key]
        across = (self.width + self.tw - 1) // self.tw
        k = ti * across + tj
        off, n = self.page.dataoffsets[k], self.page.databytecounts[k]
        self.fh.seek(off)
        data = self.fh.read(n)
        if self.compression == 8:
            data = zlib.decompress(data)
        elif self.compression != 1:
            raise ValueError(f"compression {self.compression} not handled")
        size = self.dtype.itemsize
        if self.predictor == 3:
            b = np.frombuffer(data, dtype=np.uint8).reshape(self.th, self.tw * size)
            b = np.cumsum(b, axis=1, dtype=np.uint8)
            b = b.reshape(self.th, size, self.tw).transpose(0, 2, 1)
            a = np.ascontiguousarray(b).view(self.dtype.newbyteorder(">")).reshape(self.th, self.tw)
            a = a.astype(self.dtype)
        else:
            a = np.frombuffer(data, dtype=self.dtype.newbyteorder("<")).reshape(self.th, self.tw).copy()
            if self.predictor == 2:
                a = np.cumsum(a, axis=1, dtype=self.dtype)
        self.cache[key] = a
        return a

    def value(self, row, col):
        ti, tj = row // self.th, col // self.tw
        return self._tile(ti, tj)[row % self.th, col % self.tw]

    def window(self, r0, r1, c0, c1):
        """Rows r0..r1-1 and columns c0..c1-1 as one array."""
        out = np.empty((r1 - r0, c1 - c0), dtype=self.dtype)
        for ti in range(r0 // self.th, (r1 - 1) // self.th + 1):
            for tj in range(c0 // self.tw, (c1 - 1) // self.tw + 1):
                t = self._tile(ti, tj)
                rr0, rr1 = max(r0, ti * self.th), min(r1, (ti + 1) * self.th)
                cc0, cc1 = max(c0, tj * self.tw), min(c1, (tj + 1) * self.tw)
                out[rr0 - r0:rr1 - r0, cc0 - c0:cc1 - c0] = t[rr0 - ti * self.th:rr1 - ti * self.th,
                                                               cc0 - tj * self.tw:cc1 - tj * self.tw]
        return out
