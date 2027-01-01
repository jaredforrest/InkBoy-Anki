//! Host layout for the synthetic esp32-ws154 SPI bus.
pub const WS154_EPD_PWR: usize = 6;
pub const WS154_EPD_BUSY: usize = 8;
pub const WS154_EPD_RST: usize = 9;
pub const WS154_EPD_DC: usize = 10;
pub const WS154_EPD_CS: usize = 11;
pub const WS154_EPD_CLK: usize = 12;
pub const WS154_EPD_MOSI: usize = 13;
pub const GPIO_MODE_INPUT: usize = 1;
pub const GPIO_MODE_OUTPUT: usize = 2;
pub const CONFIG_FREERTOS_HZ: usize = 1000;
pub const ESP_ERR_TIMEOUT: usize = 0x107;
pub const SPI2_HOST: usize = 1;
pub const SPI_DMA_CH_AUTO: usize = 3;
pub const GDEM_FRAME_BYTES: usize = 3800;
pub const BUS_SIZE: usize = 24;
pub const BUS_MOSI: usize = 0;
pub const BUS_MISO: usize = 4;
pub const BUS_CLK: usize = 8;
pub const BUS_WP: usize = 12;
pub const BUS_HD: usize = 16;
pub const BUS_MAX: usize = 20;
pub const DEVICE_SIZE: usize = 16;
pub const DEVICE_HZ: usize = 0;
pub const DEVICE_CS: usize = 8;
pub const DEVICE_QUEUE: usize = 12;
pub const TX_SIZE: usize = 3 * size_of::<usize>();
pub const TX_LENGTH: usize = 0;
pub const TX_DATA: usize = size_of::<usize>();

#[repr(C)]
pub struct Transaction {
    pub length: usize,
    pub data: *const u8,
    pub hz: u32,
}

const _: () = {
    assert!(size_of::<Transaction>() == TX_SIZE);
    assert!(align_of::<Transaction>() <= 8);
    assert!(std::mem::offset_of!(Transaction, length) == TX_LENGTH);
    assert!(std::mem::offset_of!(Transaction, data) == TX_DATA);
};
