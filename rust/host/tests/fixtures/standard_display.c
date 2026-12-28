#include "fast_display.h"
#include "display_config.h"
#include "screen.h"
#include "host_panel.h"
#include "host_fakes.h"
#include <assert.h>
#include <string.h>
static void standard_refreshes(uint8_t *p) {
    assert(screen_present(true));
    assert(host_panel.fulls == 1 && !host_panel.explicit_masks && !host_panel.fast_transport);
    assert(!screen_pending());
    assert(screen_present(false) && !screen_partial_activations() && !host_panel.stock_partials);
    for (unsigned i = 0; i < 30; ++i) {
        p[i] ^= 255;
        assert(screen_present(true));
        assert(host_panel.stock_partials == i + 1 && host_panel.fulls == 1);
        assert(screen_partial_activations() == 1 && !screen_pending() && !host_panel.analog);
    }
    assert(screen_present(false) && host_panel.fulls == 1);
    p[30] ^= 255;
    assert(screen_present(true));
    assert(host_panel.fulls == 2 && host_panel.stock_partials == 30);
    assert(!memcmp(p, host_panel.physical, 5000));
    host_clock_us += 1000000;
    assert(screen_service() == 0 && !host_panel.analog_offs); /* CF already powered down. */
}

int main(void) {
    host_fakes_reset();
    host_panel_reset();
    display_config_t config = {.mode = DISPLAY_STANDARD};
    display_config_set(&config);
    assert(!screen_card_buffer());
    uint8_t *p = screen_panel();
    memset(p, 255, 5000);
    standard_refreshes(p);
    config.mode = DISPLAY_GRAYSCALE;
    display_config_set(&config);
    uint8_t *body = screen_card_buffer();
    assert(body);
    memset(body, 0, 8800);
    body[0] = 0xe4;
    screen_use_card_shades(true, false);
    assert(screen_present(true) && host_panel.explicit_masks && host_panel.fast_transport);
    assert(screen_pending());
    for (unsigned i = 0; i < 64 && screen_pending(); ++i)
        assert(screen_service() >= 0);
    assert(!screen_pending());
    screen_use_card_shades(false, false);
    config.mode = DISPLAY_STANDARD;
    display_config_set(&config);
    assert(screen_present(true) && !host_panel.explicit_masks && !host_panel.fast_transport);
    p[40] ^= 255;
    host_panel.scan_fails = true;
    assert(!screen_present(true) && screen_failed());
    assert(host_panel.stock_partials == 30);
    return 0;
}
