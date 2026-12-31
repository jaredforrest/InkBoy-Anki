//! Independent field-for-field mirror of game_audio_config_t from game_audio.h.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Config {
    pub(super) mclk: i32,
    pub(super) bclk: i32,
    pub(super) ws: i32,
    pub(super) dout: i32,
    pub(super) i2c_port: i32,
    pub(super) sda: i32,
    pub(super) scl: i32,
    pub(super) rail: i32,
    pub(super) rail_active_low: bool,
    pub(super) amp: i32,
    pub(super) task_core: i32,
    pub(super) task_priority: u32,
    pub(super) task_stack: u32,
    pub(super) queue_blocks: u32,
    pub(super) dma_desc_count: u32,
    pub(super) dma_frame_count: u32,
    pub(super) volume_db: f32,
}
pub(super) const BOARD: Config = Config {
    mclk: 14,
    bclk: 15,
    ws: 38,
    dout: 45,
    i2c_port: 0,
    sda: 47,
    scl: 48,
    rail: 42,
    rail_active_low: true,
    amp: 46,
    task_core: -1,
    task_priority: 3,
    task_stack: 4096,
    queue_blocks: 4,
    dma_desc_count: 6,
    dma_frame_count: 256,
    volume_db: -12.,
};

const _: () = {
    assert!(std::mem::size_of::<Config>() == 68);
    assert!(std::mem::offset_of!(Config, amp) == 36);
    assert!(std::mem::offset_of!(Config, volume_db) == 64);
};
