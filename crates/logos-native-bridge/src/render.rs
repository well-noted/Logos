//! The view as pixels, the protocol's view frame: what NetLogo's `export-view` draws, from the
//! native engine's world. Patches, then the drawing layer, then links, then turtles in their
//! shapes (by breed in declaration order, the order NetLogo layers them, then by who), then
//! labels, all at the view's patch size, with smoothed edges as NetLogo draws them. A world
//! that wraps draws an agent across an edge on both sides.
//!
//! What is compared with NetLogo's own pictures, and how close they are, is in
//! `tests/view.rs`.

use logos_engine_native::eval::Perspective;
use logos_engine_native::world::{DrawEvent, LinkVar, PatchVar, TurtleVar};
use logos_engine_native::{Agent, AgentSet, BreedId, LinkKey, PatchId, Value, World};
use tiny_skia::{
    FillRule, IntSize, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform,
};

use crate::color;
use crate::model_file::{ModelFile, ViewSettings};
use crate::shapes::{Part, Piece, Shape, Shapes};
use crate::text::Font;

/// What drawing needs besides the world: the view's settings, the model's shapes and a font
/// for labels.
pub struct Renderer {
    pub settings: ViewSettings,
    pub shapes: Shapes,
    font: Option<Font>,
}

fn number(v: Result<Value, impl std::fmt::Debug>) -> f64 {
    match v {
        Ok(Value::Number(n)) => n,
        _ => 0.0,
    }
}

fn label_text(world: &World, v: Result<Value, impl std::fmt::Debug>) -> String {
    match v {
        Ok(Value::String(s)) => s.to_string(),
        Ok(other) => logos_engine_native::dump::dump(world, &other, false),
        Err(_) => String::new(),
    }
}

fn paint(rgba: [u8; 4]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
    p.anti_alias = true;
    p
}

/// A link line's dashes, in pixels, or `None` for a solid line.
fn dash(dashes: &[f32]) -> Option<StrokeDash> {
    let gaps: f32 = dashes.iter().skip(1).step_by(2).sum();
    if gaps <= 0.0 {
        return None;
    }
    StrokeDash::new(dashes.to_vec(), 0.0)
}

impl Renderer {
    pub fn new(file: &ModelFile) -> Renderer {
        Renderer::with_font(file, Font::system())
    }

    /// A renderer whose labels are drawn in `font` (a web page has no system fonts to read and
    /// gives its own), or not drawn without one.
    pub fn with_font(file: &ModelFile, font: Option<Font>) -> Renderer {
        Renderer {
            settings: file.view,
            shapes: Shapes::read(&file.nlogox),
            font,
        }
    }

    /// The view's size in pixels.
    pub fn size(&self, world: &World) -> (u32, u32) {
        let t = world.topology();
        let ps = world.patch_size().max(0.01);
        (
            ((f64::from(t.width()) * ps).round() as u32).max(1),
            ((f64::from(t.height()) * ps).round() as u32).max(1),
        )
    }

    /// The view as RGBA bytes, row by row from the top-left, with its width and height.
    pub fn render(
        &self,
        world: &World,
        drawing: Option<&Pixmap>,
        perspective: Perspective,
    ) -> (u32, u32, Vec<u8>) {
        let (width, height) = self.size(world);
        let mut pixmap = self.patches(world, width, height);
        if let Some(d) = drawing
            && d.width() == width
            && d.height() == height
        {
            pixmap.draw_pixmap(
                0,
                0,
                d.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        let view = View::new(world, width, height);
        self.links(world, &view, &mut pixmap);
        self.turtles(world, &view, &mut pixmap);
        if let Some(font) = &self.font {
            self.labels(world, &view, font, &mut pixmap);
        }
        let subject = perspective
            .subject()
            .filter(|a| world.agent_alive(*a))
            .and_then(|a| subject_point(world, &view, a));
        // The halo's radius is the subject's size, but a subject smaller than the view's
        // longer side over 43 gets that much more (measured from NetLogo 7.0.4's pictures of
        // worlds 21 to 61 patches across, `tests/view.rs`).
        let least = width.max(height) as f32 / 43.0;
        let radius = |size: f32| if size < least { size + least } else { size };
        match (perspective, subject) {
            (Perspective::Watch(_), Some((x, y, size))) => {
                halo(&mut pixmap, &view, (x, y), radius(size), true);
            }
            (Perspective::Follow(_) | Perspective::Ride(_), Some((x, y, size))) => {
                let center = center_on(&mut pixmap, &view, x, y);
                halo(&mut pixmap, &view, center, radius(size), false);
            }
            _ => {}
        }
        // The patches are opaque, so the colors need no un-premultiplying.
        (width, height, pixmap.take())
    }

    /// Draws what turtles drew since the last call into the drawing layer, which is made
    /// the view's size, clear, the first time.
    pub fn draw_into(&self, drawing: &mut Option<Pixmap>, world: &World, events: Vec<DrawEvent>) {
        if events.is_empty() {
            return;
        }
        let (width, height) = self.size(world);
        if drawing
            .as_ref()
            .is_none_or(|d| d.width() != width || d.height() != height)
        {
            *drawing = Pixmap::new(width, height);
        }
        let Some(pixmap) = drawing.as_mut() else {
            return;
        };
        let view = View::new(world, width, height);
        // As NetLogo 7.0.4 draws a line. One of width 1 or less is Java2D's, pixel for pixel,
        // from `java2d.rs` (coverage and blending measured as a black box). A wider one: each
        // end moves down to the nearest pixel center (`tests/pen_lines.rs`), so a line along a
        // row or a column lies on whole pixels and covers its outer pixel by 1 - (1 - e)^4 for
        // an exact share e; its round ends, and slanted wide lines, are antialiased here,
        // which still differs from Java's in single pixels. So do erasing lines and
        // link stamps, which aren't measured.
        let line =
            |pixmap: &mut Pixmap, a: (f64, f64), b: (f64, f64), rgba, w: f32, erase, pen: bool| {
                let snap = |v: f32| (v - 0.5).floor() + 0.5;
                let (x0, y0) = view.pixel(a.0, a.1);
                let (x1, y1) = view.pixel(b.0, b.1);
                let (x0, y0, x1, y1) = (snap(x0), snap(y0), snap(x1), snap(y1));
                let mut p = paint(rgba);
                if erase {
                    p.blend_mode = tiny_skia::BlendMode::Clear;
                }
                let bounds = view.copies(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
                if pen && !erase {
                    let (da, db) = (view.device(a.0, a.1), view.device(b.0, b.1));
                    let (width, height) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
                    let pixels = pixmap.pixels_mut();
                    for (ox, oy) in bounds {
                        let (ox, oy) = (f64::from(ox), f64::from(oy));
                        let ends = ((da.0 + ox, da.1 + oy), (db.0 + ox, db.1 + oy));
                        crate::java2d::pen_line(ends.0, ends.1, 0..height, |x, y, coverage| {
                            if x < 0 || y < 0 || x >= width || y >= height {
                                return;
                            }
                            let p = &mut pixels[(y * width + x) as usize];
                            let [r, g, b, a] = crate::stamp::over_straight(*p, rgba, coverage);
                            if let Some(c) = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, a)
                            {
                                *p = c;
                            }
                        });
                    }
                    return;
                }
                if w <= 1.0 && (x0 == x1 || y0 == y1) {
                    // Whole pixels, the ends' included.
                    let rect = tiny_skia::Rect::from_ltrb(
                        x0.min(x1) - 0.5,
                        y0.min(y1) - 0.5,
                        x0.max(x1) + 0.5,
                        y0.max(y1) + 0.5,
                    );
                    let Some(rect) = rect else { return };
                    p.anti_alias = false;
                    for (ox, oy) in bounds {
                        pixmap.fill_rect(rect, &p, Transform::from_translate(ox, oy), None);
                    }
                    return;
                }
                let mut pb = PathBuilder::new();
                pb.move_to(x0, y0);
                pb.line_to(x1, y1);
                let Some(path) = pb.finish() else { return };
                let stroke = Stroke {
                    width: java_width(w),
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                };
                for (ox, oy) in bounds {
                    pixmap.stroke_path(&path, &p, &stroke, Transform::from_translate(ox, oy), None);
                }
            };
        for event in events {
            match event {
                DrawEvent::Clear => pixmap.fill(tiny_skia::Color::TRANSPARENT),
                DrawEvent::Line {
                    from,
                    to,
                    color,
                    width,
                    erase,
                } if !erase && width > 1.0 => {
                    // A pen line wider than 1: round caps, as Java2D draws it.
                    let (da, db) = (view.device(from.0, from.1), view.device(to.0, to.1));
                    let (px0, py0) = view.pixel(from.0, from.1);
                    let (px1, py1) = view.pixel(to.0, to.1);
                    let wf = width as f32;
                    let rgba = color::rgba(&color);
                    // NetLogo draws it twice for each direction the world wraps in
                    // (measured: 1, 2 and 4 times in worlds that wrap in none, one or both).
                    let repeats = (1 + usize::from(view.wrap_x)) * (1 + usize::from(view.wrap_y));
                    let bounds = view.copies(
                        px0.min(px1) - wf,
                        py0.min(py1) - wf,
                        px0.max(px1) + wf,
                        py0.max(py1) + wf,
                    );
                    for (ox, oy) in bounds {
                        let (ox, oy) = (f64::from(ox), f64::from(oy));
                        let outline: Vec<(f64, f64)> = crate::java2d::round_cap_outline(
                            (da.0 + ox, da.1 + oy),
                            (db.0 + ox, db.1 + oy),
                            width,
                        );
                        let mask = crate::java2d::fill(&outline);
                        for _ in 0..repeats {
                            crate::stamp::blend(pixmap, &mask, rgba);
                        }
                    }
                }
                DrawEvent::Line {
                    from,
                    to,
                    color,
                    width,
                    erase,
                } => line(
                    pixmap,
                    from,
                    to,
                    color::rgba(&color),
                    width as f32,
                    erase,
                    width <= 1.0,
                ),
                DrawEvent::LinkStamp {
                    from,
                    to,
                    color,
                    thickness,
                    erase,
                } => {
                    let (dx, dy) = view.offset(from, to);
                    let to = (from.0 + dx, from.1 + dy);
                    let w = (thickness * view.ps) as f32;
                    line(pixmap, from, to, color::rgba(&color), w, erase, false);
                }
                DrawEvent::Shapes {
                    paths,
                    points,
                    color,
                    width,
                    fill,
                } => {
                    // As the gis extension draws (research into its source): once, with
                    // smoothed edges, flat line ends and cut corners.
                    let p = paint(color::rgba(&color));
                    let stroke = Stroke {
                        width: width as f32,
                        line_cap: LineCap::Butt,
                        line_join: LineJoin::Bevel,
                        ..Stroke::default()
                    };
                    if !fill {
                        // A stroked line: Java2D's butt caps and bevel joins, each vertex
                        // moved to the pixel center nearest it, a tie to the left
                        // on x and down on y (measured against NetLogo's drawing).
                        let rgba = color::rgba(&color);
                        // Odd widths (1, 3) sit on pixel centers moved half a pixel; even ones
                        // (2) on the pixel the vertex is in (measured on lines of width 1, 2 and 3).
                        let shift = if (width.round() as i64) % 2 == 1 {
                            0.5
                        } else {
                            0.0
                        };
                        for (rings, closed) in &paths {
                            let device: Vec<Vec<(f64, f64)>> = rings
                                .iter()
                                .map(|ring| {
                                    ring.iter()
                                        .map(|&(x, y)| {
                                            let (px, py) = view.pixel64(x, y);
                                            (
                                                (px + shift - 1e-9).floor() + 0.5,
                                                (py + shift - 1e-9).floor() + 0.5,
                                            )
                                        })
                                        .collect()
                                })
                                .collect();
                            let mask = crate::java2d::stroke_bevel_rings(&device, *closed, width);
                            crate::stamp::blend(pixmap, &mask, rgba);
                        }
                    }
                    let mut draw = |path: tiny_skia::Path| {
                        if fill {
                            pixmap.fill_path(
                                &path,
                                &p,
                                FillRule::Winding,
                                Transform::identity(),
                                None,
                            );
                        } else {
                            pixmap.stroke_path(&path, &p, &stroke, Transform::identity(), None);
                        }
                    };
                    for (rings, closed) in &paths {
                        if !fill {
                            continue;
                        }
                        let mut pb = PathBuilder::new();
                        for ring in rings {
                            for (i, &(x, y)) in ring.iter().enumerate() {
                                let (px, py) = view.pixel(x, y);
                                if i == 0 {
                                    pb.move_to(px, py);
                                } else {
                                    pb.line_to(px, py);
                                }
                            }
                            if *closed {
                                pb.close();
                            }
                        }
                        if let Some(path) = pb.finish() {
                            draw(path);
                        }
                    }
                    for &(x, y) in &points {
                        let (px, py) = view.pixel(x, y);
                        if let Some(circle) = PathBuilder::from_circle(px, py, width as f32) {
                            draw(circle);
                        }
                    }
                }
                DrawEvent::Image {
                    min,
                    max,
                    width,
                    height,
                    rgba,
                } => {
                    // Each cell a block of pixels, as Java draws a scaled picture by default.
                    let mut data = rgba.to_vec();
                    for px in data.as_chunks_mut::<4>().0 {
                        let a = u32::from(px[3]);
                        for c in &mut px[..3] {
                            *c = ((u32::from(*c) * a + 127) / 255) as u8;
                        }
                    }
                    let Some(image) =
                        IntSize::from_wh(width, height).and_then(|s| Pixmap::from_vec(data, s))
                    else {
                        continue;
                    };
                    let (x0, y0) = view.pixel(min.0, max.1);
                    let (x1, y1) = view.pixel(max.0, min.1);
                    let transform = Transform::from_row(
                        (x1 - x0) / width as f32,
                        0.0,
                        0.0,
                        (y1 - y0) / height as f32,
                        x0,
                        y0,
                    );
                    let image_paint = tiny_skia::PixmapPaint {
                        quality: tiny_skia::FilterQuality::Nearest,
                        ..tiny_skia::PixmapPaint::default()
                    };
                    pixmap.draw_pixmap(0, 0, image.as_ref(), &image_paint, transform, None);
                }
                DrawEvent::Stamp {
                    at,
                    heading,
                    size,
                    shape,
                    color,
                    erase,
                } => {
                    let shape = self.shapes.turtle(&shape);
                    let (cx, cy) = view.pixel(at.0, at.1);
                    let size_px = (size * view.ps) as f32;
                    let r = size_px / 2.0;
                    let center = ((at.0 - view.min_x) * view.ps, (view.max_y - at.1) * view.ps);
                    for (ox, oy) in view.copies(cx - r, cy - r, cx + r, cy + r) {
                        if erase {
                            draw_shape(
                                pixmap,
                                shape,
                                color::rgba(&color),
                                cx + ox,
                                cy + oy,
                                size_px,
                                heading as f32,
                                erase,
                            );
                            continue;
                        }
                        let placement = crate::stamp::Placement {
                            at: (center.0 + f64::from(ox), center.1 + f64::from(oy)),
                            size,
                            patch_size: view.ps,
                            heading,
                        };
                        let rgba = color::rgba(&color);
                        crate::stamp::stamp(pixmap, shape, rgba, &placement, |pixmap, part, _| {
                            let one = Shape {
                                name: String::new(),
                                rotatable: shape.rotatable,
                                parts: vec![part.clone()],
                            };
                            draw_shape(
                                pixmap,
                                &one,
                                rgba,
                                cx + ox,
                                cy + oy,
                                size_px,
                                heading as f32,
                                false,
                            );
                        });
                    }
                }
            }
        }
    }

    /// The patches' colors, each patch a block of pixels.
    fn patches(&self, world: &World, width: u32, height: u32) -> Pixmap {
        let t = world.topology();
        let (w, h) = (t.width() as usize, t.height() as usize);
        let ps = world.patch_size().max(0.01);
        let colors: Vec<[u8; 4]> = (0..world.patch_count())
            .map(|i| color::rgba(&world.get_patch(PatchId(i as u32), PatchVar::Pcolor)))
            .collect();
        // Which patch column and row each pixel is in.
        let column: Vec<usize> = (0..width)
            .map(|x| ((f64::from(x) / ps) as usize).min(w - 1))
            .collect();
        let mut data = vec![0u8; width as usize * height as usize * 4];
        for y in 0..height as usize {
            let row = ((y as f64 / ps) as usize).min(h - 1);
            let line = &mut data[y * width as usize * 4..(y + 1) * width as usize * 4];
            for (x, px) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let c = colors[row * w + column[x]];
                *px = [c[0], c[1], c[2], 255];
            }
        }
        Pixmap::from_vec(
            data,
            IntSize::from_wh(width, height).expect("a view is not empty"),
        )
        .expect("the buffer has the view's size")
    }

    /// Links in their shapes (each line of the shape, with its dashes, and on a directed link
    /// the shape's indicator), by breed in declaration order. As NetLogo 7.0.4 draws them,
    /// measured from its pictures (`tests/view.rs`): a line is the link's thickness wide (at
    /// least a pixel), with flat ends if it is a solid middle line, else round ones; a shape's line lies its offset times the line's width
    /// in pixels from the middle, in patches; dashes are in pixels, whatever the thickness. The
    /// indicator's tip is two thirds of the end turtle's size short of it, and the indicator
    /// is about two patches across on a thin link, more on a thick one (fitted to pictures at
    /// patch sizes 10 to 30); its lines are as wide as the link's.
    fn links(&self, world: &World, view: &View, pixmap: &mut Pixmap) {
        let mut links: Vec<(u16, LinkKey)> = world
            .members(&AgentSet::Links)
            .into_iter()
            .filter_map(|a| match a {
                Agent::Link(k) => Some((view.breed_order(k.breed), k)),
                _ => None,
            })
            .collect();
        links.sort_by_key(|(order, _)| *order);
        for (_, key) in links {
            let get = |var| world.get_link(key, var);
            if matches!(get(LinkVar::Hidden), Ok(Value::Boolean(true))) {
                continue;
            }
            let (Some(a), Some(b)) = (world.turtle_xy(key.end1), world.turtle_xy(key.end2)) else {
                continue;
            };
            let rgba = get(LinkVar::Color).map_or([0, 0, 0, 255], |c| color::rgba(&c));
            let thickness = number(get(LinkVar::Thickness));
            let width = (thickness * view.ps).max(1.0) as f32;
            let shape = match get(LinkVar::Shape) {
                Ok(Value::String(s)) => self.shapes.link(&s.to_ascii_lowercase()),
                _ => self.shapes.link("default"),
            };
            // The shorter way across a wrapping world.
            let (dx, dy) = view.offset(a, b);
            let (x0, y0) = view.pixel(a.0, a.1);
            let (x1, y1) = (x0 + (dx * view.ps) as f32, y0 - (dy * view.ps) as f32);
            let length = (x1 - x0).hypot(y1 - y0);
            // Along the link, and to its right looking from its first end.
            let (ux, uy) = if length > 0.0 {
                ((x1 - x0) / length, (y1 - y0) / length)
            } else {
                (0.0, -1.0)
            };
            let (rx, ry) = (-uy, ux);
            for line in shape.lines.iter().filter(|l| l.visible) {
                let (offset, dash) = (line.offset, dash(&line.dashes));
                let o = offset * view.ps as f32 * width;
                let (ax, ay) = (x0 + rx * o, y0 + ry * o);
                let (bx, by) = (x1 + rx * o, y1 + ry * o);
                let mut pb = PathBuilder::new();
                pb.move_to(ax, ay);
                pb.line_to(bx, by);
                let Some(path) = pb.finish() else { continue };
                // A solid middle line has flat ends; the others, round ones.
                let line_cap = if offset == 0.0 && dash.is_none() {
                    LineCap::Butt
                } else {
                    LineCap::Round
                };
                let stroke = Stroke {
                    width,
                    line_cap,
                    dash,
                    ..Stroke::default()
                };
                let pad = width / 2.0;
                let copies = view.copies(
                    ax.min(bx) - pad,
                    ay.min(by) - pad,
                    ax.max(bx) + pad,
                    ay.max(by) + pad,
                );
                for (ox, oy) in copies {
                    pixmap.stroke_path(
                        &path,
                        &paint(rgba),
                        &stroke,
                        Transform::from_translate(ox, oy),
                        None,
                    );
                }
            }
            let Some(indicator) = &shape.indicator else {
                continue;
            };
            if !world.link_directed(key) || length <= 0.0 {
                continue;
            }
            let end_size = number(world.get_turtle(key.end2, TurtleVar::Size)) * view.ps;
            let back = (end_size * 2.0 / 3.0) as f32;
            let (tx, ty) = (x1 - ux * back, y1 - uy * back);
            let ps = view.ps as f32;
            let size = 2.0 * ps + 1.5 + thickness as f32 * ps * (3.4 + 0.09 * ps);
            let heading = ux.atan2(-uy).to_degrees();
            let r = size / 2.0 + width;
            for (ox, oy) in view.copies(tx - r, ty - r, tx + r, ty + r) {
                draw_shape_with(
                    pixmap,
                    indicator,
                    rgba,
                    (tx + ox, ty + oy),
                    size,
                    heading,
                    (width, LineCap::Butt),
                    false,
                );
            }
        }
    }

    fn turtles(&self, world: &World, view: &View, pixmap: &mut Pixmap) {
        let mut turtles: Vec<(u16, logos_engine_native::Who)> = world
            .members(&AgentSet::Turtles)
            .into_iter()
            .filter_map(|a| match a {
                Agent::Turtle(w) => Some((
                    view.breed_order(world.turtle_breed(w).unwrap_or(BreedId::TURTLES)),
                    w,
                )),
                _ => None,
            })
            .collect();
        turtles.sort_by_key(|(order, _)| *order);
        for (_, who) in turtles {
            let get = |var| world.get_turtle(who, var);
            if matches!(get(TurtleVar::Hidden), Ok(Value::Boolean(true))) {
                continue;
            }
            let rgba = get(TurtleVar::Color).map_or([0, 0, 0, 255], |c| color::rgba(&c));
            let shape_name = match get(TurtleVar::Shape) {
                Ok(Value::String(s)) => s.to_ascii_lowercase(),
                _ => "default".into(),
            };
            let shape = self.shapes.turtle(&shape_name);
            let (x, y) = (number(get(TurtleVar::Xcor)), number(get(TurtleVar::Ycor)));
            let size = number(get(TurtleVar::Size)) * view.ps;
            let heading = number(get(TurtleVar::Heading));
            let (cx, cy) = view.pixel(x, y);
            let r = (size / 2.0) as f32;
            for (ox, oy) in view.copies(cx - r, cy - r, cx + r, cy + r) {
                draw_shape(
                    pixmap,
                    shape,
                    rgba,
                    cx + ox,
                    cy + oy,
                    size as f32,
                    heading as f32,
                    false,
                );
            }
        }
    }

    fn labels(&self, world: &World, view: &View, font: &Font, pixmap: &mut Pixmap) {
        let px = self.settings.font_size as f32;
        for i in 0..world.patch_count() {
            let id = PatchId(i as u32);
            let text = label_text(world, Ok::<_, ()>(world.get_patch(id, PatchVar::Plabel)));
            if text.is_empty() {
                continue;
            }
            let rgba = color::rgba(&world.get_patch(id, PatchVar::PlabelColor));
            let (pxcor, pycor) = world.topology().patch_coords(id);
            let (cx, cy) = view.pixel(f64::from(pxcor), f64::from(pycor));
            // Right-aligned at the patch's right edge, on the patch's lower edge.
            let right = cx + (view.ps / 2.0) as f32;
            let bottom = cy + (view.ps / 2.0) as f32;
            font.draw(pixmap, &text, px, right, bottom, true, rgba);
        }
        // A link's label ends at its middle, or on a directed link three quarters of the way
        // to its second end and a patch to the right, with its baseline there, or 0.3 of the
        // font's size above it where patches are more than 4/3 of the font's size (measured
        // from NetLogo 7.0.4's pictures at font size 10 and patch sizes 10 to 30,
        // `tests/view.rs`).
        let raise = if view.ps as f32 > px * 4.0 / 3.0 {
            0.3 * px
        } else {
            0.0
        };
        let lower = font.descent(px) - raise;
        for a in world.members(&AgentSet::Links) {
            let Agent::Link(key) = a else { continue };
            let get = |var| world.get_link(key, var);
            if matches!(get(LinkVar::Hidden), Ok(Value::Boolean(true))) {
                continue;
            }
            let text = label_text(world, get(LinkVar::Label));
            if text.is_empty() {
                continue;
            }
            let (Some(a), Some(b)) = (world.turtle_xy(key.end1), world.turtle_xy(key.end2)) else {
                continue;
            };
            let rgba = get(LinkVar::LabelColor).map_or([255, 255, 255, 255], |c| color::rgba(&c));
            let (dx, dy) = view.offset(a, b);
            let (x, y) = if world.link_directed(key) {
                (a.0 + 0.75 * dx + 1.0, a.1 + 0.75 * dy)
            } else {
                (a.0 + 0.5 * dx, a.1 + 0.5 * dy)
            };
            let (right, bottom) = view.pixel(x, y);
            font.draw(pixmap, &text, px, right, bottom + lower, true, rgba);
        }
        for a in world.members(&AgentSet::Turtles) {
            let Agent::Turtle(who) = a else { continue };
            let get = |var| world.get_turtle(who, var);
            if matches!(get(TurtleVar::Hidden), Ok(Value::Boolean(true))) {
                continue;
            }
            let text = label_text(world, get(TurtleVar::Label));
            if text.is_empty() {
                continue;
            }
            let rgba = get(TurtleVar::LabelColor).map_or([255, 255, 255, 255], |c| color::rgba(&c));
            let (x, y) = (number(get(TurtleVar::Xcor)), number(get(TurtleVar::Ycor)));
            let size = number(get(TurtleVar::Size)) * view.ps;
            let (cx, cy) = view.pixel(x, y);
            let right = cx + (size / 2.0) as f32;
            let bottom = cy + (size / 2.0) as f32;
            font.draw(pixmap, &text, px, right, bottom, true, rgba);
        }
    }
}

/// Writes RGBA pixels as a PNG file, for `export-view`.
pub fn write_png(
    path: &std::path::Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}

/// A drawing pixel's color as NetLogo's drawing keeps it, for `export-world`: the premultiplied
/// channels divided by the alpha as Java divides them, in steps of `(255 * 2^24 + alpha / 2) /
/// alpha` from a half, so that a half can round down (fitted to NetLogo 7.0.4's recorded
/// drawings, `tests/images.rs`).
pub fn demultiplied(p: tiny_skia::PremultipliedColorU8) -> [u8; 4] {
    let a = u64::from(p.alpha());
    if a == 0 {
        return [0; 4];
    }
    let step = ((255 << 24) + a / 2) / a;
    let divide = |v: u8| {
        let v = u64::from(v);
        if v >= a {
            255
        } else {
            (((1 << 23) + v * step) >> 24) as u8
        }
    };
    [
        divide(p.red()),
        divide(p.green()),
        divide(p.blue()),
        p.alpha(),
    ]
}

/// Where the subject of the perspective is in the view, in pixels, and its size in pixels: a
/// turtle's shape and size, a patch, or a link's middle and half its length.
fn subject_point(world: &World, view: &View, agent: Agent) -> Option<(f32, f32, f32)> {
    match agent {
        Agent::Turtle(w) => {
            let (x, y) = world.turtle_xy(w)?;
            let size = number(world.get_turtle(w, TurtleVar::Size)) * view.ps;
            let (px, py) = view.pixel(x, y);
            Some((px, py, size as f32))
        }
        Agent::Patch(p) => {
            let (x, y) = world.topology().patch_coords(p);
            let (px, py) = view.pixel(f64::from(x), f64::from(y));
            Some((px, py, view.ps as f32))
        }
        Agent::Link(k) => {
            let a = world.turtle_xy(k.end1)?;
            let b = world.turtle_xy(k.end2)?;
            let (dx, dy) = view.offset(a, b);
            let (px, py) = view.pixel(a.0 + dx / 2.0, a.1 + dy / 2.0);
            Some((px, py, (dx.hypot(dy) * view.ps / 2.0) as f32))
        }
        Agent::Observer => None,
    }
}

/// The halo round the subject of the perspective: a circle of radius `size` left as it is, two
/// light rings round it (two pixels of (199, 255, 255) at an alpha of 100
/// in 255, then two at 50), and outside them `watch`'s darkening, (0, 0, 51) at an alpha of
/// 100, or for `follow` and `ride` a line of it a pixel wide. Measured from NetLogo 7.0.4's
/// pictures at several sizes and patch sizes (`tests/view.rs`).
fn halo(pixmap: &mut Pixmap, view: &View, (x, y): (f32, f32), size: f32, watch: bool) {
    const LIGHT: [f32; 3] = [199.0, 255.0, 255.0];
    const DARK: [f32; 3] = [0.0, 0.0, 51.0];
    let alpha = 100.0 / 255.0;
    let reach = size + 6.0;
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    let centers = view.copies(x - reach, y - reach, x + reach, y + reach);
    // How much of a pixel `d` from the circle lies between `from` and `to` from it.
    let within = |d: f32, from: f32, to: f32| ((d - from).min(to - d) + 0.5).clamp(0.0, 1.0);
    let data = pixmap.data_mut();
    for py in 0..h {
        for px in 0..w {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let d = centers
                .iter()
                .map(|(ox, oy)| (fx - x - ox).hypot(fy - y - oy))
                .fold(f32::INFINITY, f32::min)
                - size;
            if d < -0.5 || (!watch && d > 5.5) {
                continue;
            }
            let light = alpha * within(d, 0.0, 2.0) + alpha / 2.0 * within(d, 2.0, 4.0);
            let dark = alpha * within(d, 4.0, if watch { f32::INFINITY } else { 5.0 });
            let o = (py * w + px) * 4;
            for i in 0..3 {
                let mut c = f32::from(data[o + i]);
                c += (LIGHT[i] - c) * light;
                c += (DARK[i] - c) * dark;
                data[o + i] = c.round() as u8;
            }
        }
    }
}

/// `follow` and `ride` in the 2D view: the subject at the center, moved by whole pixels.
/// Across an edge that wraps the world comes round; beyond one that doesn't, the view is
/// NetLogo's gray, (180, 180, 180). Gives where the subject now is.
fn center_on(pixmap: &mut Pixmap, view: &View, x: f32, y: f32) -> (f32, f32) {
    let (w, h) = (pixmap.width() as i64, pixmap.height() as i64);
    let dx = (w as f32 / 2.0 - x).round() as i64;
    let dy = (h as f32 / 2.0 - y).round() as i64;
    let old = pixmap.data().to_vec();
    let data = pixmap.data_mut();
    for py in 0..h {
        for px in 0..w {
            let (mut sx, mut sy) = (px - dx, py - dy);
            let o = ((py * w + px) * 4) as usize;
            if view.wrap_x {
                sx = sx.rem_euclid(w);
            }
            if view.wrap_y {
                sy = sy.rem_euclid(h);
            }
            if sx < 0 || sy < 0 || sx >= w || sy >= h {
                data[o..o + 4].copy_from_slice(&[180, 180, 180, 255]);
            } else {
                let s = ((sy * w + sx) * 4) as usize;
                data[o..o + 4].copy_from_slice(&old[s..s + 4]);
            }
        }
    }
    (x + dx as f32, y + dy as f32)
}

/// Where things are in the view.
/// The width a stroke takes here to cover the pixels beside a line's center row as NetLogo's
/// Java2D does: past the center row's pixel, an exact share e of a pixel shows as
/// 1 - (1 - e)^4 (measured: e of 0.25, 0.5 and 0.75 show as 175, 239 and 254 of 255).
fn java_width(w: f32) -> f32 {
    if w <= 1.0 {
        return 1.0;
    }
    let beyond = (w - 1.0) / 2.0;
    let whole = beyond.floor();
    let e = beyond - whole;
    1.0 + 2.0 * (whole + 1.0 - (1.0 - e).powi(4))
}

struct View {
    ps: f64,
    min_x: f64,
    max_y: f64,
    width: f32,
    height: f32,
    world_w: f64,
    world_h: f64,
    wrap_x: bool,
    wrap_y: bool,
    /// Each breed's place in the order breeds are drawn in, by breed id.
    order: Vec<u16>,
}

impl View {
    fn new(world: &World, width: u32, height: u32) -> View {
        let t = world.topology();
        // `turtles` first, then the model's breeds in declaration order; `links` likewise.
        let breeds = &world.layout().breeds;
        let order = (0..breeds.len())
            .map(|i| if i < 2 { 0 } else { i as u16 })
            .collect();
        View {
            ps: world.patch_size().max(0.01),
            min_x: f64::from(t.min_pxcor) - 0.5,
            max_y: f64::from(t.max_pycor) + 0.5,
            width: width as f32,
            height: height as f32,
            world_w: f64::from(t.width()),
            world_h: f64::from(t.height()),
            wrap_x: t.wrap_x,
            wrap_y: t.wrap_y,
            order,
        }
    }

    fn breed_order(&self, breed: BreedId) -> u16 {
        self.order.get(usize::from(breed.0)).copied().unwrap_or(0)
    }

    /// Where NetLogo 7.0.4 asks Java2D to draw a point of the world: a patch's center is at
    /// `(x - min-pxcor + 0.5) * patch-size - 0.5`, and likewise down from `max-pycor`
    /// (measured, `java2d.rs`).
    fn device(&self, x: f64, y: f64) -> (f64, f64) {
        let (min_pxcor, max_pycor) = (self.min_x + 0.5, self.max_y - 0.5);
        (
            (x - min_pxcor + 0.5) * self.ps - 0.5,
            (max_pycor + 0.5 - y) * self.ps - 0.5,
        )
    }

    /// The pixel a point of the world is at.
    fn pixel(&self, x: f64, y: f64) -> (f32, f32) {
        (
            ((x - self.min_x) * self.ps) as f32,
            ((self.max_y - y) * self.ps) as f32,
        )
    }

    /// [`View::pixel`] in doubles.
    fn pixel64(&self, x: f64, y: f64) -> (f64, f64) {
        ((x - self.min_x) * self.ps, (self.max_y - y) * self.ps)
    }

    /// From `a` to `b` the shorter way, across the edges that wrap.
    fn offset(&self, a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
        let wrap = |d: f64, size: f64, wraps: bool| {
            if wraps && d.abs() > size / 2.0 {
                d - size * d.signum()
            } else {
                d
            }
        };
        (
            wrap(b.0 - a.0, self.world_w, self.wrap_x),
            wrap(b.1 - a.1, self.world_h, self.wrap_y),
        )
    }

    /// The offsets to draw something with these pixel bounds at: in place, and again on
    /// the other side of each wrapping edge it crosses.
    fn copies(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<(f32, f32)> {
        let xs: Vec<f32> = if self.wrap_x {
            let mut v = vec![0.0];
            if x0 < 0.0 {
                v.push(self.width);
            }
            if x1 > self.width {
                v.push(-self.width);
            }
            v
        } else {
            vec![0.0]
        };
        let ys: Vec<f32> = if self.wrap_y {
            let mut v = vec![0.0];
            if y0 < 0.0 {
                v.push(self.height);
            }
            if y1 > self.height {
                v.push(-self.height);
            }
            v
        } else {
            vec![0.0]
        };
        xs.iter()
            .flat_map(|x| ys.iter().map(move |y| (*x, *y)))
            .collect()
    }
}

/// Draws a turtle shape centered at (`cx`, `cy`), `size` pixels across, turned to `heading`
/// when the shape turns.
#[allow(clippy::too_many_arguments)]
pub fn draw_shape(
    pixmap: &mut Pixmap,
    shape: &Shape,
    rgba: [u8; 4],
    cx: f32,
    cy: f32,
    size: f32,
    heading: f32,
    erase: bool,
) {
    // Lines and outlines are one pixel wide whatever the turtle's size.
    draw_shape_with(
        pixmap,
        shape,
        rgba,
        (cx, cy),
        size,
        heading,
        (1.0, LineCap::Round),
        erase,
    );
}

/// [`draw_shape`] with its lines and outlines `line` pixels wide, with these ends.
#[allow(clippy::too_many_arguments)]
fn draw_shape_with(
    pixmap: &mut Pixmap,
    shape: &Shape,
    rgba: [u8; 4],
    (cx, cy): (f32, f32),
    size: f32,
    heading: f32,
    (line, cap): (f32, LineCap),
    erase: bool,
) {
    let scale = size / 300.0;
    let mut t = Transform::from_translate(cx, cy);
    if shape.rotatable {
        t = t.pre_rotate(heading);
    }
    let t = t.pre_scale(scale, scale).pre_translate(-150.0, -150.0);
    let stroke = Stroke {
        width: if scale > 0.0 { line / scale } else { line },
        line_cap: cap,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    for Part {
        piece,
        rgba: own,
        marked,
    } in &shape.parts
    {
        let c = if *marked { rgba } else { *own };
        let mut p = paint(c);
        if erase {
            p.blend_mode = tiny_skia::BlendMode::Clear;
        }
        let mut pb = PathBuilder::new();
        let filled = match piece {
            Piece::Polygon { points, filled } => {
                let Some((first, rest)) = points.split_first() else {
                    continue;
                };
                pb.move_to(first.0, first.1);
                for (x, y) in rest {
                    pb.line_to(*x, *y);
                }
                pb.close();
                *filled
            }
            Piece::Circle {
                x,
                y,
                diameter,
                filled,
            } => {
                let r = diameter / 2.0;
                pb.push_circle(x + r, y + r, r);
                *filled
            }
            Piece::Rectangle {
                x0,
                y0,
                x1,
                y1,
                filled,
            } => {
                let Some(rect) =
                    tiny_skia::Rect::from_ltrb(x0.min(*x1), y0.min(*y1), x0.max(*x1), y0.max(*y1))
                else {
                    continue;
                };
                pb.push_rect(rect);
                *filled
            }
            Piece::Line { x0, y0, x1, y1 } => {
                pb.move_to(*x0, *y0);
                pb.line_to(*x1, *y1);
                false
            }
        };
        let Some(path) = pb.finish() else { continue };
        if filled {
            pixmap.fill_path(&path, &p, FillRule::Winding, t, None);
        } else {
            pixmap.stroke_path(&path, &p, &stroke, t, None);
        }
    }
}
