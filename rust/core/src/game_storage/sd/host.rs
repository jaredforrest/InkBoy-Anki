//! Legacy SDMMC_HOST_DEFAULT for the pinned ESP-IDF. Compare every field to the SDK.
use super::{
    SD_FLAGS, SDMMC_CURRENT_LIMIT_200MA, SDMMC_DELAY_PHASE_0, SDMMC_DRIVER_STRENGTH_B,
    SDMMC_FREQ_DEFAULT, SDMMC_HOST_SLOT_1, c_void, ptr,
};
unsafe extern "C" {
    fn sdmmc_host_init() -> i32;
    fn sdmmc_host_set_bus_width(slot: i32, width: usize) -> i32;
    fn sdmmc_host_get_slot_width(slot: i32) -> usize;
    fn sdmmc_host_set_bus_ddr_mode(slot: i32, ddr: bool) -> i32;
    fn sdmmc_host_set_card_clk(slot: i32, hz: u32) -> i32;
    fn sdmmc_host_set_cclk_always_on(slot: i32, always_on: bool) -> i32;
    fn sdmmc_host_do_transaction(slot: i32, command: *mut c_void) -> i32;
    fn sdmmc_host_deinit_slot(slot: i32) -> i32;
    fn sdmmc_host_io_int_enable(slot: i32) -> i32;
    fn sdmmc_host_io_int_wait(slot: i32, ticks: u32) -> i32;
    fn sdmmc_host_get_real_freq(slot: i32, freq: *mut i32) -> i32;
    fn sdmmc_host_set_input_delay(slot: i32, phase: u32) -> i32;
    fn sdmmc_host_set_input_delayline(slot: i32, line: u32) -> i32;
    fn sdmmc_host_check_buffer_alignment(slot: i32, buffer: *const c_void, size: usize) -> bool;
    fn sdmmc_host_is_slot_set_to_uhs1(slot: i32, is_uhs1: *mut bool) -> i32;
}
#[repr(C)]
pub(super) struct Host {
    flags: u32,
    slot: i32,
    max_freq_khz: i32,
    io_voltage: f32,
    driver_strength: u32,
    current_limit: u32,
    init: *const c_void,
    set_bus_width: *const c_void,
    get_bus_width: *const c_void,
    set_bus_ddr_mode: *const c_void,
    set_card_clk: *const c_void,
    set_cclk_always_on: *const c_void,
    do_transaction: *const c_void,
    deinit_p: *const c_void,
    io_int_enable: *const c_void,
    io_int_wait: *const c_void,
    command_timeout_ms: i32,
    get_real_freq: *const c_void,
    input_delay_phase: u32,
    set_input_delay: *const c_void,
    set_input_delayline: *const c_void,
    unaligned_multi_block_rw_max_chunk_size: usize,
    dma_aligned_buffer: *mut c_void,
    pwr_ctrl_handle: *mut c_void,
    check_buffer_alignment: *const c_void,
    is_slot_set_to_uhs1: *const c_void,
}
crate::target_abi::layout!(Host,SD_SIZE,SD_ALIGN,
flags=>SD_flags,
slot=>SD_slot,
max_freq_khz=>SD_max_freq_khz,
io_voltage=>SD_io_voltage,
driver_strength=>SD_driver_strength,
current_limit=>SD_current_limit,
init=>SD_init,
set_bus_width=>SD_set_bus_width,
get_bus_width=>SD_get_bus_width,
set_bus_ddr_mode=>SD_set_bus_ddr_mode,
set_card_clk=>SD_set_card_clk,
set_cclk_always_on=>SD_set_cclk_always_on,
do_transaction=>SD_do_transaction,
deinit_p=>SD_deinit_p,
io_int_enable=>SD_io_int_enable,
io_int_wait=>SD_io_int_wait,
command_timeout_ms=>SD_command_timeout_ms,
get_real_freq=>SD_get_real_freq,
input_delay_phase=>SD_input_delay_phase,
set_input_delay=>SD_set_input_delay,
set_input_delayline=>SD_set_input_delayline,
unaligned_multi_block_rw_max_chunk_size=>SD_unaligned_multi_block_rw_max_chunk_size,
dma_aligned_buffer=>SD_dma_aligned_buffer,
pwr_ctrl_handle=>SD_pwr_ctrl_handle,
check_buffer_alignment=>SD_check_buffer_alignment,
is_slot_set_to_uhs1=>SD_is_slot_set_to_uhs1,
);
pub(super) fn defaults() -> Host {
    Host {
        flags: SD_FLAGS as u32,
        slot: SDMMC_HOST_SLOT_1 as i32,
        max_freq_khz: SDMMC_FREQ_DEFAULT as i32,
        io_voltage: 3.3,
        driver_strength: SDMMC_DRIVER_STRENGTH_B as u32,
        current_limit: SDMMC_CURRENT_LIMIT_200MA as u32,
        init: sdmmc_host_init as *const c_void,
        set_bus_width: sdmmc_host_set_bus_width as *const c_void,
        get_bus_width: sdmmc_host_get_slot_width as *const c_void,
        set_bus_ddr_mode: sdmmc_host_set_bus_ddr_mode as *const c_void,
        set_card_clk: sdmmc_host_set_card_clk as *const c_void,
        set_cclk_always_on: sdmmc_host_set_cclk_always_on as *const c_void,
        do_transaction: sdmmc_host_do_transaction as *const c_void,
        deinit_p: sdmmc_host_deinit_slot as *const c_void,
        io_int_enable: sdmmc_host_io_int_enable as *const c_void,
        io_int_wait: sdmmc_host_io_int_wait as *const c_void,
        command_timeout_ms: 0,
        get_real_freq: sdmmc_host_get_real_freq as *const c_void,
        input_delay_phase: SDMMC_DELAY_PHASE_0 as u32,
        set_input_delay: sdmmc_host_set_input_delay as *const c_void,
        set_input_delayline: sdmmc_host_set_input_delayline as *const c_void,
        unaligned_multi_block_rw_max_chunk_size: 16,
        dma_aligned_buffer: ptr::null_mut(),
        pwr_ctrl_handle: ptr::null_mut(),
        check_buffer_alignment: sdmmc_host_check_buffer_alignment as *const c_void,
        is_slot_set_to_uhs1: sdmmc_host_is_slot_set_to_uhs1 as *const c_void,
    }
}
