use super::{
    AMP, BUS, OWNED, Config, SeqCst, c_char, check, gpio_hold_dis, i2c_master_get_bus_handle,
    i2c_new_master_bus, level, ptr, rtos,
};
#[cfg(target_arch = "xtensa")]
use crate::target_abi::sdk::CONFIG_FREERTOS_HZ;

pub(super) fn power(cfg: Config) -> Result<(), i32> {
    use crate::gpio::{GpioConfig, gpio_config};
    check(level(cfg.amp, false))?;
    check(level(cfg.rail, cfg.low))?;
    let pins = [cfg.amp, cfg.rail];
    let mask = pins
        .iter()
        .filter(|&&p| p >= 0)
        .fold(0, |v, &p| v | 1u64.checked_shl(p as u32).unwrap_or(0));
    if mask != 0 {
        // SAFETY: The fully initialized GPIO descriptor remains borrowed through the synchronous call.
        check(unsafe {
            gpio_config(&GpioConfig {
                mask,
                mode: 2,
                pullup: 0,
                pulldown: 0,
                interrupt: 0,
            })
        })?;
    }
    for pin in pins {
        if pin >= 0 {
            // SAFETY: Only configured nonnegative pins reach the scalar SDK hold operation.
            check(unsafe { gpio_hold_dis(pin) })?;
        }
    }
    level(cfg.amp, false);
    AMP.store(false, SeqCst);
    level(cfg.rail, cfg.low);
    let [port, sda, scl] = cfg.bus;
    let mut bus = ptr::null_mut();
    // SAFETY: The SDK writes a borrowed bus handle into the local output slot on success.
    let owned = unsafe { i2c_master_get_bus_handle(port, &mut bus) != 0 };
    if owned {
        let spec = crate::i2c::Bus::with_pullups(port, sda, scl);
        // SAFETY: The descriptor remains live until the SDK returns the owned bus in the writable slot.
        check(unsafe { i2c_new_master_bus(&spec, &mut bus) })?;
    }
    BUS.store(bus, SeqCst);
    OWNED.store(owned, SeqCst);
    level(cfg.rail, !cfg.low);
    if cfg.rail >= 0 {
        let polarity = if cfg.low { c"low" } else { c"high" };
        log!(
            b'I',
            c"Audio rail enabled: GPIO %d = %u (active %s)",
            cfg.rail,
            (!cfg.low) as u32,
            polarity.as_ptr()
        );
    }
    #[cfg(target_arch = "xtensa")]
    rtos::inkboy_audio_delay((CONFIG_FREERTOS_HZ * 30 / 1000) as u32);
    #[cfg(not(target_arch = "xtensa"))]
    rtos::inkboy_audio_delay(30);
    Ok(())
}
