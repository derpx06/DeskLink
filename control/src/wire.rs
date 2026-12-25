//! What the app and the helper say to each other over the pipe (docs/FULL-CONTROL.md). The app compiles this file too.

use std::io::{Error, ErrorKind, Read, Result, Write};

use serde_json::Value;

/// Which helper this is. Raise it whenever the helper changes: a computer that has an older one is told to turn full control
/// off and on again, which is the only way a new one gets in.
#[allow(dead_code)] // each program uses its own end
pub(crate) const HELPER: &str = "1";

const MESSAGE: u8 = 0;
const PICTURE: u8 = 1;
/// Larger than any handshake or input packet.
const MOST_MESSAGE: usize = 256 * 1024;
const MOST_SIDE: u32 = 16_384;

#[derive(Debug, PartialEq)]
pub(crate) enum Frame {
    Message(Value),
    /// BGRA rows, the top one first.
    Picture {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
}

pub(crate) fn pipe_name(session: u32) -> String {
    format!(r"\\.\pipe\desklink-control-{session}")
}

pub(crate) fn write(out: &mut impl Write, frame: &Frame) -> Result<()> {
    let (kind, head, body) = match frame {
        Frame::Message(value) => (MESSAGE, Vec::new(), value.to_string().into_bytes()),
        Frame::Picture {
            width,
            height,
            pixels,
        } => {
            // One frame, and pixels are megabytes: not copied to be sent.
            let head = [width.to_le_bytes(), height.to_le_bytes()].concat();
            let size = (head.len() + pixels.len()) as u32;
            out.write_all(&[&size.to_le_bytes()[..], &[PICTURE], &head].concat())?;
            return out.write_all(pixels);
        }
    };
    let size = (head.len() + body.len()) as u32;
    out.write_all(&[&size.to_le_bytes()[..], &[kind], &head, &body].concat())
}

/// What the helper reads: an app has no pictures to send it, and could make it hold gigabytes with them.
#[allow(dead_code)]
pub(crate) fn read_message(from: &mut impl Read) -> Result<Value> {
    match read_any(from, false)? {
        Frame::Message(message) => Ok(message),
        Frame::Picture { .. } => Err(ErrorKind::InvalidData.into()),
    }
}

#[allow(dead_code)]
pub(crate) fn read(from: &mut impl Read) -> Result<Frame> {
    read_any(from, true)
}

fn read_any(from: &mut impl Read, pictures: bool) -> Result<Frame> {
    let bad = |what: &str| Error::new(ErrorKind::InvalidData, what.to_string());
    let mut head = [0u8; 5];
    from.read_exact(&mut head)?;
    let size = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    match head[4] {
        MESSAGE if size <= MOST_MESSAGE => {
            let mut body = vec![0; size];
            from.read_exact(&mut body)?;
            serde_json::from_slice(&body)
                .map(Frame::Message)
                .map_err(|_| bad("not a message"))
        }
        PICTURE if pictures && size >= 8 => {
            let mut sides = [0u8; 8];
            from.read_exact(&mut sides)?;
            let side =
                |at: usize| u32::from_le_bytes(sides[at..at + 4].try_into().unwrap_or([0; 4]));
            let (width, height) = (side(0), side(4));
            if !(1..=MOST_SIDE).contains(&width)
                || !(1..=MOST_SIDE).contains(&height)
                || width as usize * height as usize * 4 != size - 8
            {
                return Err(bad("not a picture"));
            }
            let mut pixels = vec![0; size - 8];
            from.read_exact(&mut pixels)?;
            Ok(Frame::Picture {
                width,
                height,
                pixels,
            })
        }
        _ => Err(bad("not a frame")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_come_back_as_they_were_and_damaged_ones_do_not() {
        let frames = [
            Frame::Message(serde_json::json!({"open": "phone"})),
            Frame::Picture {
                width: 2,
                height: 1,
                pixels: vec![1, 2, 3, 4, 5, 6, 7, 8],
            },
        ];
        let mut bytes = Vec::new();
        for frame in &frames {
            write(&mut bytes, frame).unwrap();
        }
        let mut from = bytes.as_slice();
        for frame in &frames {
            assert_eq!(&read(&mut from).unwrap(), frame);
        }
        assert!(read(&mut from).is_err());
        let picture = &bytes[bytes.len() - 21..];
        assert!(read(&mut &*picture).is_ok() && read_message(&mut &*picture).is_err());
        assert!(read(&mut &[255, 255, 255, 255, 0][..]).is_err());
        assert!(read(&mut &[12, 0, 0, 0, 1, 2, 0, 0, 0, 2, 0, 0, 0, 9, 9, 9, 9][..]).is_err());
        assert!(read(&mut &[1, 0, 0, 0, 7, 0][..]).is_err());
    }
}
