//! Structural checks for the CMYK output profile. Never alter the selected bytes.
use std::collections::{BTreeMap, BTreeSet};

fn number(b: &[u8]) -> usize {
    u32::from_be_bytes(b[..4].try_into().unwrap()) as usize
}

// Source profiles may describe a scanner or a display, unlike the print intent.
pub(super) fn source_matches(b: &[u8], components: i64) -> bool {
    b.len() >= 132
        && number(b) == b.len()
        && matches!(b[8], 2 | 4)
        && &b[36..40] == b"acsp"
        && matches!(&b[20..24], b"Lab " | b"XYZ ")
        && matches!(
            (components, &b[16..20]),
            (1, b"GRAY") | (3, b"RGB " | b"Lab ") | (4, b"CMYK")
        )
        && (1..=(b.len() - 132) / 12).contains(&number(&b[128..]))
}

// Validate the profile envelope, tag references and conversion directions.
// The print provider determines the press, stock and actual colour response.
pub(super) fn valid_icc(b: &[u8]) -> bool {
    if b.len() < 132
        || number(b) != b.len()
        || !matches!(b[8], 2 | 4)
        || &b[12..20] != b"prtrCMYK"
        || !matches!(&b[20..24], b"Lab " | b"XYZ ")
        || &b[36..40] != b"acsp"
        || number(&b[64..]) > 3
    {
        return false;
    }
    let count = number(&b[128..]);
    if count > 4096 || count > (b.len() - 132) / 12 {
        return false;
    }
    let end = 132 + 12 * count;
    let mut tags = BTreeMap::new();
    let mut ranges = BTreeSet::new();
    for entry in b[132..end].as_chunks::<12>().0 {
        let offset = number(&entry[4..]);
        let len = number(&entry[8..]);
        if offset < end
            || !offset.is_multiple_of(4)
            || len < 8
            || offset > b.len()
            || len > b.len() - offset
            || tags.insert(&entry[..4], &b[offset..offset + len]).is_some()
        {
            return false;
        }
        // Different intents can share one complete table. Partially overlapping
        // records make the bounds of the individual transforms ambiguous.
        ranges.insert((offset, offset + len));
    }
    if ranges
        .iter()
        .zip(ranges.iter().skip(1))
        .any(|(a, b)| a.1 > b.0)
    {
        return false;
    }
    let tag = |name: &[u8; 4]| tags.get(name.as_slice()).copied().unwrap_or_default();
    if !tag(b"wtpt").starts_with(b"XYZ ")
        || tag(b"wtpt").len() < 20
        || tag(b"cprt").is_empty()
        || !matches!(tag(b"desc").get(..4), Some(b"desc" | b"mluc"))
    {
        return false;
    }
    for name in [b"A2B0", b"A2B1", b"A2B2", b"B2A0", b"B2A1", b"B2A2"] {
        let data = tag(name);
        let (input, output) = if name[0] == b'A' { (4u8, 3u8) } else { (3, 4) };
        if data.len() < 32 || data[8..10] != [input, output] {
            return false;
        }
        match &data[..4] {
            b"mft1" | b"mft2" => {
                let grid = u64::from(data[10]);
                if grid < 2 || data.len() < 52 {
                    return false;
                }
                let (header, width, i, o) = if data[3] == b'1' {
                    (48, 1, 256, 256)
                } else {
                    (
                        52,
                        2,
                        u16::from_be_bytes([data[48], data[49]]) as u64,
                        u16::from_be_bytes([data[50], data[51]]) as u64,
                    )
                };
                if !(2..=4096).contains(&i)
                    || !(2..=4096).contains(&o)
                    || (data.len() as u64)
                        < header
                            + width
                                * (i * u64::from(input)
                                    + (grid.pow(input.into()) + o) * u64::from(output))
                {
                    return false;
                }
            }
            kind if b[8] == 4 && kind == if input == 4 { b"mAB " } else { b"mBA " } => {
                if !lut_v4(data) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

// ICC lutAToB/lutBToA store offsets in a fixed order, but the elements
// themselves can occur in any order. Bound each read by the next element.
fn lut_v4(data: &[u8]) -> bool {
    let offsets = [12, 16, 20, 24, 28].map(|at| number(&data[at..]));
    let [b, matrix, m, clut, a] = offsets;
    if offsets
        .iter()
        .any(|&pos| pos != 0 && (pos < 32 || !pos.is_multiple_of(4) || pos >= data.len()))
        || (matrix == 0) != (m == 0)
        || [a, b, clut].contains(&0)
        || (matrix != 0 && [a, b, m, clut].contains(&matrix))
        || [a, b, m].contains(&clut)
    {
        return false;
    }
    let element = |pos| {
        let end = offsets
            .iter()
            .copied()
            .filter(|&next| next > pos)
            .min()
            .unwrap_or(data.len());
        &data[pos..end]
    };
    // The A side is CMYK and the B side is the three-channel connection
    // space in both directions. A matrix, when present, acts on that side.
    if !curves(element(a), 4)
        || !curves(element(b), 3)
        || (matrix != 0 && (element(matrix).len() < 48 || !curves(element(m), 3)))
    {
        return false;
    }
    let table = element(clut);
    let input = usize::from(data[8]);
    if table.len() < 20 || !matches!(table[16], 1 | 2) || table[..input].iter().any(|&n| n < 2) {
        return false;
    }
    let points = table[..input]
        .iter()
        .map(|&n| u64::from(n))
        .product::<u64>();
    points * u64::from(data[9]) * u64::from(table[16]) <= (table.len() - 20) as u64
}

fn curves(mut data: &[u8], channels: usize) -> bool {
    for index in 0..channels {
        if data.len() < 12 {
            return false;
        }
        let bytes = match &data[..4] {
            b"curv" => {
                let count = number(&data[8..]);
                if count > (data.len() - 12) / 2 {
                    return false;
                }
                2 * count
            }
            b"para" => {
                let kind = u16::from_be_bytes([data[8], data[9]]);
                let Some(&params) = [1, 3, 4, 5, 7].get(usize::from(kind)) else {
                    return false;
                };
                4 * params
            }
            _ => return false,
        };
        let size = 12 + bytes;
        if size > data.len() {
            return false;
        }
        if index + 1 < channels {
            let Some(rest) = data.get(size.next_multiple_of(4)..) else {
                return false;
            };
            data = rest;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn transform(forward: bool) -> Vec<u8> {
        let mut data = vec![0; 32];
        let (input, output) = if forward { (4, 3) } else { (3, 4) };
        data[..4].copy_from_slice(if forward { b"mAB " } else { b"mBA " });
        data[8..10].copy_from_slice(&[input, output]);
        set(&mut data, 28, 32);
        for _ in 0..4 {
            data.extend_from_slice(b"curv\0\0\0\0\0\0\0\0");
        }
        set(&mut data, 12, 80);
        for _ in 0..3 {
            data.extend_from_slice(b"para\0\0\0\0\0\0\0\0\0\x01\0\0");
        }
        set(&mut data, 24, 128);
        data.resize(148 + (1 << input) * usize::from(output) * 2, 0);
        data[128..128 + usize::from(input)].fill(2);
        data[144] = 2;
        data
    }

    #[test]
    fn both_directions_require_complete_curves_and_grid() {
        for forward in [true, false] {
            let data = transform(forward);
            assert!(lut_v4(&data));
            for end in 32..data.len() {
                assert!(!lut_v4(&data[..end]), "{end}");
            }
            for (pos, value) in [
                (12, 36),
                (24, 32),
                (28, u32::MAX),
                (40, u32::MAX),
                (88, 5 << 16),
            ] {
                let mut broken = data.clone();
                set(&mut broken, pos, value);
                assert!(!lut_v4(&broken), "{pos}");
            }
            for (pos, value) in [(128, 1), (129, 255), (144, 0), (144, 3)] {
                let mut broken = data.clone();
                broken[pos] = value;
                assert!(!lut_v4(&broken));
            }
        }
    }

    #[test]
    fn matrix_and_intermediate_curves_are_paired_and_bounded() {
        let mut t = transform(true);
        let offset = t.len() as u32;
        t.extend_from_slice(&[0; 48]);
        set(&mut t, 16, offset);
        assert!(!lut_v4(&t));
        set(&mut t, 20, 80); // Reuse the B curves.
        assert!(lut_v4(&t));
        t.pop();
        assert!(!lut_v4(&t));
        set(&mut t, 16, 0);
        assert!(!lut_v4(&t));
    }
}
