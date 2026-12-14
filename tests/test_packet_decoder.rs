mod common;
use common::*;

use {
    bytes::BytesMut,
    lxp::packet::{DeviceFunction, TranslatedData},
    lxp::packet_decoder::PacketDecoder,
    tokio_util::codec::Decoder,
};

fn decode_all(input: &[u8]) -> Vec<TranslatedData> {
    let mut buf = BytesMut::from(input);
    let mut r = Vec::new();
    while let Some(packet) = PacketDecoder::new().decode(&mut buf).unwrap() {
        match packet {
            Packet::TranslatedData(td) => r.push(td),
            _ => panic!("unexpected packet"),
        }
    }
    r
}

fn good() -> (Vec<u8>, TranslatedData) {
    (
        read_reply_frame(3, 12, &[22, 6]),
        translated_data(DeviceFunction::ReadHold, 12, vec![22, 6]),
    )
}

#[test]
fn decodes_error_replies() {
    for (function, expected) in [
        (3, DeviceFunction::ReadHoldError),
        (4, DeviceFunction::ReadInputError),
        (6, DeviceFunction::WriteSingleError),
        (16, DeviceFunction::WriteMultiError),
    ] {
        assert_eq!(
            decode_all(&error_reply_frame(function, 200, 2)),
            vec![translated_data(expected, 200, vec![2])]
        );
    }
}

#[test]
fn skips_undecodable_frames() {
    let mut bad_checksum = read_reply_frame(3, 0, &[1, 2]);
    *bad_checksum.last_mut().unwrap() ^= 0xff;

    let mut unknown_tcp_function = read_reply_frame(3, 0, &[1, 2]);
    unknown_tcp_function[7] = 1;

    let unknown_device_function = read_reply_frame(99, 0, &[1, 2]);
    let half_a_register = read_reply_frame(3, 0, &[1, 2, 3]);
    let no_registers = read_reply_frame(3, 0, &[]);

    for bad in [
        bad_checksum,
        unknown_tcp_function,
        unknown_device_function,
        half_a_register,
        no_registers,
    ] {
        let (frame, expected) = good();
        assert_eq!(decode_all(&[bad, frame].concat()), vec![expected]);
    }
}

#[test]
fn finds_next_header_after_garbage() {
    for garbage in [
        &[1, 2, 3, 4, 5, 6, 7, 8][..],
        &[161, 161][..],
        &[161, 26, 2, 0, 0, 0][..],     // too short to be a frame
        &[161, 26, 2, 0, 255, 255][..], // too long
    ] {
        let (frame, expected) = good();
        assert_eq!(decode_all(&[garbage, &frame].concat()), vec![expected]);
    }
}

#[test]
fn finds_header_split_across_reads() {
    let (frame, expected) = good();
    let mut decoder = PacketDecoder::new();

    let mut buf = BytesMut::from(&[1, 2, 3, 4, 5, 6, frame[0]][..]);
    assert_eq!(decoder.decode(&mut buf).unwrap(), None);
    buf.extend_from_slice(&frame[1..10]);
    assert_eq!(decoder.decode(&mut buf).unwrap(), None);
    buf.extend_from_slice(&frame[10..]);
    assert_eq!(
        decoder.decode(&mut buf).unwrap(),
        Some(Packet::TranslatedData(expected))
    );
}

#[test]
fn decodes_frames_over_255_bytes() {
    for count in [109, 110, 118, 127] {
        let values = vec![1; count * 2];
        assert_eq!(
            decode_all(&read_reply_frame(4, 0, &values)),
            vec![translated_data(DeviceFunction::ReadInput, 0, values)]
        );
    }
}
