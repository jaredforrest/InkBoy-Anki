/// A single input sample may request several UI effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Action(u32);

impl Action {
    pub const DRAW: Self = Self(1);
    pub const FOOTER: Self = Self(2);
    pub const REPLAY: Self = Self(4);
    pub const SUBMIT: Self = Self(8);
    pub const EXIT: Self = Self(16);
    pub const fn contains(self, action: Self) -> bool {
        self.0 & action.0 != 0
    }
    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl core::ops::BitOr for Action {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
impl core::ops::BitOrAssign for Action {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}
impl Rating {
    pub fn from_index(index: u32) -> Option<Self> {
        match index {
            0 => Some(Self::Again),
            1 => Some(Self::Hard),
            2 => Some(Self::Good),
            3 => Some(Self::Easy),
            _ => None,
        }
    }
}
