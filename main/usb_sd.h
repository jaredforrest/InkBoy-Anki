#pragma once
#include <stdbool.h>

/* Called from Settings while the player is paused. */
void usb_sd_request(void);
/* Consumes a one-boot request after a software reset. */
bool usb_sd_take_boot_request(void);
/* Runs exclusively before the player starts; returns to normal boot by reset. */
void usb_sd_run(void);
