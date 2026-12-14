use crate::prelude::*;

use bytes::{Buf, BytesMut};
use std::io::Error;
use tokio_util::codec::Decoder;

const HEADER: [u8; 2] = [161, 26];

// Frame length includes the 6 bytes of header, protocol and length. The shortest is a TCP function
// and datalog with no data. The longest seen is under 300 bytes; anything much over that means we
// aren't really looking at the start of a frame.
const MIN_FRAME_LEN: usize = 18;
const MAX_FRAME_LEN: usize = 1024;

pub struct PacketDecoder(());

impl PacketDecoder {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(())
    }

    // Discard bytes up to the next thing that could be a header.
    fn skip_to_header(src: &mut BytesMut) {
        let skip = src
            .windows(2)
            .position(|w| w == HEADER)
            .unwrap_or_else(|| match src.last() {
                // might be the first half of a header
                Some(b) if *b == HEADER[0] => src.len() - 1,
                _ => src.len(),
            });

        warn!("161, 26 header not found, skipping {} bytes", skip);
        src.advance(skip);
    }
}

// Anything we can't decode is logged and skipped rather than returned as an error. An error would
// make us drop the connection, and reconnecting is expensive for the inverter.
impl Decoder for PacketDecoder {
    type Item = Packet;
    type Error = Error;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Self::Item>, Self::Error> {
        loop {
            if src.len() < 6 {
                // not enough data to read packet length
                return Ok(None);
            }

            if src[0..2] != HEADER {
                Self::skip_to_header(src);
                continue;
            }

            // protocol is in src[2..4], not used here yet

            // the length in the packet excludes the first 6 bytes, re-add those to make maths easier
            let frame_len = 6 + usize::from(u16::from_le_bytes([src[4], src[5]]));

            if !(MIN_FRAME_LEN..=MAX_FRAME_LEN).contains(&frame_len) {
                warn!("ignoring header with bad frame length {}", frame_len);
                src.advance(HEADER.len());
                continue;
            }

            if src.len() < frame_len {
                // partial frame
                src.reserve(frame_len - src.len());
                return Ok(None);
            }

            let data = src.split_to(frame_len);

            debug!("{} bytes in: {:?}", data.len(), &data[..]);

            match lxp::packet::Parser::parse(&data) {
                Ok(packet) => return Ok(Some(packet)),
                Err(e) => warn!("ignoring undecodable packet: {} - {:?}", e, &data[..]),
            }
        }
    }
}
