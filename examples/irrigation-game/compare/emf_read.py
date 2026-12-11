"""Minimal EMF reader: yields drawing primitives with colors (pens/brushes) and text, in logical coordinates."""
import struct, sys, collections


def read(path):
    b = open(path, "rb").read()
    pos = 0
    objs = {}
    cur = {"pen": None, "brush": None}
    prims = []
    texts = []
    pen_color = lambda o: o
    pos_pt = (0, 0)
    path_mode = False
    stock_pen = {}
    M = [1.0,0.0,0.0,1.0,0.0,0.0]
    stack = []
    def mul(A,B):  # row-vector convention: p' = p*A*B ; here returns A*B
        return [A[0]*B[0]+A[1]*B[2], A[0]*B[1]+A[1]*B[3], A[2]*B[0]+A[3]*B[2], A[2]*B[1]+A[3]*B[3], A[4]*B[0]+A[5]*B[2]+B[4], A[4]*B[1]+A[5]*B[3]+B[5]]
    def tp(p):
        return (p[0]*M[0]+p[1]*M[2]+M[4], p[0]*M[1]+p[1]*M[3]+M[5])
    while pos < len(b):
        t, s = struct.unpack_from("<II", b, pos)
        d = b[pos + 8: pos + s]
        if t == 33:
            stack.append((list(M), dict(cur)))
        elif t == 34:
            n, = struct.unpack_from('<i', d, 0)
            for _ in range(-n):
                if stack:
                    M, c0 = stack.pop(); cur = c0
        elif t == 35:
            M = list(struct.unpack_from('<6f', d, 0))
        elif t == 36:
            X = list(struct.unpack_from('<6f', d, 0)); mode, = struct.unpack_from('<I', d, 24)
            if mode == 1: M = [1.0,0.0,0.0,1.0,0.0,0.0]
            elif mode == 2: M = mul(X, M)
            elif mode == 3: M = mul(M, X)
            elif mode == 4: M = X
        elif t == 95:  # EXTCREATEPEN
            ih, = struct.unpack_from("<I", d, 0)
            # offBmi, cbBmi, offBits, cbBits, then LOGPEN: style, width, brushstyle, color(COLORREF), hatch
            style, width, bstyle, col = struct.unpack_from("<IIII", d, 20)
            objs[ih] = ("pen", style & 0xFF, width, col & 0xFFFFFF, None)
        elif t == 38:  # CREATEPEN
            ih, style, wx, wy, col = struct.unpack_from("<IIiiI", d, 0)
            objs[ih] = ("pen", style, wx, col & 0xFFFFFF, None)
        elif t == 39:  # CREATEBRUSHINDIRECT
            ih, style, col, hatch = struct.unpack_from("<IIII", d, 0)
            objs[ih] = ("brush", style, 0, col & 0xFFFFFF, None)
        elif t == 37:  # SELECTOBJECT
            ih, = struct.unpack_from("<I", d, 0)
            if ih & 0x80000000:
                sid = ih & 0x7FFFFFFF
                if sid == 5:  # NULL_BRUSH
                    cur["brush"] = ("brush", 1, 0, None, None)
                elif sid == 8:  # NULL_PEN
                    cur["pen"] = ("pen", 5, 0, None, None)
                elif sid == 0:
                    cur["brush"] = ("brush", 0, 0, 0xFFFFFF, None)
                elif sid == 7:
                    cur["pen"] = ("pen", 0, 1, 0, None)
            elif ih in objs:
                o = objs[ih]
                cur[o[0]] = o
        elif t == 40:  # DELETEOBJECT
            pass
        elif t == 27:  # MOVETOEX
            pos_pt = tp(struct.unpack_from("<ii", d, 0))
            if path_mode:
                prims.append(("path_move", pos_pt, cur["pen"], cur["brush"]))
        elif t == 54:  # LINETO
            p = tp(struct.unpack_from("<ii", d, 0))
            prims.append(("lineto", pos_pt, p, cur["pen"], cur["brush"], path_mode))
            pos_pt = p
        elif t in (86, 87, 85, 88, 89):  # POLYGON16, POLYLINE16, POLYBEZIER16, POLYBEZIERTO16, POLYLINETO16
            bounds = struct.unpack_from("<iiii", d, 0)
            n, = struct.unpack_from("<I", d, 16)
            pts = [tp(struct.unpack_from("<hh", d, 20 + 4 * i)) for i in range(n)]
            prims.append(({86: "polygon", 87: "polyline", 85: "bezier", 88: "bezierto", 89: "polylineto"}[t], pts, cur["pen"], cur["brush"], path_mode, pos_pt))
            if t in (88, 89) and pts:
                pos_pt = pts[-1]
        elif t in (2, 3, 4, 5, 6):  # POLYBEZIER POLYGON POLYLINE ... (32-bit points)
            bounds = struct.unpack_from("<iiii", d, 0)
            n, = struct.unpack_from("<I", d, 16)
            pts = [tp(struct.unpack_from("<ii", d, 20 + 8 * i)) for i in range(n)]
            prims.append(({2: "bezier", 3: "polygon", 4: "polyline", 5: "bezierto", 6: "polylineto"}[t], pts, cur["pen"], cur["brush"], path_mode, pos_pt))
        elif t == 42:  # ELLIPSE
            r = struct.unpack_from("<iiii", d, 0)
            prims.append(("ellipse", r, cur["pen"], cur["brush"]))
        elif t == 43:  # RECTANGLE
            r = struct.unpack_from("<iiii", d, 0)
            prims.append(("rect", r, cur["pen"], cur["brush"]))
        elif t == 59:
            path_mode = True
        elif t == 60:
            path_mode = False
        elif t in (62, 63, 64):  # FILLPATH, STROKEANDFILLPATH, STROKEPATH
            prims.append(("endpath", t, cur["pen"], cur["brush"]))
        elif t == 84:  # EXTTEXTOUTW
            bounds = struct.unpack_from("<iiii", d, 0)
            gm, ex, ey = struct.unpack_from("<Iff", d, 16)
            rx, ry, nch, offs, opt = struct.unpack_from("<iiIII", d, 28)
            txt = d[offs - 8: offs - 8 + 2 * nch].decode("utf-16le", "replace")
            texts.append(tp((rx, ry)) + (txt, bounds))
        if s == 0:
            break
        pos += s
    return prims, texts, b


if __name__ == "__main__":
    prims, texts, b = read(sys.argv[1])
    print("header bounds", struct.unpack_from("<iiii", b, 8), "frame", struct.unpack_from("<iiii", b, 24))
    for t in texts:
        print("text", t[0], t[1], repr(t[2]))
    c = collections.Counter(p[0] for p in prims)
    print(c)
