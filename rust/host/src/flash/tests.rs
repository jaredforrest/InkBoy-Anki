use super::*;
fn entry(kind: u8, subtype: u8, start: u32, size: u32) -> [u8; 32] {
    let mut result = [0; 32];
    result[..2].copy_from_slice(&0x50aau16.to_le_bytes());
    result[2] = kind;
    result[3] = subtype;
    result[4..8].copy_from_slice(&start.to_le_bytes());
    result[8..12].copy_from_slice(&size.to_le_bytes());
    result
}
#[test]
fn rejects_ambiguous_and_overlapping_slots() {
    let valid = entry(0, 0, 0x10000, 0x300000);
    assert_eq!(single_slot(&valid, 0x10000).unwrap(), 0x300000);
    assert!(single_slot(&valid, 0x20000).is_err());
    let mut table = valid.to_vec();
    table.extend(entry(1, 2, 0x20000, 0x1000));
    assert!(single_slot(&table, 0x10000).is_err());
    table.truncate(32);
    table.extend(entry(0, 0x10, 0x310000, 0x300000));
    assert!(single_slot(&table, 0x10000).is_err());
}
