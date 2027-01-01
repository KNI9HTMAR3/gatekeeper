//! How browsers talk to such programs: the length as four bytes, then JSON.

use std::io::{self, ErrorKind, Read, Write};

/// Longer than any link that can be opened.
const MAX_MESSAGE: usize = 128 * 1024;

/// `None` once there is nothing more to read.
pub fn read(input: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0; 4];
    match input.read_exact(&mut length) {
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(None),
        other => other?,
    }
    let length = u32::from_ne_bytes(length) as usize;
    if length > MAX_MESSAGE {
        return Err(io::Error::new(ErrorKind::InvalidData, "message too long"));
    }
    let mut message = vec![0; length];
    input.read_exact(&mut message)?;
    Ok(Some(message))
}

pub fn write(output: &mut impl Write, message: &serde_json::Value) -> io::Result<()> {
    let body = message.to_string();
    output.write_all(&(body.len() as u32).to_ne_bytes())?;
    output.write_all(body.as_bytes())?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn messages_survive_the_trip_and_then_end() {
        let mut pipe = Vec::new();
        write(&mut pipe, &json!({"id": 1, "name": "Büro"})).unwrap();
        write(&mut pipe, &json!({"id": 2})).unwrap();
        let mut input = pipe.as_slice();
        let first = read(&mut input).unwrap().unwrap();
        assert_eq!(first, r#"{"id":1,"name":"Büro"}"#.as_bytes());
        assert!(read(&mut input).unwrap().is_some());
        assert!(read(&mut input).unwrap().is_none());
    }

    #[test]
    fn rejects_lengths_that_make_no_sense() {
        assert!(read(&mut [0xff; 8].as_slice()).is_err());
        assert!(read(&mut [9, 0, 0, 0, b'{'].as_slice()).is_err());
    }
}
