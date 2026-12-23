//! Shared 200×200 display viewport ABI.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub x: u8,
    pub y: u8,
    pub width: u8,
    pub height: u8,
}
crate::target_abi::layout!(View, GAME_VIEW_T_SIZE, GAME_VIEW_T_ALIGN,
    x => GAME_VIEW_T_x,
    y => GAME_VIEW_T_y,
    width => GAME_VIEW_T_width,
    height => GAME_VIEW_T_height,
);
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
