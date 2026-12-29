#[repr(C)]
pub(crate) struct GpioConfig {
    pub(crate) mask: u64,
    pub(crate) mode: i32,
    pub(crate) pullup: i32,
    pub(crate) pulldown: i32,
    pub(crate) interrupt: i32,
}
crate::target_abi::layout!(GpioConfig, GPIO_CONFIG_T_SIZE, GPIO_CONFIG_T_ALIGN,
    mask => GPIO_CONFIG_T_pin_bit_mask,
    mode => GPIO_CONFIG_T_mode,
    pullup => GPIO_CONFIG_T_pull_up_en,
    pulldown => GPIO_CONFIG_T_pull_down_en,
    interrupt => GPIO_CONFIG_T_intr_type,
);
unsafe extern "C" {
    pub(crate) fn gpio_config(config: *const GpioConfig) -> i32;
}
