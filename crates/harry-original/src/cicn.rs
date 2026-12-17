//! Colour icons (`cicn`): PixMap, mask and icon BitMaps, data. The game
//! uses their masks as collision regions, and a few as pictures (the
//! meters' rounded ends).

use crate::bytes::try_be16;

pub struct ColorIcon {
    pub width: usize,
    pub height: usize,
    /// The mask, 1 = set, row major.
    pub mask: Vec<bool>,
    pub depth: u16,
    /// The colour pixels (RGB, 8 bits per component), row major.
    pub rgb: Vec<[u8; 3]>,
}

/// Decode a `cicn` resource (Inside Macintosh: Imaging, "Color Icon")
/// of the game's own files; panics on a damaged one.
pub fn decode(d: &[u8]) -> ColorIcon {
    try_decode(d).expect("a damaged cicn")
}

/// Decode a `cicn` resource; none when it is damaged (any bytes are
/// safe: a fan's graphics file may hold anything).
pub fn try_decode(d: &[u8]) -> Option<ColorIcon> {
    let at = |o: usize| try_be16(d, o);
    let (top, left, bottom, right) = (at(6)? as i16, at(8)? as i16, at(10)? as i16, at(12)? as i16);
    let depth = at(32)?;
    let width = usize::try_from(i32::from(right) - i32::from(left)).ok()?;
    let height = usize::try_from(i32::from(bottom) - i32::from(top)).ok()?;
    let m_row = usize::from(at(54)?);
    if m_row * 8 < width {
        return None;
    }
    let bits = d.get(82..82 + m_row * height)?;
    let mask = (0..height)
        .flat_map(|y| (0..width).map(move |x| bits[y * m_row + x / 8] & (0x80 >> (x % 8)) != 0))
        .collect();
    // after the mask and the 1-bit icon: the colour table, then the pixels
    let i_row = usize::from(at(68)?);
    let ct = 82 + (m_row + i_row) * height;
    let entries = usize::from(at(ct + 6)?) + 1;
    // ColorSpecs: the pixel value, then red, green, blue
    let mut colours = vec![[0u8; 3]; 1 << depth.clamp(1, 8)];
    for k in 0..entries {
        let o = ct + 8 + 8 * k;
        if let Some(c) = colours.get_mut(usize::from(at(o)?)) {
            *c = [at(o + 2)?, at(o + 4)?, at(o + 6)?].map(|v| (v >> 8) as u8);
        }
    }
    let row = usize::from(at(4)? & 0x3fff);
    let px = ct + 8 + 8 * entries;
    let depth_bits = usize::from(depth.clamp(1, 8));
    let rgb = (0..height)
        .flat_map(|y| (0..width).map(move |x| (y, x)))
        .map(|(y, x)| {
            let bit = x * depth_bits;
            let byte = d.get(px + y * row + bit / 8).copied().unwrap_or(0);
            let v = (byte >> (8 - depth_bits - bit % 8)) & ((1u16 << depth_bits) - 1) as u8;
            colours.get(usize::from(v)).copied().unwrap_or([0, 0, 0])
        })
        .collect();
    Some(ColorIcon { width, height, mask, depth, rgb })
}
