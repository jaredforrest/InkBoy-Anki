/* The host printf callback takes a platform-specific va_list. */
#include <stdarg.h>
#include "esp_log.h"
static int sentinel_log(const char *format, va_list args) {
    (void)format;
    (void)args;
    return 42;
}

static int call_logger(vprintf_like_t logger, const char *format, ...) {
    va_list args;
    va_start(args, format);
    int written = logger(format, args);
    va_end(args);
    return written;
}

static vprintf_like_t original, during;
void install_sentinel(void) { original = esp_log_set_vprintf(sentinel_log); }
int probe_console(void) {
    during = esp_log_set_vprintf(sentinel_log);
    int result = during == sentinel_log || during == original ? -1 : call_logger(during, "lost %d", 1);
    esp_log_set_vprintf(during);
    return result;
}
int sentinel_restored(void) { return esp_log_set_vprintf(original) == sentinel_log; }
