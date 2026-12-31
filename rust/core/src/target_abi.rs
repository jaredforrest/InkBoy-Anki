//! Native constants and scalar types from the SDK used for this firmware.
#[cfg(target_arch = "xtensa")]
#[allow(dead_code, non_upper_case_globals)]
pub(crate) mod sdk {
    include!("target_abi/review.rs");
    include!("target_abi/player.rs");
    include!(env!("INKBOY_TARGET_ABI"));
}

#[cfg(target_arch = "xtensa")]
pub(crate) mod posix {
    use super::sdk;
    use core::{
        ffi::{c_int, c_long, c_void},
        mem::{align_of, size_of},
    };

    pub(crate) type Offset = c_long;
    pub(crate) type Mode = u32;
    pub(crate) const DIRENT_NAME_OFFSET: usize = sdk::DIRENT_d_name;
    pub(crate) const EEXIST: c_int = sdk::EEXIST as c_int;
    pub(crate) const O_RDONLY: c_int = sdk::O_RDONLY as c_int;
    pub(crate) const O_WRONLY: c_int = sdk::O_WRONLY as c_int;
    pub(crate) const O_CREAT: c_int = sdk::O_CREAT as c_int;
    pub(crate) const O_EXCL: c_int = sdk::O_EXCL as c_int;
    pub(crate) const F_OK: c_int = sdk::F_OK as c_int;
    pub(crate) const ENOENT: c_int = sdk::ENOENT as c_int;
    pub(crate) const EINTR: c_int = sdk::EINTR as c_int;
    pub(crate) const SEEK_SET: c_int = sdk::SEEK_SET as c_int;
    pub(crate) const SEEK_CUR: c_int = sdk::SEEK_CUR as c_int;
    pub(crate) const SEEK_END: c_int = sdk::SEEK_END as c_int;

    const _: () = {
        assert!(size_of::<Mode>() == sdk::MODE_T_SIZE && align_of::<Mode>() == sdk::MODE_T_ALIGN);
        assert!(size_of::<Offset>() == sdk::OFF_T_SIZE && align_of::<Offset>() == sdk::OFF_T_ALIGN);
        assert!(size_of::<c_long>() == sdk::LONG_SIZE && align_of::<c_long>() == sdk::LONG_ALIGN);
        assert!(size_of::<c_int>() == sdk::INT_SIZE && align_of::<c_int>() == sdk::INT_ALIGN);
        assert!(size_of::<usize>() == sdk::SIZE_T_SIZE && align_of::<usize>() == sdk::SIZE_T_ALIGN);
        assert!(
            size_of::<isize>() == sdk::SSIZE_T_SIZE && align_of::<isize>() == sdk::SSIZE_T_ALIGN
        );
        assert!(size_of::<bool>() == sdk::BOOL_SIZE && align_of::<bool>() == sdk::BOOL_ALIGN);
        assert!(
            size_of::<*mut c_void>() == sdk::POINTER_SIZE
                && align_of::<*mut c_void>() == sdk::POINTER_ALIGN
        );
    };
}

#[cfg(not(target_arch = "xtensa"))]
pub(crate) mod posix {
    #[cfg(feature = "app")]
    pub(crate) use libc::EEXIST;
    #[cfg(feature = "snapshot")]
    pub(crate) use libc::{EINTR, O_RDONLY, SEEK_CUR};
    pub(crate) use libc::{ENOENT, F_OK, O_CREAT, O_EXCL, O_WRONLY, SEEK_END, SEEK_SET};
    pub(crate) type Offset = libc::off_t;
    #[cfg(feature = "app")]
    pub(crate) type Mode = libc::mode_t;
    #[cfg(feature = "app")]
    pub(crate) const DIRENT_NAME_OFFSET: usize = core::mem::offset_of!(libc::dirent, d_name);
}

// Check SDK layouts against the target compiler and owned types against the published ABI.
macro_rules! layout {
    ($type:ty, $size:ident, $align:ident, $($field:ident => $offset:ident,)*) => {
        #[cfg(target_arch = "xtensa")]
        const _: () = {
            use $crate::target_abi::sdk;
            assert!(core::mem::size_of::<$type>() == sdk::$size);
            assert!(core::mem::align_of::<$type>() == sdk::$align);
            $(assert!(core::mem::offset_of!($type, $field) == sdk::$offset);)*
        };
    };
}
pub(crate) use layout;

// These fixed SDK/library contracts are also used by the host fakes. Fail the
// device build if an SDK or pinned library changes one of those assignments.
#[cfg(target_arch = "xtensa")]
const _: () = {
    use sdk::{
        CJSON_BOOL_ALIGN, CJSON_BOOL_SIZE, DISPLAY_DITHERED, DISPLAY_GRAYSCALE, DISPLAY_STANDARD,
        ESP_ERR_INVALID_ARG, ESP_ERR_INVALID_CRC, ESP_ERR_INVALID_SIZE, ESP_ERR_INVALID_STATE,
        ESP_ERR_NO_MEM, ESP_ERR_NOT_FOUND, ESP_ERR_NOT_SUPPORTED, ESP_ERR_NVS_NOT_FOUND,
        ESP_ERR_T_ALIGN, ESP_ERR_T_SIZE, ESP_ERR_TIMEOUT, ESP_LOG_ERROR, ESP_LOG_INFO, ESP_LOG_WARN,
        GAME_AUDIO_BLOCK_SAMPLES, GPIO_INTR_DISABLE, GPIO_MODE_OUTPUT, GPIO_NUM_T_ALIGN,
        GPIO_NUM_T_SIZE, GPIO_PULLDOWN_DISABLE, GPIO_PULLUP_ENABLE, GRAY_PIXEL_T_ALIGN,
        GRAY_PIXEL_T_SIZE, MALLOC_CAP_8BIT, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM, NVS_HANDLE_T_ALIGN,
        NVS_HANDLE_T_SIZE, NVS_OPEN_MODE_T_ALIGN, NVS_OPEN_MODE_T_SIZE, NVS_READONLY, NVS_READWRITE,
        SQLITE_ACCESS_READWRITE, SQLITE_CONFIG_MALLOC, SQLITE_INT64_ALIGN, SQLITE_INT64_SIZE,
        SQLITE_IOCAP_IMMUTABLE, SQLITE_OPEN_MAIN_DB, SQLITE_OPEN_READONLY, TICK_TYPE_T_ALIGN,
        TICK_TYPE_T_SIZE, ZSTD_DPARAMETER_ALIGN, ZSTD_DPARAMETER_SIZE, ZSTD_d_windowLogMax,
        configTICK_RATE_HZ,
    };
    assert!(GPIO_NUM_T_SIZE == 4 && GPIO_NUM_T_ALIGN == 4);
    assert!(TICK_TYPE_T_SIZE == 4 && TICK_TYPE_T_ALIGN == 4);
    assert!(NVS_HANDLE_T_SIZE == 4 && NVS_HANDLE_T_ALIGN == 4);
    assert!(NVS_OPEN_MODE_T_SIZE == 4 && NVS_OPEN_MODE_T_ALIGN == 4);
    assert!(ESP_ERR_T_SIZE == 4 && ESP_ERR_T_ALIGN == 4);
    assert!(
        SQLITE_INT64_SIZE == core::mem::size_of::<i64>()
            && SQLITE_INT64_ALIGN == core::mem::align_of::<i64>()
    );
    assert!(CJSON_BOOL_SIZE == 4 && CJSON_BOOL_ALIGN == 4);
    assert!(ZSTD_DPARAMETER_SIZE == 4 && ZSTD_DPARAMETER_ALIGN == 4);
    assert!(MALLOC_CAP_8BIT == 1 << 2);
    assert!(MALLOC_CAP_SPIRAM == 1 << 10);
    assert!(MALLOC_CAP_INTERNAL == 1 << 11);
    assert!(ESP_ERR_NO_MEM == 0x101);
    assert!(ESP_ERR_INVALID_ARG == 0x102);
    assert!(ESP_ERR_INVALID_STATE == 0x103);
    assert!(ESP_ERR_INVALID_SIZE == 0x104);
    assert!(ESP_ERR_NOT_FOUND == 0x105);
    assert!(ESP_ERR_NOT_SUPPORTED == 0x106);
    assert!(ESP_ERR_TIMEOUT == 0x107);
    assert!(ESP_ERR_INVALID_CRC == 0x109);
    assert!(ESP_ERR_NVS_NOT_FOUND == 0x1102);
    assert!(NVS_READONLY == 0 && NVS_READWRITE == 1);
    assert!(ESP_LOG_ERROR == 1 && ESP_LOG_WARN == 2 && ESP_LOG_INFO == 3);
    assert!(GPIO_MODE_OUTPUT == 2 && GPIO_PULLUP_ENABLE == 1);
    assert!(GPIO_PULLDOWN_DISABLE == 0 && GPIO_INTR_DISABLE == 0);
    assert!(configTICK_RATE_HZ == 1000);
    assert!(DISPLAY_DITHERED == 0 && DISPLAY_GRAYSCALE == 1 && DISPLAY_STANDARD == 2);
    assert!(GAME_AUDIO_BLOCK_SAMPLES == 524);
    assert!(GRAY_PIXEL_T_SIZE == core::mem::size_of::<u16>());
    assert!(GRAY_PIXEL_T_ALIGN == core::mem::align_of::<u16>());
    assert!(cfg!(target_endian = "little"));
    assert!(SQLITE_CONFIG_MALLOC == 4);
    assert!(SQLITE_OPEN_READONLY == 1 && SQLITE_OPEN_MAIN_DB == 0x100);
    assert!(SQLITE_IOCAP_IMMUTABLE == 0x2000 && SQLITE_ACCESS_READWRITE == 1);
    assert!(ZSTD_d_windowLogMax == 100);
};
