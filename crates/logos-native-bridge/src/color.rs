//! NetLogo's colors as RGBA, from the engine's palette ([`logos_engine_native::color`]).

pub use logos_engine_native::color::rgb;

/// The RGBA of a color as an agent holds it: a color number, or a list of red, green and blue
/// (and alpha), 0 to 255. Anything else is black.
pub fn rgba(color: &logos_engine_native::Value) -> [u8; 4] {
    use logos_engine_native::Value;
    match color {
        Value::Number(n) => {
            let [r, g, b] = rgb(*n);
            [r, g, b, 255]
        }
        Value::List(items) if items.len() == 3 || items.len() == 4 => {
            let channel = |i: usize| match items.get(i) {
                Some(Value::Number(n)) => n.clamp(0.0, 255.0) as u8,
                _ => 255,
            };
            [channel(0), channel(1), channel(2), channel(3)]
        }
        _ => [0, 0, 0, 255],
    }
}
