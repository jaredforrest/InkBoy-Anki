//! Decimal USB calibration protocol. Reject incomplete and out-of-range
//! settings before any display configuration or power-on.
pub struct Calibration {
    pub doses: [u8; 6],
    pub holds: u16,
    pub span: i8,
    pub deltas: Option<[i8; 4]>,
}

fn next_numbers<const N: usize, T: Default + Copy + core::str::FromStr>(
    input: &mut core::str::SplitAsciiWhitespace<'_>,
) -> Option<[T; N]> {
    let mut result = [T::default(); N];
    for item in &mut result {
        *item = input.next()?.parse().ok()?;
    }
    Some(result)
}
fn valid(doses: &[u8], holds: u16, deltas: &[i8]) -> bool {
    holds & 0x8421 == 0x8421
        && doses.iter().all(|n| (1..=12).contains(n))
        && deltas.iter().all(|n| (-3..=3).contains(n))
}
impl Calibration {
    pub fn parse(input: &[u8], matched: bool) -> Option<Self> {
        let mut fields = core::str::from_utf8(input).ok()?.split_ascii_whitespace();
        let doses = next_numbers(&mut fields)?;
        let holds = fields.next()?.parse().ok()?;
        let span = fields.next()?.parse().ok()?;
        let deltas = if matched && fields.clone().next().is_some() {
            Some(next_numbers(&mut fields)?)
        } else {
            None
        };
        if fields.next().is_some()
            || !(0..=2).contains(&span)
            || (matched && span != 0)
            || !valid(
                &doses,
                holds,
                deltas.as_ref().map_or(&[], |d: &[i8; 4]| d.as_slice()),
            )
        {
            return None;
        }
        Some(Self {
            doses,
            holds,
            span,
            deltas,
        })
    }
    pub fn shifted(&self, offset: i8) -> [u8; 6] {
        self.doses
            .map(|dose| (dose as i8 + offset).clamp(1, 12) as u8)
    }
    pub fn offsets(&self) -> [i8; 6] {
        let half = (self.span + 1) / 2;
        [-self.span, -half, 0, 0, half, self.span]
    }
}
pub struct Freeze {
    pub holds: u16,
    pub doses: [u8; 12],
    pub deltas: [i8; 5],
}
impl Freeze {
    pub fn parse(input: &[u8]) -> Option<Self> {
        let mut fields = core::str::from_utf8(input).ok()?.split_ascii_whitespace();
        let holds = fields.next()?.parse().ok()?;
        let doses = next_numbers(&mut fields)?;
        let deltas = next_numbers(&mut fields)?;
        (fields.next().is_none() && valid(&doses, holds, &deltas)).then_some(Self {
            holds,
            doses,
            deltas,
        })
    }
}
