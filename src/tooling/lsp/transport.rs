use std::io::{self, BufRead, Write};

use serde_json::Value;

pub fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut content_length = 0;
    let mut buffer = String::new();

    loop {
        buffer.clear();
        let bytes_read = reader.read_line(&mut buffer)?;

        if bytes_read == 0 {
            return Ok(None); // End of stream
        }

        if buffer == "\r\n" {
            break; // End of headers
        }

        if let Some(length_str) = buffer.strip_prefix("Content-Length: ") {
            content_length = length_str
                .trim()
                .parse::<usize>()
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        }
    }

    let mut content_buffer = vec![0; content_length];
    reader.read_exact(&mut content_buffer)?;

    let message = serde_json::from_slice(&content_buffer)?;
    Ok(Some(message))
}

pub fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let message_bytes = serde_json::to_vec(message)?;
    let content_len = message_bytes.len();

    write!(writer, "Content-Length: {}\r\n\r\n", content_len)?;
    writer.write_all(&message_bytes)?;
    writer.flush()
}
