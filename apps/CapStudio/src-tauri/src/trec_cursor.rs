use crate::{error, render::CursorEvent};
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::Path};

const TRACK_SUFFIX: &[u8] = b"\x7a\x1f\x11\xe2\x83\xd0\x00\x17\xf2\x00\xbe\x7f";

pub fn read(path: &Path) -> Result<Vec<CursorEvent>, String> {
    let mut file = File::open(path).map_err(error)?;
    let len = file.metadata().map_err(error)?.len();
    let mut position = 0;
    while len.saturating_sub(position) >= 8 {
        let mut header = [0; 8];
        file.read_exact(&mut header).map_err(error)?;
        let mut size = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
        let mut prefix = 8;
        if size == 1 {
            let mut extended = [0; 8];
            file.read_exact(&mut extended).map_err(error)?;
            size = u64::from_be_bytes(extended);
            prefix = 16;
        }
        if size < prefix || size > len - position { break; }
        if &header[4..] == b"TSCM" && size - prefix <= 8_000_000 {
            let mut data = vec![0; (size - prefix) as usize];
            file.read_exact(&mut data).map_err(error)?;
            return positions(&data).ok_or("Unsupported TREC cursor metadata.".into());
        }
        position += size;
        file.seek(SeekFrom::Start(position)).map_err(error)?;
    }
    Err("TREC cursor metadata was not found.".into())
}

// shortcut: the verified Windows layout contains one capture rectangle and position samples.
// Leave other layouts, pointer images and clicks unchanged until their records can be verified.
fn positions(mut data: &[u8]) -> Option<Vec<CursorEvent>> {
    let mut bounds = None;
    let mut samples = None;
    while !data.is_empty() {
        let header = data.get(..40)?;
        if &header[..8] != b"\x00\x00\x00\x01DATA" { return None; }
        let size = usize::try_from(u64::from_be_bytes(header[8..16].try_into().ok()?)).ok()?;
        let block = data.get(40..size)?;
        if &header[16..19] == b"\x2b\x7b\x6a" && &header[20..32] == TRACK_SUFFIX
            && &header[32..36] == b"\x01\x00\x00\x00"
        {
            match (header[19], u32::from_le_bytes(header[36..40].try_into().ok()?)) {
                (0xf6, 24) if block.len() == 24 => bounds = Some(block),
                (0xf2, 16) if !block.is_empty() && block.len() % 16 == 0 => samples = Some(block),
                _ => {}
            }
        }
        data = data.get(size..)?;
    }
    let int = |bytes: &[u8]| f64::from(i32::from_le_bytes(bytes.try_into().unwrap()));
    let rect = bounds?;
    let (left, top, width, height) = (int(&rect[8..12]), int(&rect[12..16]), int(&rect[16..20]), int(&rect[20..24]));
    if width <= 0.0 || height <= 0.0 { return None; }
    let mut result: Vec<CursorEvent> = Vec::new();
    let mut previous = f64::NEG_INFINITY;
    for sample in samples?.chunks_exact(16) {
        let time = f64::from_le_bytes(sample[..8].try_into().ok()?);
        if !(-86_400.0..=86_400.0).contains(&time) || time < previous { return None; }
        previous = time;
        let x = (int(&sample[8..12]) - left) / width;
        let y = (int(&sample[12..]) - top) / height;
        let visible = (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
        let event = CursorEvent { ns: (time.max(0.0) * 1e9).round() as u64,
            x: x.clamp(0.0, 1.0), y: y.clamp(0.0, 1.0), visible, buttons: 0 };
        if let Some(last) = result.last_mut() && last.ns == event.ns { *last = event; }
        else { result.push(event); }
    }
    result.iter().any(|event| event.visible).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(kind: u8, stride: u32, data: &[u8]) -> Vec<u8> {
        let mut bytes = b"\x00\x00\x00\x01DATA".to_vec();
        bytes.extend((40 + data.len() as u64).to_be_bytes());
        bytes.extend([0x2b, 0x7b, 0x6a, kind]);
        bytes.extend(TRACK_SUFFIX);
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(stride.to_le_bytes());
        bytes.extend(data);
        bytes
    }

    #[test]
    fn windows_cursor_positions_use_the_capture_rectangle_and_reject_truncation() {
        let mut rect = 0_f64.to_le_bytes().to_vec();
        for value in [-100_i32, 50, 800, 400] { rect.extend(value.to_le_bytes()); }
        let mut data = block(0xf6, 24, &rect);
        let mut point = 0.5_f64.to_le_bytes().to_vec();
        for value in [300_i32, 150] { point.extend(value.to_le_bytes()); }
        data.extend(block(0xf2, 16, &point));
        let result = positions(&data).unwrap();
        assert_eq!((result[0].ns, result[0].x, result[0].y), (500_000_000, 0.5, 0.25));
        assert!(result[0].visible);
        assert!(positions(&data[..data.len() - 1]).is_none());
    }
}
