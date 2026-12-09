use eira::runtime::host_value::HostValue;

use crate::reader::Reader;

const EMPTY: u8 = 0;
const NUM: u8 = 1;
const TEXT: u8 = 2;
const TRUTH: u8 = 3;
const LIST: u8 = 4;
const MAP: u8 = 5;

pub fn encode(value: &HostValue, out: &mut Vec<u8>) {
    match value {
        HostValue::Empty => out.push(EMPTY),
        HostValue::Num(num) => {
            out.push(NUM);
            out.extend_from_slice(&num.to_le_bytes());
        }
        HostValue::Text(text) => {
            out.push(TEXT);
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        HostValue::Truth(truth) => {
            out.push(TRUTH);
            out.push(*truth as u8);
        }
        HostValue::List(list) => {
            out.push(LIST);
            out.extend_from_slice(&(list.len() as u32).to_le_bytes());
            for item in list {
                encode(item, out);
            }
        }
        HostValue::Map(map) => {
            out.push(MAP);
            out.extend_from_slice(&(map.len() as u32).to_le_bytes());
            for (key, value) in map {
                encode(key, out);
                encode(value, out);
            }
        }
    }
}

pub fn decode(bytes: &[u8]) -> Result<HostValue, String> {
    let mut reader = Reader::new(bytes);
    let val = decode_value(&mut reader, 0)?;
    if reader.pos != bytes.len() {
        return Err("Extra bytes after decoding value. Something went terribly wrong!".to_string());
    }
    Ok(val)
}

pub(crate) const MAX_DEPTH: usize = 256;

fn decode_value(reader: &mut Reader, depth: usize) -> Result<HostValue, String> {
    if depth > MAX_DEPTH {
        return Err("Maximum nesting depth exceeded while decoding value".to_string());
    }
    match reader.read_u8()? {
        EMPTY => Ok(HostValue::Empty),
        NUM => Ok(HostValue::Num(reader.read_f64()?)),
        TEXT => {
            let len = reader.read_u32()? as usize;
            let text_bytes = reader.read_bytes(len)?;
            let text = String::from_utf8(text_bytes.to_vec())
                .map_err(|_| "Invalid UTF-8 string".to_string())?;
            Ok(HostValue::Text(text))
        }
        TRUTH => {
            let truth_byte = reader.read_u8()?;
            match truth_byte {
                0 => Ok(HostValue::Truth(false)),
                1 => Ok(HostValue::Truth(true)),
                _ => Err("Invalid truth value".to_string()),
            }
        }
        LIST => {
            let len = reader.read_u32()? as usize;
            let mut list = Vec::new();
            for _ in 0..len {
                list.push(decode_value(reader, depth + 1)?);
            }
            Ok(HostValue::List(list))
        }
        MAP => {
            let len = reader.read_u32()? as usize;
            let mut map = Vec::new();
            for _ in 0..len {
                let key = decode_value(reader, depth + 1)?;
                let value = decode_value(reader, depth + 1)?;
                map.push((key, value));
            }
            Ok(HostValue::Map(map))
        }
        _ => Err("Unknown type tag".to_string()),
    }
}
