//! QuickDraw pictures (PICT version 2) with one packed pixmap or bitmap -
//! all the game's pictures are of that kind.


/// A decoded picture.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// 8-bit: palette indices; 1-bit: 1 = set (black) pixel.
    pub pixels: Vec<u8>,
    /// 8-bit pictures: their colour table (index → RGB); `None` for 1-bit.
    pub palette: Option<Vec<[u8; 3]>>,
    /// Direct-colour pictures (`DirectBits`): the pixels as RGB, `pixels`
    /// is empty.
    pub rgb: Option<Vec<[u8; 3]>>,
}

#[derive(Debug, thiserror::Error)]
#[error("no packed pixmap or bitmap found in the picture")]
pub struct NoImage;

/// PackBits (Inside Macintosh: Imaging, `UnpackBits`).
pub fn unpack_bits(src: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut i = 0;
    while out.len() < len && i < src.len() {
        let n = src[i] as i8;
        i += 1;
        if n >= 0 {
            let k = n as usize + 1;
            out.extend_from_slice(&src[i..(i + k).min(src.len())]);
            i += k;
        } else if n != -128 {
            let k = 1 - n as isize;
            out.extend(std::iter::repeat_n(src[i], k as usize));
            i += 1;
        }
    }
    out.resize(len, 0);
    out
}

/// Decode the first `PackBitsRect` / `PackBitsRgn` (opcode 0x98 / 0x99) of
/// a picture - an 8-bit pixmap with its colour table or a 1-bit bitmap -
/// or `DirectBitsRect` / `DirectBitsRgn` (`decode_direct`).
pub fn decode(p: &[u8]) -> Result<Picture, NoImage> {
    let mut op = 10;
    while op + 4 < p.len() {
        if p[op] == 0
            && (p[op + 1] == 0x98 || p[op + 1] == 0x99)
            && let Some(pic) = decode_at(p, op)
        {
            return Ok(pic);
        }
        if p[op] == 0
            && (p[op + 1] == 0x9a || p[op + 1] == 0x9b)
            && let Some(pic) = decode_direct(p, op)
        {
            return Ok(pic);
        }
        op += 2;
    }
    Err(NoImage)
}

fn decode_at(p: &[u8], op: usize) -> Option<Picture> {
    band_at(p, op).map(|b| b.picture)
}

/// One pixel opcode's image and where it goes: its source rect within
/// its bounds and its destination rect (top, left, bottom, right).
struct Band {
    picture: Picture,
    bounds: [i16; 4],
    src: [i16; 4],
    dst: [i16; 4],
    /// The position after the opcode's data.
    end: usize,
}

fn rect(p: &[u8], o: usize) -> Option<[i16; 4]> {
    let w = |k: usize| crate::bytes::try_be16(p, o + k * 2).map(|v| v as i16);
    Some([w(0)?, w(1)?, w(2)?, w(3)?])
}

/// `BitsRect` / `BitsRgn` / `PackBitsRect` / `PackBitsRgn` (0x90, 0x91,
/// 0x98, 0x99; the code at `op + 1`).
fn band_at(p: &[u8], op: usize) -> Option<Band> {
    // every read is checked: fan worlds bring pictures of any kind, and the
    // opcode search may land on bytes that only look like one
    let word = |o: usize| crate::bytes::try_be16(p, o);
    let rgn = p[op + 1] & 1 == 1;
    let packed = p[op + 1] >= 0x98;
    let pm = op + 2;
    let raw_rb = word(pm)?;
    let row_bytes = (raw_rb & 0x3fff) as usize;
    let b = [word(pm + 2)? as i16, word(pm + 4)? as i16, word(pm + 6)? as i16, word(pm + 8)? as i16];
    let (width, height) = (i32::from(b[3]) - i32::from(b[1]), i32::from(b[2]) - i32::from(b[0]));
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) || row_bytes == 0 {
        return None;
    }
    let (width, height) = (width as usize, height as usize);
    let mut pos;
    let palette = if raw_rb & 0x8000 != 0 {
        if word(pm + 28)? != 8 || row_bytes < width {
            return None;
        }
        let ct = pm + 46;
        let flags = word(ct + 4)?;
        let n = word(ct + 6)? as usize + 1;
        if n > 256 {
            return None;
        }
        let mut pal = vec![[0u8; 3]; 256];
        for k in 0..n {
            let e = ct + 8 + k * 8;
            let idx = if flags & 0x8000 != 0 { k } else { word(e)? as usize & 0xff };
            let c = p.get(e + 2..e + 8)?;
            pal[idx] = [c[0], c[2], c[4]];
        }
        pos = ct + 8 + n * 8;
        Some(pal)
    } else {
        if row_bytes * 8 < width {
            return None;
        }
        pos = pm + 10;
        None
    };
    let (src, dst) = (rect(p, pos)?, rect(p, pos + 8)?);
    pos += 8 + 8 + 2; // srcRect, dstRect, mode
    if rgn {
        pos += word(pos)? as usize;
    }
    let mut rows = Vec::with_capacity(width * height);
    for _ in 0..height {
        let line = if row_bytes < 8 || !packed {
            // rows shorter than 8 bytes are stored unpacked, without a count
            let l = p.get(pos..pos + row_bytes)?.to_vec();
            pos += row_bytes;
            l
        } else {
            let n = if row_bytes > 250 {
                let n = word(pos)? as usize;
                pos += 2;
                n
            } else {
                let n = *p.get(pos)? as usize;
                pos += 1;
                n
            };
            let l = unpack_bits(p.get(pos..pos + n)?, row_bytes);
            pos += n;
            l
        };
        if palette.is_some() {
            rows.extend_from_slice(&line[..width]);
        } else {
            rows.extend((0..width).map(|x| (line[x / 8] >> (7 - x % 8)) & 1));
        }
    }
    Some(Band { picture: Picture { width, height, pixels: rows, palette, rgb: None }, bounds: b, src, dst, end: pos })
}

/// `DirectBitsRect` / `DirectBitsRgn` (0x9a / 0x9b): 32-bit pixels with
/// packType 4 (each row: the component planes one after the other,
/// PackBits-compressed) or 16-bit pixels (x RRRRR GGGGG BBBBB) with
/// packType 3 (PackBits over words) or unpacked; fan worlds bring them.
fn decode_direct(p: &[u8], op: usize) -> Option<Picture> {
    direct_band(p, op).map(|b| b.picture)
}

fn direct_band(p: &[u8], op: usize) -> Option<Band> {
    let word = |o: usize| crate::bytes::try_be16(p, o);
    let rgn = p[op + 1] == 0x9b;
    let pm = op + 2 + 4; // after the fake baseAddr
    let row_bytes = (word(pm)? & 0x3fff) as usize;
    let b = [word(pm + 2)? as i16, word(pm + 4)? as i16, word(pm + 6)? as i16, word(pm + 8)? as i16];
    let (width, height) = (i32::from(b[3]) - i32::from(b[1]), i32::from(b[2]) - i32::from(b[0]));
    let pack_type = word(pm + 12)?;
    let pixel_size = word(pm + 28)?;
    let cmp_count = word(pm + 30)? as usize;
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return None;
    }
    let (width, height) = (width as usize, height as usize);
    let sixteen = match (pixel_size, pack_type) {
        (32, 4) if (3..=4).contains(&cmp_count) => false,
        (16, 0 | 1 | 3) if row_bytes >= width * 2 => true,
        _ => return None,
    };
    let (src, dst) = (rect(p, pm + 46)?, rect(p, pm + 54)?);
    let mut pos = pm + 46 + 8 + 8 + 2; // pixmap, srcRect, dstRect, mode
    if rgn {
        pos += word(pos)? as usize;
    }
    let mut rgb = Vec::with_capacity(width * height);
    for _ in 0..height {
        let packed = !(sixteen && (pack_type == 1 || row_bytes < 8));
        let n = if !packed {
            row_bytes
        } else if row_bytes > 250 {
            let n = word(pos)? as usize;
            pos += 2;
            n
        } else {
            let n = *p.get(pos)? as usize;
            pos += 1;
            n
        };
        let src = p.get(pos..pos + n)?;
        pos += n;
        if sixteen {
            let line = if packed { unpack_words(src, row_bytes) } else { src.to_vec() };
            // 5 bits to 8 as QuickDraw widens them (the bits repeated)
            let wide = |v: u16| ((v << 3) | (v >> 2)) as u8;
            rgb.extend((0..width).map(|x| {
                let v = u16::from_be_bytes([line[x * 2], line[x * 2 + 1]]);
                [wide((v >> 10) & 31), wide((v >> 5) & 31), wide(v & 31)]
            }));
        } else {
            let line = unpack_bits(src, width * cmp_count);
            let plane = |c: usize, x: usize| line[(c + cmp_count - 3) * width + x];
            rgb.extend((0..width).map(|x| [plane(0, x), plane(1, x), plane(2, x)]));
        }
    }
    Some(Band { picture: Picture { width, height, pixels: Vec::new(), palette: None, rgb: Some(rgb) }, bounds: b, src, dst, end: pos })
}

/// PackBits over 16-bit words (packType 3): a count byte, then that many
/// words plus one, or one word repeated.
fn unpack_words(src: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut i = 0;
    while out.len() < len && i < src.len() {
        let n = src[i] as i8;
        i += 1;
        if n >= 0 {
            let k = (n as usize + 1) * 2;
            out.extend_from_slice(&src[i..(i + k).min(src.len())]);
            i += k;
        } else if n != -128 {
            let w = &src[i..(i + 2).min(src.len())];
            for _ in 0..(1 - n as isize) {
                out.extend_from_slice(w);
            }
            i += 2;
        }
    }
    out.resize(len, 0);
    out
}

/// A whole picture as `DrawPicture` draws it into a white port of its
/// frame's size: every pixel opcode (pictures in several bands, as screen
/// shots and some editors make them) at its destination, scaled to it;
/// the rest white. As RGB. Other opcodes (lines, text, ...) are skipped.
/// Falls back to the first pixel opcode found (`decode`) when the opcodes
/// cannot be followed.
pub fn decode_all(p: &[u8]) -> Option<Picture> {
    let frame = rect(p, 2)?;
    let (fw, fh) = (i32::from(frame[3]) - i32::from(frame[1]), i32::from(frame[2]) - i32::from(frame[0]));
    if !(1..=4096).contains(&fw) || !(1..=4096).contains(&fh) {
        return decode(p).ok().map(as_rgb);
    }
    let (fw, fh) = (fw as usize, fh as usize);
    let Some(bands) = bands(p) else { return decode(p).ok().map(as_rgb) };
    if bands.is_empty() {
        return decode(p).ok().map(as_rgb);
    }
    let mut out = vec![[0xff; 3]; fw * fh];
    for b in bands {
        let colours = as_rgb(b.picture).rgb.unwrap_or_default();
        let (bw, bh) = (i32::from(b.bounds[3]) - i32::from(b.bounds[1]), i32::from(b.bounds[2]) - i32::from(b.bounds[0]));
        let (sw, sh) = (i32::from(b.src[3]) - i32::from(b.src[1]), i32::from(b.src[2]) - i32::from(b.src[0]));
        let (dw, dh) = (i32::from(b.dst[3]) - i32::from(b.dst[1]), i32::from(b.dst[2]) - i32::from(b.dst[0]));
        if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 {
            continue;
        }
        for dy in 0..dh {
            for dx in 0..dw {
                let (x, y) = (i32::from(b.dst[1]) - i32::from(frame[1]) + dx, i32::from(b.dst[0]) - i32::from(frame[0]) + dy);
                // the source pixel, nearest, relative to the band's bounds
                let sx = i32::from(b.src[1]) - i32::from(b.bounds[1]) + dx * sw / dw;
                let sy = i32::from(b.src[0]) - i32::from(b.bounds[0]) + dy * sh / dh;
                if x < 0 || y < 0 || x >= fw as i32 || y >= fh as i32 || sx < 0 || sy < 0 || sx >= bw || sy >= bh {
                    continue;
                }
                if let Some(&c) = colours.get((sy * bw + sx) as usize) {
                    out[y as usize * fw + x as usize] = c;
                }
            }
        }
    }
    Some(Picture { width: fw, height: fh, pixels: Vec::new(), palette: None, rgb: Some(out) })
}

/// A picture's pixels as RGB (1-bit: set black, clear white).
fn as_rgb(p: Picture) -> Picture {
    if p.rgb.is_some() {
        return p;
    }
    let rgb = match &p.palette {
        Some(pal) => p.pixels.iter().map(|&i| pal[i as usize]).collect(),
        None => p.pixels.iter().map(|&b| if b != 0 { [0; 3] } else { [0xff; 3] }).collect(),
    };
    Picture { width: p.width, height: p.height, pixels: Vec::new(), palette: None, rgb: Some(rgb) }
}

/// The pixel opcodes of a picture, in order, following every opcode
/// (Inside Macintosh: Imaging With QuickDraw, appendix A); none when an
/// opcode is not understood. Version 1 pictures have byte opcodes,
/// version 2 ones word opcodes at even positions.
fn bands(p: &[u8]) -> Option<Vec<Band>> {
    let word = |o: usize| crate::bytes::try_be16(p, o);
    let long = |o: usize| crate::bytes::try_be32(p, o);
    let v2 = p.get(10..12) == Some(&[0x00, 0x11]);
    let mut pos = 10;
    let mut out = Vec::new();
    loop {
        let op = if v2 {
            pos += pos & 1;
            let op = word(pos)?;
            pos += 2;
            op
        } else {
            let op = u16::from(*p.get(pos)?);
            pos += 1;
            op
        };
        // the opcode's code is at `pos - 1` for the band readers
        let skip = match op {
            0x00ff => return Some(out),
            0x0090 | 0x0091 | 0x0098 | 0x0099 => {
                let b = band_at(p, pos - 2)?;
                pos = b.end;
                out.push(b);
                0
            }
            0x009a | 0x009b => {
                let b = direct_band(p, pos - 2)?;
                pos = b.end;
                out.push(b);
                0
            }
            0x0000 | 0x001c | 0x001e | 0x0038..=0x003f | 0x0048..=0x004f | 0x0058..=0x005f | 0x0068..=0x006f | 0x0078..=0x007f | 0x0088..=0x008f => 0,
            0x00b0..=0x00cf | 0x8000..=0x80ff => 0,
            0x0001 | 0x0070..=0x0077 | 0x0080..=0x0087 => word(pos)? as usize,
            0x0002 | 0x0009 | 0x000a | 0x0010 | 0x0020 | 0x002e => 8,
            0x0003 | 0x0005 | 0x0008 | 0x000d | 0x0015 | 0x0016 | 0x0023 | 0x00a0 => 2,
            0x0004 => 1,
            0x0006 | 0x0007 | 0x000b | 0x000c | 0x000e | 0x000f | 0x0021 => 4,
            0x0011 => if v2 { 2 } else { 1 },
            0x001a | 0x001b | 0x001d | 0x001f | 0x0022 => 6,
            0x0030..=0x0037 | 0x0040..=0x0047 | 0x0050..=0x0057 => 8,
            0x0060..=0x0067 => 12,
            0x0028 => 4 + 1 + usize::from(*p.get(pos + 4)?),
            0x0029 | 0x002a => 1 + 1 + usize::from(*p.get(pos + 1)?),
            0x002b => 2 + 1 + usize::from(*p.get(pos + 2)?),
            0x0012..=0x0014 => return None, // pixel patterns: rare, not followed
            0x0024..=0x0027 | 0x002c | 0x002d | 0x002f | 0x0092..=0x0097 | 0x009c..=0x009f | 0x00a2..=0x00af => 2 + word(pos)? as usize,
            0x00a1 => 4 + word(pos + 2)? as usize,
            0x0c00 => 24,
            0x00d0..=0x00fe | 0x8100..=0xffff => 4 + long(pos)? as usize,
            0x0100..=0x7fff => usize::from(op >> 8) * 2,
            _ => return None,
        };
        pos = pos.checked_add(skip)?;
        if pos > p.len() {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version 2 picture of `frame` (top, left, bottom, right) holding
    /// 1-bit `BitsRect` bands (bounds = destination, rows of 2 bytes).
    fn picture(frame: [i16; 4], bands: &[([i16; 4], &[[u8; 2]])], extra: &[u8]) -> Vec<u8> {
        let words = |v: &[i16]| v.iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<u8>>();
        let mut p = vec![0, 0];
        p.extend(words(&frame));
        p.extend([0x00, 0x11, 0x02, 0xff, 0x0c, 0x00]);
        p.extend([0; 24]);
        p.extend(extra);
        for (r, rows) in bands {
            p.extend([0x00, 0x90]);
            p.extend(2u16.to_be_bytes());
            p.extend(words(r)); // bounds
            p.extend(words(r)); // srcRect
            p.extend(words(r)); // dstRect
            p.extend([0, 0]); // mode
            for row in *rows {
                p.extend(row);
            }
            if p.len() % 2 == 1 {
                p.push(0);
            }
        }
        p.extend([0x00, 0xff]);
        p
    }

    #[test]
    fn bands_drawn_at_their_place() {
        // two bands of 16 × 2 below each other, the second one offset by
        // the frame's corner; a line (0x20) and a comment (0xa1) between
        let line = [0x00, 0x20, 0, 0, 0, 0, 0, 1, 0, 1, 0x00, 0xa1, 0, 5, 0, 2, 0xab, 0xcd];
        let p = picture(
            [10, 20, 14, 36],
            &[([10, 20, 12, 36], &[[0xff, 0xff], [0x80, 0x01]]), ([12, 20, 14, 36], &[[0xf0, 0x0f], [0x00, 0x00]])],
            &line,
        );
        let pic = decode_all(&p).unwrap();
        assert_eq!((pic.width, pic.height), (16, 4));
        let rows: Vec<String> = pic.rgb.unwrap().chunks(16).map(|r| r.iter().map(|c| if c[0] == 0 { '#' } else { '.' }).collect()).collect();
        assert_eq!(rows, ["################", "#..............#", "####........####", "................"]);
    }

    #[test]
    fn a_band_past_the_frame_is_cut() {
        let p = picture([0, 0, 2, 8], &[([1, 4, 3, 20], &[[0xff, 0xff], [0xff, 0xff]])], &[]);
        let pic = decode_all(&p).unwrap();
        let rows: Vec<String> = pic.rgb.unwrap().chunks(8).map(|r| r.iter().map(|c| if c[0] == 0 { '#' } else { '.' }).collect()).collect();
        assert_eq!(rows, ["........", "....####"]);
    }

    #[test]
    fn a_band_from_part_of_its_bounds() {
        // bounds 16 wide, the source its right half, drawn at the frame
        let mut p = picture([0, 0, 1, 8], &[], &[]);
        p.truncate(p.len() - 2);
        let words = |v: &[i16]| v.iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<u8>>();
        p.extend([0x00, 0x90]);
        p.extend(2u16.to_be_bytes());
        p.extend(words(&[0, 0, 1, 16]));
        p.extend(words(&[0, 8, 1, 16]));
        p.extend(words(&[0, 0, 1, 8]));
        p.extend([0, 0, 0x00, 0xf0, 0x00, 0xff]);
        let pic = decode_all(&p).unwrap();
        let row: String = pic.rgb.unwrap().iter().map(|c| if c[0] == 0 { '#' } else { '.' }).collect();
        assert_eq!(row, "####....");
    }

    #[test]
    fn sixteen_bit_pixels() {
        // DirectBitsRect, 16-bit, unpacked (packType 1): red, green, blue
        let words = |v: &[i16]| v.iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<u8>>();
        let mut p = picture([0, 0, 1, 3], &[], &[]);
        p.truncate(p.len() - 2);
        p.extend([0x00, 0x9a, 0, 0, 0, 0xff]);
        p.extend((0x8000u16 | 6).to_be_bytes());
        p.extend(words(&[0, 0, 1, 3]));
        p.extend(words(&[0, 1])); // version, packType 1
        p.extend([0; 12]); // packSize, hRes, vRes
        p.extend(words(&[16, 16, 3, 5])); // pixelType, pixelSize, cmpCount, cmpSize
        p.extend([0; 12]); // planeBytes, pmTable, pmReserved
        p.extend(words(&[0, 0, 1, 3, 0, 0, 1, 3, 0]));
        p.extend(words(&[0x7c00, 0x03e0, 0x001f]));
        p.extend([0x00, 0xff]);
        let pic = decode_all(&p).unwrap();
        assert_eq!(pic.rgb.unwrap(), [[0xff, 0, 0], [0, 0xff, 0], [0, 0, 0xff]]);
    }

    #[test]
    fn sixteen_bit_words() {
        // a run of 3 copies of 0x7c00 (red), then 1 literal word 0x001f (blue)
        let row = unpack_words(&[0xfe, 0x7c, 0x00, 0x00, 0x00, 0x1f], 8);
        assert_eq!(row, [0x7c, 0, 0x7c, 0, 0x7c, 0, 0, 0x1f]);
    }

    #[test]
    fn garbage_is_no_picture() {
        for n in 0..64 {
            let junk: Vec<u8> = (0..n * 7).map(|k| (k * 37 + n) as u8).collect();
            let _ = decode(&junk);
            let _ = decode_all(&junk);
        }
    }
}
