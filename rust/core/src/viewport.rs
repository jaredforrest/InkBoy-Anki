//! Shared 200×200 display viewport ABI.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub x: u8,
    pub y: u8,
    pub width: u8,
    pub height: u8,
}
pub const FILL: View = View {
    x: 0,
    y: 10,
    width: 200,
    height: 180,
};
pub const CLASSIC: View = View {
    x: 20,
    y: 28,
    width: 160,
    height: 144,
};
