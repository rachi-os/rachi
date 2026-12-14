//! One frame: a length (4 bytes, big endian) and that many bytes.

use std::io::{self, Read, Write};

use zeroize::Zeroizing;

/// The longest payload a frame may carry; a longer length is refused before any byte is read.
pub const MAX_FRAME_BYTES: usize = 1024;

#[derive(Debug)]
pub enum FrameError {
    /// The stream failed or ended, also in the middle of a frame.
    Io(io::Error),
    /// The announced length is over `MAX_FRAME_BYTES`.
    TooLarge(usize),
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "stream: {error}"),
            Self::TooLarge(length) => {
                write!(formatter, "frame of {length} bytes is over the limit")
            }
        }
    }
}

impl std::error::Error for FrameError {}

impl From<io::Error> for FrameError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Writes one frame as a single write; the copy that holds the payload is zeroed afterwards.
pub fn write_frame(stream: &mut impl Write, payload: &[u8]) -> Result<(), FrameError> {
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(payload.len()));
    }
    let mut buffer = Zeroizing::new(Vec::with_capacity(payload.len() + 4));
    buffer.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    buffer.extend_from_slice(payload);
    stream.write_all(&buffer)?;
    stream.flush()?;
    Ok(())
}

/// Reads one frame. `Ok(None)` is the clean end of the stream between two frames.
pub fn read_frame(stream: &mut impl Read) -> Result<Option<Zeroizing<Vec<u8>>>, FrameError> {
    let mut header = [0_u8; 4];
    let mut filled = 0;
    while filled < header.len() {
        match stream.read(&mut header[filled..])? {
            0 if filled == 0 => return Ok(None),
            0 => return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
            count => filled += count,
        }
    }
    let length = u32::from_be_bytes(header) as usize;
    if length > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(length));
    }
    let mut payload = Zeroizing::new(vec![0_u8; length]);
    stream.read_exact(&mut payload)?;
    Ok(Some(payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut wire = Vec::new();
        write_frame(&mut wire, b"secret").unwrap();
        let read = read_frame(&mut wire.as_slice()).unwrap().unwrap();
        assert_eq!(read.as_slice(), b"secret");
    }

    #[test]
    fn empty_stream_is_the_end() {
        assert!(read_frame(&mut [].as_slice()).unwrap().is_none());
    }

    #[test]
    fn oversized_length_is_refused_before_reading() {
        let wire = ((MAX_FRAME_BYTES + 1) as u32).to_be_bytes();
        assert!(matches!(
            read_frame(&mut wire.as_slice()),
            Err(FrameError::TooLarge(_))
        ));
    }

    #[test]
    fn oversized_payload_is_not_written() {
        let mut wire = Vec::new();
        let payload = vec![0_u8; MAX_FRAME_BYTES + 1];
        assert!(matches!(
            write_frame(&mut wire, &payload),
            Err(FrameError::TooLarge(_))
        ));
        assert!(wire.is_empty());
    }

    #[test]
    fn cut_frame_is_an_error() {
        let wire = [0, 0, 0, 5, b'a'];
        assert!(matches!(
            read_frame(&mut wire.as_slice()),
            Err(FrameError::Io(_))
        ));
    }
}
