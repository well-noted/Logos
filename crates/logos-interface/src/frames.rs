//! The view's and the agents' frames as the app's window reads them (`app/src/frames.ts`): laid
//! out for typed-array views, from the bridge's frames (PROTOCOL.md section 6). The app's
//! session sends them to its window and a model exported as a web page to its own, so the two
//! draw the same frames.

use logos_protocol::binary::{AgentFrame, ViewFrame};

/// Common header of a binary message to the window, 32 bytes: kind (u8), 7 bytes padding,
/// sequence (u64), ticks (f64, NaN before `reset-ticks`), time sent (f64, ms since the epoch).
pub fn header(out: &mut Vec<u8>, kind: u8, sequence: u64, ticks: Option<f64>, sent_ms: f64) {
    out.push(kind);
    out.extend_from_slice(&[0; 7]);
    out.extend_from_slice(&sequence.to_le_bytes());
    out.extend_from_slice(&ticks.unwrap_or(f64::NAN).to_le_bytes());
    out.extend_from_slice(&sent_ms.to_le_bytes());
}

/// A view frame: header, width (u32), height (u32), RGBA.
pub fn encode_view(v: &ViewFrame, sent_ms: f64) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + v.rgba.len());
    header(&mut out, 1, v.sequence, v.ticks, sent_ms);
    out.extend_from_slice(&v.width.to_le_bytes());
    out.extend_from_slice(&v.height.to_le_bytes());
    out.extend_from_slice(&v.rgba);
    out
}

/// Agent state, laid out for typed-array views in the window: header;
/// min/max pxcor/pycor (4 × i32), turtle count (u32), padding; patch RGBA padded to 8; who,
/// xcor, ycor, heading, size (f64 columns); color (u32), padded to 8; shape, breed (u16);
/// hidden (u8); then the links (see below).
pub fn encode_agents(a: &AgentFrame, sent_ms: f64) -> Vec<u8> {
    let n = a.turtles.len();
    let mut out = Vec::with_capacity(64 + a.patch_rgba.len() + n * 53 + 16);
    header(&mut out, 2, a.sequence, a.ticks, sent_ms);
    for v in [a.min_pxcor, a.max_pxcor, a.min_pycor, a.max_pycor] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&(n as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&a.patch_rgba);
    while !out.len().is_multiple_of(8) {
        out.push(0);
    }
    let t = &a.turtles;
    for col in [&t.who, &t.xcor, &t.ycor, &t.heading, &t.size] {
        for v in col {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    for c in &t.color {
        out.extend_from_slice(c);
    }
    while !out.len().is_multiple_of(8) {
        out.push(0);
    }
    for v in &t.shape {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in &t.breed {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend(t.hidden.iter().map(|&h| u8::from(h)));
    // Links (agent state layout version 1): count (u32), padding; end1, end2, thickness (f64
    // columns); color (u32), padded to 8; shape, breed (u16); hidden, directed (u8).
    while !out.len().is_multiple_of(8) {
        out.push(0);
    }
    let l = &a.links;
    out.extend_from_slice(&(l.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for col in [&l.end1, &l.end2, &l.thickness] {
        for v in col {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    for c in &l.color {
        out.extend_from_slice(c);
    }
    while !out.len().is_multiple_of(8) {
        out.push(0);
    }
    for v in &l.shape {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in &l.breed {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend(l.hidden.iter().map(|&h| u8::from(h)));
    out.extend(l.directed.iter().map(|&d| u8::from(d)));
    out
}
