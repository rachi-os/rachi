//! The child's side: read a password, ask the backend, answer one byte.

use std::io::{Read, Write};

use crate::backend::Backend;
use crate::frame::{FrameError, read_frame, write_frame};

pub const YES: u8 = 1;
pub const NO: u8 = 0;

/// Answers requests until the parent closes the stream (`Ok`). A broken or oversized request
/// ends the loop with the error, after the answer "no" when the stream still allows one.
pub fn serve(
    stream: &mut (impl Read + Write),
    backend: &mut impl Backend,
) -> Result<(), FrameError> {
    loop {
        match read_frame(stream) {
            Ok(None) => return Ok(()),
            Ok(Some(password)) => {
                let answer = if backend.check(&password) { YES } else { NO };
                write_frame(stream, &[answer])?;
            }
            Err(error) => {
                let _ = write_frame(stream, &[NO]);
                return Err(error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use zeroize::Zeroizing;

    struct Fixed;
    impl Backend for Fixed {
        fn check(&mut self, password: &Zeroizing<Vec<u8>>) -> bool {
            password.as_slice() == b"right"
        }
    }

    struct Duplex {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Duplex {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.input.read(buffer)
        }
    }
    impl Write for Duplex {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            self.output.write(buffer)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn answers_each_request_with_one_byte() {
        let mut input = Vec::new();
        write_frame(&mut input, b"right").unwrap();
        write_frame(&mut input, b"wrong").unwrap();
        let mut duplex = Duplex {
            input: Cursor::new(input),
            output: Vec::new(),
        };
        serve(&mut duplex, &mut Fixed).unwrap();
        assert_eq!(duplex.output, [0, 0, 0, 1, YES, 0, 0, 0, 1, NO]);
    }
}
