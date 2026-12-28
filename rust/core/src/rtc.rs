//! PCF85063 register encoding and UTC calendar arithmetic.
const STOP: u8 = 0x20;
const TWELVE_HOUR: u8 = 0x02;
const OSCILLATOR_STOPPED: u8 = 0x80;
const DAY: i64 = 86400;
fn from_bcd(value: u8, max: u8) -> Option<u8> {
    let decimal = (value >> 4) * 10 + (value & 15);
    ((value & 15) < 10 && decimal <= max).then_some(decimal)
}
fn bcd(value: u8) -> u8 {
    ((value / 10) << 4) | (value % 10)
}
fn leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}
fn year_days(year: i64) -> i64 {
    if leap(year) { 366 } else { 365 }
}
fn month_days(year: i64, month: i64) -> i64 {
    match month {
        2 => {
            if leap(year) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn decode_hour(control: u8, value: u8) -> Option<u8> {
    let hour = if control & TWELVE_HOUR != 0 {
        let hour = from_bcd(value & 0x1f, 12)?;
        if hour == 0 {
            return None;
        }
        hour % 12 + if value & 0x20 != 0 { 12 } else { 0 }
    } else {
        from_bcd(value & 0x3f, 23)?
    };
    Some(hour)
}

pub fn decode(control: u8, time: &[u8; 7]) -> Option<i64> {
    if time[0] & OSCILLATOR_STOPPED != 0 || control & STOP != 0 {
        return None;
    }
    let second = from_bcd(time[0] & 0x7f, 59)?;
    let minute = from_bcd(time[1] & 0x7f, 59)?;
    let day = from_bcd(time[3] & 0x3f, 31)?;
    let month = from_bcd(time[5] & 0x1f, 12)?;
    let year = 2000 + i64::from(from_bcd(time[6], 99)?);
    if day == 0 || month == 0 || i64::from(day) > month_days(year, i64::from(month)) {
        return None;
    }
    let hour = decode_hour(control, time[2])?;
    let mut days = 0;
    for y in 1970..year {
        days += year_days(y);
    }
    for m in 1..i64::from(month) {
        days += month_days(year, m);
    }
    days += i64::from(day) - 1;
    Some(days * DAY + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second))
}
pub const MIN_EPOCH: i64 = 946684800;
pub const MAX_EPOCH: i64 = 4102444799;

pub fn encode(control: u8, epoch: i64) -> Option<([u8; 2], [u8; 8])> {
    if !(MIN_EPOCH..=MAX_EPOCH).contains(&epoch) {
        return None;
    }
    let mut days = epoch.div_euclid(DAY);
    let within = epoch.rem_euclid(DAY);
    let weekday = (days + 4).rem_euclid(7) as u8;
    let mut year = 1970;
    while days >= year_days(year) {
        days -= year_days(year);
        year += 1;
    }
    let mut month = 1;
    while days >= month_days(year, month) {
        days -= month_days(year, month);
        month += 1;
    }
    Some((
        [0, control & !(STOP | TWELVE_HOUR)],
        [
            0x04,
            bcd((within % 60) as u8),
            bcd((within / 60 % 60) as u8),
            bcd((within / 3600) as u8),
            bcd((days + 1) as u8),
            weekday,
            bcd(month as u8),
            bcd((year % 100) as u8),
        ],
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_and_oscillator_status() {
        for epoch in [946684800, 1709164800, 1735689600, 1798015311, 4102444799] {
            let (_, bytes) = encode(0x22, epoch).unwrap();
            assert_eq!(decode(0, bytes[1..].try_into().unwrap()), Some(epoch));
        }
        assert_eq!(decode(2, &[0, 0, 0x32, 1, 0, 1, 0x25]), Some(1735732800));
        assert!(decode(0, &[0x80, 0, 0, 1, 0, 1, 0x25]).is_none());
        assert!(decode(0, &[0, 0, 0, 0x31, 0, 2, 0x25]).is_none());
        assert!(decode(0, &[0, 0, 0, 0x29, 0, 2, 0x25]).is_none());
        assert!(decode(0, &[0, 0, 0, 0x29, 0, 2, 0x24]).is_some());
        assert!(encode(0, MIN_EPOCH - 1).is_none());
        assert!(encode(0, MAX_EPOCH + 1).is_none());
        assert!(encode(0, i64::MAX).is_none());
        assert!(decode(0, &[0x6a, 0, 0, 1, 0, 1, 0x25]).is_none());
    }
}
