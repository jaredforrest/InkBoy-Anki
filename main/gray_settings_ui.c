#include "gray_settings_ui.h"
#include "display_config.h"
#include "display_preset.h"
#include "fast_display.h"
#include "gb_emulator.h"
#include "gb_video.h"
#include "gray_adaptive.h"
#include "gray_config.h"
#include "gray_motion.h"
#include "gray_profile.h"
#include "input.h"
#include "menu.h"
#include "screen.h"
#include "screen_draw.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include <inttypes.h>
#include <stdio.h>
#include <string.h>

static const char *TAG = "player";
extern gray_config_t gray_config;
extern gray_adaptive_t gray_adaptive;
extern uint8_t gray_strength;
extern bool gray_immediate;
extern uint16_t gray_holds;
extern gray_profile_t gray_profile_current(void);
extern void gray_adaptive_settings(void);
extern void gray_adaptive_route_settings(unsigned route);

/* Every entry starts a fresh display context and full reference.
 * No ROM or emulator work: the paused game/save state is left untouched. */
void gray_settings_ui_transition_test(void)
{
    uint8_t *const panel=screen_panel(), *const packed=screen_packed_image();
    gb_video_t *const video=screen_video();
    if (!screen_close()) return;
    const UBaseType_t priority=uxTaskPriorityGet(NULL);
    screen_set_gray_source(packed);
    vTaskPrioritySet(NULL,20);
    input_wait_release(); input_clear_events();
    uint8_t held=input_buttons();
    bool stopped=false, old_stopped=false;
    unsigned state=0, old_state=0, reason=0;
    int64_t elapsed=0, next_image=0;
    memset(video,0,sizeof(*video));
    screen_draw_gray_motion_labels(panel,0,false);
    gray_motion_render(packed,0);
    (void)gb_video_prepare_gray(video,packed,panel);
    bool ok=screen_present(true);
    int64_t last_tick=esp_timer_get_time();
    ESP_LOGI(TAG,"PLAYER_GRAY_TEST_BEGIN,mode,%u,travel_us,%lld,retarget_percent,%u,scan_policy,%u",
             display_config_get().mode,(long long)GRAY_MOTION_TRAVEL_US,gray_retarget_percent(&gray_config),gray_config.scan_policy);
    while (ok && !screen_failed()) {
        if (screen_lifetime_reached()) { reason=1; break; }
        screen_wait_slot(next_image);
        int64_t now=esp_timer_get_time();
        if (!stopped) elapsed += now-last_tick;
        last_tick=now;
        unsigned boot=input_hardware_event();
        uint8_t raw=input_buttons(), pressed=raw & (uint8_t)~held;
        held=raw;
        if (boot>=INPUT_BACK || (pressed & GB_BTN_B)) break;
        if (boot==INPUT_SELECT || (pressed & GB_BTN_A)) stopped=!stopped;
        if (boot==INPUT_NEXT || (pressed & GB_BTN_START)) { elapsed=0; next_image=0; }
        if (pressed & GB_BTN_SELECT) {
            /* Explicit manual cleaning restarts the sweep from its known seed. */
            elapsed=0; next_image=0;
            screen_draw_gray_motion_labels(panel,0,stopped);
            gray_motion_render(packed,0);
            (void)gb_video_prepare_gray(video,packed,panel);
            fast_display_set_gray_game(packed);
            esp_err_t error=screen_clean();
            if (error) { screen_fail(); ok=false; break; }
            old_state=0; old_stopped=stopped;
            last_tick=esp_timer_get_time();
            ESP_LOGI(TAG,"PLAYER_GRAY_TEST_CLEAN,updates,%u",screen_updates());
            continue;
        }
        bool changed=false;
        if (now>=next_image) {
            state=gray_motion_state(elapsed);
            unsigned x=gray_motion_x(elapsed);
            bool labels=state!=old_state || stopped!=old_stopped;
            if (labels) screen_draw_gray_motion_labels(panel,state,stopped);
            gray_motion_render(packed,x);
            changed=gb_video_prepare_gray(video,packed,panel)!=0 || labels;
            old_state=state; old_stopped=stopped;
            ESP_LOGI(TAG,"PLAYER_GRAY_TEST_FRAME,time_us,%" PRId64 ",elapsed_us,%" PRId64 ",x,%u,state,%u,paused,%u",
                     now,elapsed,x,state,stopped);
            next_image=fast_display_next_image(next_image,now);
        }
        if (changed || screen_pending()) ok=screen_present(changed);
    }
    fast_display_set_gray_game(NULL);
    screen_set_gray_source(NULL);
    vTaskPrioritySet(NULL,priority);
    if (!ok || screen_failed()) (void)screen_close();
    ESP_LOGI(TAG,"PLAYER_GRAY_TEST_END,reason,%u,error,%u",reason,!ok || screen_failed());
}
