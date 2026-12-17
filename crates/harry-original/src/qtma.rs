//! QuickTime Music Architecture data: tunes (`Tune`: a `musi` header with
//! one note request per part, then 32/64-bit events) and sampled
//! instruments (`ssai`: a QuickTime atom container). See NOTES.md,
//! "Music `Tune`".

use std::collections::BTreeMap;

use harry_data::Sound;
use harry_data::music::{Instrument, MusicEvent, Zone};

use crate::bytes::{try_be16, try_be32};

/// A ToneDescription: synthesizer type, synthesizer name, instrument
/// name, instrument number, GM number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToneDescription {
    pub synthesizer: String,
    pub instrument: String,
    pub number: i32,
    pub gm: i32,
}

/// A Str31. Two parts of Tune 614 have a name with a length byte of 0
/// but the text behind it: then the text up to its first zero.
fn pstring(d: &[u8]) -> String {
    let n = match usize::from(*d.first().unwrap_or(&0)) {
        0 => d.iter().skip(1).position(|&b| b == 0).unwrap_or(0),
        n => n,
    }
    .min(d.len().saturating_sub(1));
    harry_core::text::mac_roman(&d[1..1 + n]).trim_end().to_string()
}

fn tone(d: &[u8]) -> Option<ToneDescription> {
    Some(ToneDescription {
        synthesizer: pstring(d.get(4..36)?),
        instrument: pstring(d.get(36..68)?),
        number: try_be32(d, 68)? as i32,
        gm: try_be32(d, 72)? as i32,
    })
}

/// One atom of a container: type, id, child count, and where its data
/// (or its children) lie.
struct Atom {
    kind: [u8; 4],
    id: u32,
    children: u16,
    start: usize,
    end: usize,
}

/// The atoms from `o` to `end` (20-byte headers: size, type, id,
/// reserved, child count, reserved).
fn atoms(d: &[u8], mut o: usize, end: usize) -> Vec<Atom> {
    let mut out = Vec::new();
    while o + 20 <= end {
        let Some(size) = try_be32(d, o).map(|s| s as usize) else { break };
        if size < 20 || o + size > end {
            break;
        }
        out.push(Atom {
            kind: d[o + 4..o + 8].try_into().unwrap(),
            id: try_be32(d, o + 8).unwrap_or(0),
            children: try_be16(d, o + 14).unwrap_or(0),
            start: o + 20,
            end: o + size,
        });
        o += size;
    }
    out
}

/// The ToneDescription of an atom container (after its 12-byte head):
/// `sean` / `tone`.
fn container_tone(d: &[u8]) -> Option<ToneDescription> {
    let root = atoms(d, 12, d.len()).into_iter().next()?;
    let t = atoms(d, root.start, root.end).into_iter().find(|a| &a.kind == b"tone")?;
    tone(&d[t.start..t.end])
}

/// The instrument of the music a tone asks for: one of `Harry Instruments`
/// by its name (`harry-<id>`, the last id of a name), else QuickTime's by
/// its number (`qt-<number>`, General MIDI; drum kits from 16385), else by
/// the tone's General MIDI number (`gmNumber`, what a synthesizer without
/// the instrument plays: the GS instruments' base instrument; tones with
/// number 0 give only it).
pub fn instrument_key(t: &ToneDescription, music: &harry_data::music::Music) -> Option<String> {
    let harry = music.instruments.iter().filter(|(k, i)| k.starts_with("harry-") && i.name == t.instrument).map(|(k, _)| k).next_back();
    let quicktime = |number: i32| Some(format!("qt-{number}")).filter(|k| music.instruments.contains_key(k));
    harry.cloned().or_else(|| quicktime(t.number)).or_else(|| quicktime(t.gm))
}

/// A tune: the part's tone requests and the events, up to the end marker
/// (or the end of the data).
pub fn tune(d: &[u8]) -> Option<(BTreeMap<u16, ToneDescription>, Vec<MusicEvent>)> {
    let header = try_be32(d, 0)? as usize;
    let mut parts = BTreeMap::new();
    let mut o = 0x14;
    while o + 4 <= header {
        let w = try_be32(d, o)?;
        if w >> 28 != 0xf {
            break;
        }
        let (part, words) = (((w >> 16) & 0xfff) as u16, (w & 0xffff) as usize);
        let body = d.get(o + 4..o + 4 * words - 4)?;
        let kind = (try_be32(d, o + 4 * words - 4)? >> 16) & 0x3fff;
        let t = match kind {
            // note request: flags, polyphony, typical polyphony, tone
            1 => tone(body.get(8..)?),
            // atomic instrument
            6 => container_tone(body),
            _ => None,
        };
        if let Some(t) = t {
            parts.insert(part, t);
        }
        o += 4 * words;
    }
    let mut events = Vec::new();
    let mut o = header;
    while let Some(w) = try_be32(d, o) {
        if w == 0x6000_0000 {
            break;
        }
        let signed = |v: u32| v as u16 as i16;
        match w >> 29 {
            0 => {
                events.push(MusicEvent::Rest(w & 0xff_ffff));
                o += 4;
            }
            1 => {
                events.push(MusicEvent::Note {
                    part: ((w >> 24) & 0x1f) as u16,
                    pitch: ((((w >> 18) & 0x3f) + 32) << 8) as u16,
                    velocity: ((w >> 11) & 0x7f) as u8,
                    duration: w & 0x7ff,
                });
                o += 4;
            }
            2 => {
                events.push(MusicEvent::Controller {
                    part: ((w >> 24) & 0x1f) as u16,
                    controller: ((w >> 16) & 0xff) as u16,
                    value: signed(w),
                });
                o += 4;
            }
            3 => o += 4,
            _ => match w >> 28 {
                // extended note: a note number, or 8.8 above 127
                // a tune cut off inside its last event (SwivelWorld's 914)
                // ends before it
                9 => {
                    let Some(w2) = try_be32(d, o + 4) else { break };
                    let p = w & 0xffff;
                    events.push(MusicEvent::Note {
                        part: ((w >> 16) & 0xfff) as u16,
                        pitch: if p > 127 { p as u16 } else { (p << 8) as u16 },
                        velocity: ((w2 >> 22) & 0x7f) as u8,
                        duration: w2 & 0x3f_ffff,
                    });
                    o += 8;
                }
                0xa => {
                    let Some(w2) = try_be32(d, o + 4) else { break };
                    events.push(MusicEvent::Controller {
                        part: ((w >> 16) & 0xfff) as u16,
                        controller: (w & 0xffff) as u16,
                        value: signed(w2),
                    });
                    o += 8;
                }
                0xb => o += 8,
                0xf => o += 4 * (w & 0xffff).max(1) as usize,
                _ => o += 4,
            },
        }
    }
    Some((parts, events))
}

/// A sampled instrument: its tone, knobs, zones and the sample data by
/// id (`sdat` atoms, directly or inside `smin`).
pub struct Ssai {
    pub tone: ToneDescription,
    pub instrument: Instrument,
    /// Zone sample ids (in `instrument.zones` order).
    pub zone_samples: Vec<u32>,
    pub samples: BTreeMap<u32, Sound>,
}

fn knobs(d: &[u8]) -> Vec<(u32, i32)> {
    let n = try_be32(d, 4).unwrap_or(0) as usize;
    (0..n.min(64)).filter_map(|k| Some((try_be32(d, 8 + 8 * k)?, try_be32(d, 12 + 8 * k)? as i32))).collect()
}

pub fn ssai(d: &[u8]) -> Option<Ssai> {
    let root = atoms(d, 12, d.len()).into_iter().next()?;
    let mut tone_d = None;
    let mut inst = Instrument::default();
    let mut zone_samples = Vec::new();
    let mut descs = Vec::new();
    let mut data: BTreeMap<u32, &[u8]> = BTreeMap::new();
    for a in atoms(d, root.start, root.end) {
        let body = &d[a.start..a.end];
        match &a.kind {
            b"tone" => tone_d = tone(body),
            b"knbl" => inst.knobs = knobs(body),
            b"sinf" => {
                let kids = atoms(d, a.start, a.end);
                let sd = kids.iter().find(|k| &k.kind == b"sdsc")?;
                let zk = kids.iter().find(|k| &k.kind == b"knbl").map(|k| knobs(&d[k.start..k.end])).unwrap_or_default();
                descs.push((sd.start, zk));
            }
            b"sdat" => {
                data.insert(a.id, body);
            }
            b"smin" if a.children > 0 => {
                for k in atoms(d, a.start, a.end) {
                    if &k.kind == b"sdat" {
                        data.insert(a.id, &d[k.start..k.end]);
                    }
                }
            }
            _ => {}
        }
    }
    let tone = tone_d?;
    inst.name = tone.instrument.clone();
    let mut samples = BTreeMap::new();
    for (s, zk) in descs {
        let fmt = &d[s..s + 4];
        let (bits, rate, id) = (try_be16(d, s + 6)?, try_be32(d, s + 8)?, u32::from(try_be16(d, s + 12)?));
        let (offset, count) = (try_be32(d, s + 14)? as usize, try_be32(d, s + 18)? as usize);
        inst.zones.push(Zone {
            loop_type: try_be32(d, s + 22)?,
            loop_start: try_be32(d, s + 26)?,
            loop_end: try_be32(d, s + 30)?,
            normal: try_be32(d, s + 34)? as u8,
            low: try_be32(d, s + 38)? as u8,
            high: try_be32(d, s + 42)? as u8,
            rate,
            knobs: zk,
            sample: String::new(),
        });
        zone_samples.push(id);
        // 8-bit, as unsigned ('raw ' is offset binary, 'twos' signed);
        // the samples of another instrument are taken from there
        if bits == 8
            && let Some(raw) = data.get(&id)
        {
            let raw = raw.get(offset..(offset + count).min(raw.len()))?;
            let samples_u8 = if fmt == b"twos" { raw.iter().map(|b| b ^ 0x80).collect() } else { raw.to_vec() };
            samples.insert(id, Sound { rate: rate >> 16, samples: samples_u8 });
        }
    }
    Some(Ssai { tone, instrument: inst, zone_samples, samples })
}

#[cfg(test)]
mod tests {
    use super::*;
    use harry_data::music::Music;

    #[test]
    fn a_tune_cut_off_in_its_last_event_keeps_the_rest() {
        // header 0x14 long (no parts), a rest of 100, then an extended
        // controller without its second word
        let mut d = vec![0, 0, 0, 0x14];
        d.extend([0; 16]);
        d.extend(100u32.to_be_bytes());
        d.extend(0xa000_0007u32.to_be_bytes());
        let (parts, events) = tune(&d).unwrap();
        assert!(parts.is_empty());
        assert_eq!(events, [MusicEvent::Rest(100)]);
        // the same with an extended note
        let n = d.len() - 4;
        d[n..].copy_from_slice(&0x9000_003cu32.to_be_bytes());
        assert_eq!(tune(&d).unwrap().1, [MusicEvent::Rest(100)]);
    }

    #[test]
    fn instruments_by_name_then_number() {
        let mut music = Music::default();
        for (key, name) in [("harry-512", "Tech Talk"), ("harry-513", "Tech Talk"), ("qt-85", "Charang")] {
            music.instruments.insert(key.into(), Instrument { name: name.into(), ..Default::default() });
        }
        let tone = |instrument: &str, number| ToneDescription { synthesizer: String::new(), instrument: instrument.into(), number, gm: 0 };
        assert_eq!(instrument_key(&tone("Tech Talk", 85), &music).as_deref(), Some("harry-513"));
        assert_eq!(instrument_key(&tone("Lead 5", 85), &music).as_deref(), Some("qt-85"));
        assert_eq!(instrument_key(&tone("Charang", 86), &music), None);
        // a GS instrument: its General MIDI number
        let gs = ToneDescription { gm: 85, ..tone("(GS Instrument)", 3157) };
        assert_eq!(instrument_key(&gs, &music).as_deref(), Some("qt-85"));
    }
}
