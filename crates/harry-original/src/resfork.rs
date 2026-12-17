//! MacBinary files and resource forks (Inside Macintosh: More Macintosh
//! Toolbox, "Resource Manager").

use std::collections::BTreeMap;

use crate::bytes::be32;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a MacBinary file")]
    NotMacBinary,
    #[error("bad resource fork: {0}")]
    BadFork(&'static str),
    #[error("resource {0} {1} not found")]
    Missing(String, i16),
}

/// The two forks of a MacBinary (I/II) file.
pub struct MacBinary {
    pub name: String,
    pub file_type: [u8; 4],
    pub creator: [u8; 4],
    pub data: Vec<u8>,
    pub rsrc: Vec<u8>,
}

impl MacBinary {
    pub fn parse(d: &[u8]) -> Result<MacBinary, Error> {
        if d.len() < 128 || d[0] != 0 || d[1] == 0 || d[1] > 63 || d[74] != 0 {
            return Err(Error::NotMacBinary);
        }
        let name = crate::text::mac_roman(&d[2..2 + d[1] as usize]);
        let dlen = be32(d, 83) as usize;
        let rlen = be32(d, 87) as usize;
        let dstart = 128;
        let rstart = dstart + dlen.div_ceil(128) * 128;
        if rstart + rlen > d.len() {
            return Err(Error::NotMacBinary);
        }
        Ok(MacBinary {
            name,
            file_type: d[65..69].try_into().unwrap(),
            creator: d[69..73].try_into().unwrap(),
            data: d[dstart..dstart + dlen].to_vec(),
            rsrc: d[rstart..rstart + rlen].to_vec(),
        })
    }
}

/// One resource.
pub struct Resource {
    pub name: Option<String>,
    pub data: Vec<u8>,
}

/// The resources of a fork, by (type, id).
pub struct Resources {
    pub map: BTreeMap<([u8; 4], i16), Resource>,
}

impl Resources {
    /// The resources of fork `f`. Any bytes are safe: a file that is no
    /// resource fork (the file chooser reads every file) or a damaged one
    /// gives an error, never a read past the end.
    pub fn parse(f: &[u8]) -> Result<Resources, Error> {
        const BAD: Error = Error::BadFork("not a resource fork, or damaged");
        if f.len() < 16 {
            return Err(Error::BadFork("too short"));
        }
        let u16_at = |o: usize| crate::bytes::try_be16(f, o).map(usize::from).ok_or(BAD);
        let u32_at = |o: usize| crate::bytes::try_be32(f, o).map(|v| v as usize).ok_or(BAD);
        let slice = |o: usize, len: usize| o.checked_add(len).and_then(|end| f.get(o..end)).ok_or(BAD);
        let data_off = u32_at(0)?;
        let map_off = u32_at(4)?;
        let tl = map_off + u16_at(map_off + 24)?;
        let nl = map_off + u16_at(map_off + 26)?;
        let types = (u16_at(tl)? + 1) & 0xffff;
        // the tables lie in the fork (no long loops over garbage)
        slice(tl + 2, types * 8)?;
        let mut map = BTreeMap::new();
        for t in 0..types {
            let e = tl + 2 + t * 8;
            let ty: [u8; 4] = slice(e, 4)?.try_into().unwrap();
            let count = u16_at(e + 4)? + 1;
            let refs = tl + u16_at(e + 6)?;
            slice(refs, count * 12)?;
            for r in 0..count {
                let re = refs + r * 12;
                let id = u16_at(re)? as u16 as i16;
                let name_off = u16_at(re + 2)?;
                let off = data_off + (u32_at(re + 4)? & 0xff_ffff);
                let len = u32_at(off)?;
                let data = slice(off + 4, len).map_err(|_| Error::BadFork("resource beyond the fork"))?.to_vec();
                let name = if name_off == 0xffff {
                    None
                } else {
                    let n = nl + name_off;
                    let size = usize::from(*f.get(n).ok_or(BAD)?);
                    Some(crate::text::mac_roman(slice(n + 1, size)?))
                };
                map.insert((ty, id), Resource { name, data });
            }
        }
        Ok(Resources { map })
    }

    pub fn get(&self, ty: &[u8; 4], id: i16) -> Result<&[u8], Error> {
        self.map
            .get(&(*ty, id))
            .map(|r| r.data.as_slice())
            .ok_or_else(|| Error::Missing(String::from_utf8_lossy(ty).into_owned(), id))
    }

    /// All ids of a type, ascending.
    pub fn ids(&self, ty: &[u8; 4]) -> Vec<i16> {
        self.map.keys().filter(|(t, _)| t == ty).map(|&(_, id)| id).collect()
    }
}

/// A resource fork holding one resource (no name, no attributes), as the
/// Resource Manager writes it: header, data, map.
pub fn single(ty: &[u8; 4], id: i16, data: &[u8]) -> Vec<u8> {
    fork(&[(*ty, id, data)])
}

/// A resource fork holding these resources (no names, no attributes).
pub fn fork(resources: &[([u8; 4], i16, &[u8])]) -> Vec<u8> {
    let mut types: Vec<[u8; 4]> = Vec::new();
    for (ty, _, _) in resources {
        if !types.contains(ty) {
            types.push(*ty);
        }
    }
    let data_len: usize = resources.iter().map(|r| 4 + r.2.len()).sum();
    // map: header copy (16), handle (4), file ref (2), attributes (2),
    // type list and name list offsets (2 + 2); the type list: count − 1
    // (2), 8 per type, then 12 per reference
    let type_list_len = 2 + 8 * types.len() + 12 * resources.len();
    let map_len = 28 + type_list_len;
    let head = |f: &mut Vec<u8>| {
        for v in [256, 256 + data_len, data_len, map_len] {
            f.extend_from_slice(&(v as u32).to_be_bytes());
        }
    };
    let mut f = Vec::new();
    head(&mut f);
    f.resize(256, 0);
    let mut offsets = Vec::new();
    for (_, _, data) in resources {
        offsets.push(f.len() - 256);
        f.extend_from_slice(&(data.len() as u32).to_be_bytes());
        f.extend_from_slice(data);
    }
    head(&mut f);
    f.extend_from_slice(&[0; 8]);
    f.extend_from_slice(&28u16.to_be_bytes());
    f.extend_from_slice(&(map_len as u16).to_be_bytes());
    f.extend_from_slice(&(types.len() as u16).wrapping_sub(1).to_be_bytes());
    let mut refs = Vec::new();
    let mut ref_at = 2 + 8 * types.len();
    for ty in &types {
        let of_type: Vec<usize> = (0..resources.len()).filter(|&k| resources[k].0 == *ty).collect();
        f.extend_from_slice(ty);
        f.extend_from_slice(&(of_type.len() as u16 - 1).to_be_bytes());
        f.extend_from_slice(&(ref_at as u16).to_be_bytes());
        ref_at += 12 * of_type.len();
        for k in of_type {
            refs.extend_from_slice(&resources[k].1.to_be_bytes());
            refs.extend_from_slice(&0xffffu16.to_be_bytes());
            refs.extend_from_slice(&(offsets[k] as u32).to_be_bytes());
            refs.extend_from_slice(&[0; 4]);
        }
    }
    f.extend_from_slice(&refs);
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_resource_fork_reads_back() {
        let f = single(b"HrSG", 0, &[1, 2, 3, 4, 5]);
        let r = Resources::parse(&f).unwrap();
        assert_eq!(r.get(b"HrSG", 0).unwrap(), &[1, 2, 3, 4, 5]);
        assert_eq!(r.ids(b"HrSG"), [0]);
        assert_eq!(r.map.len(), 1);
    }

    /// Any bytes give resources or an error, never a panic: the file
    /// chooser reads every file (a text file, a damaged fork) this way.
    #[test]
    fn any_bytes_parse_safely() {
        let fork = single(b"HrSG", 0, &[1, 2, 3, 4, 5]);
        // every fork cut short, and every byte of it changed
        for cut in 0..fork.len() {
            let _ = Resources::parse(&fork[..cut]);
        }
        for k in 0..fork.len() {
            for v in [0x00, 0x7f, 0x80, 0xff] {
                let mut f = fork.clone();
                f[k] = v;
                let _ = Resources::parse(&f);
            }
        }
        // made-up bytes (a fixed generator)
        let mut seed = 1u32;
        for len in [16, 64, 300, 9258] {
            for _ in 0..200 {
                let bytes: Vec<u8> = (0..len)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                        (seed >> 16) as u8
                    })
                    .collect();
                let _ = Resources::parse(&bytes);
            }
        }
        assert!(Resources::parse(b"just some text, no resource fork at all").is_err());
    }
}
