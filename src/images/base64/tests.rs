//! Tests of base64.

use super::*;

#[test]
fn encoding_and_decoding_give_back_the_bytes_of_every_length() {
    let bytes: Vec<u8> = (0..=255).collect();
    for length in 0..10 {
        assert_eq!(
            decode(encode(&bytes[..length]).as_bytes()).unwrap(),
            &bytes[..length]
        );
    }
}

#[test]
fn the_encoding_matches_a_known_text() {
    assert_eq!(encode(b"Ruta!"), "UnV0YSE=");
    assert_eq!(decode(b"UnV0YSE").unwrap(), b"Ruta!");
}

#[test]
fn a_character_outside_the_alphabet_decodes_to_nothing() {
    assert_eq!(decode(b"UnV0*"), None);
}
