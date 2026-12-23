#include "power.h"
#include "esp_log.h"
#include "esp_sleep.h"

/* The SDK deep-sleep entry point never returns. The Rust policy has already
 * saved the game, unmounted the card and prepared the GPIO holds. */
extern bool inkboy_power_prepare_off(void);
void power_off(void)
{
    if (inkboy_power_prepare_off()) esp_deep_sleep_start();
}
void inkboy_power_log_off(void) { ESP_LOGI("player", "PLAYER_OFF,saved,1,wake,BOOT"); }
void inkboy_power_log_restart(unsigned transport) { ESP_LOGI("player", "PLAYER_RESTART,controller,%d", (int)transport); }
void inkboy_power_log_battery(void) { ESP_LOGI("player", "PLAYER_BATTERY_LATCH,gpio,17,level,1"); }
