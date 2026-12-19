//! docs/design/07-cryptography-design.md §7.7: an export made by an earlier release still
//! opens. The file below was written by age 0.12.1 (KeyHarbor 0.3.1) for a synthetic
//! passphrase; if raising age breaks this, people's backups no longer import.

use keyharbor_crypto::export::{Passphrase, decrypt_age};

const PASSPHRASE: &str = "KH-SYNTH-fixture-passphrase";
const AGE_0_12_FILE_HEX: &str = "6167652d656e6372797074696f6e2e6f72672f76310a2d3e207363727970742032686f7332384730524e31637a5142707174395658672031340a77506f4a573437674149426f6e434f554149397435795a5448515750315349512f736462634b7133626f550a2d2d2d206877654a627a34316c6e45584d33785638336762345561774d3735546267566c365767676b5841356e30590a500b72b0725144f953393f963406faad10ba49ebc55e2b5095f2afebab9fd995b9f2880bcbe43c86dd2bf5a895dfc33d3a74f32ce95186";

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

#[test]
fn an_export_written_by_age_0_12_still_opens() {
    let file = unhex(AGE_0_12_FILE_HEX);
    let plain = decrypt_age(Passphrase::new(PASSPHRASE.into()), &file).unwrap();
    assert_eq!(&plain[..], b"KH-SYNTH export fixture");
    assert!(decrypt_age(Passphrase::new("wrong".into()), &file).is_err());
}
