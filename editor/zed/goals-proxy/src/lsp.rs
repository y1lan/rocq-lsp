use serde_json::Value;
use std::io::{self, BufRead, Write};

/// Reads a single LSP JSON-RPC message framed by `Content-Length` headers.
/// Returns `Ok(None)` on clean EOF before any header bytes are read.
pub fn read_message<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "EOF while reading LSP headers",
            ));
        }

        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            if saw_any_header {
                break;
            }
            continue;
        }

        saw_any_header = true;
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                let len = value.trim().parse::<usize>().map_err(|e| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("invalid Content-Length header `{value}`: {e}"),
                    )
                })?;
                content_length = Some(len);
            }
        }
    }

    let len = content_length.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "missing Content-Length header in LSP message",
        )
    })?;

    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;

    let value: Value = serde_json::from_slice(&body)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("invalid JSON: {e}")))?;
    Ok(Some(value))
}

/// Writes a single LSP JSON-RPC message with a `Content-Length` header and flushes.
pub fn write_message<W: Write>(writer: &mut W, msg: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(msg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("serialize JSON: {e}")))?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn round_trip_lsp_messages() {
        let m1 = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
        let m2 = serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}});

        let mut buf = Vec::new();
        write_message(&mut buf, &m1).unwrap();
        write_message(&mut buf, &m2).unwrap();

        let mut cursor = Cursor::new(buf);
        assert_eq!(read_message(&mut cursor).unwrap(), Some(m1));
        assert_eq!(read_message(&mut cursor).unwrap(), Some(m2));
        assert_eq!(read_message(&mut cursor).unwrap(), None);
    }
}
