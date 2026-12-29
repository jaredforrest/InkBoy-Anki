/* Keep va_list callbacks in the SDK ABI and use the firmware diagnostics flag. */
#include "controller.h"
#include "diagnostics.h"
#include "esp_log.h"
#include <stdarg.h>
static vprintf_like_t previous_log;
static int discard_log(const char *format, va_list args)
{
    (void)format; (void)args;
    return 0;
}

void inkboy_release_console(void *unused)
{
    (void)unused;
    if (!previous_log) previous_log = esp_log_set_vprintf(discard_log);
}

void inkboy_restore_console(void *unused)
{
    (void)unused;
    if (!previous_log) return;
    esp_log_set_vprintf(previous_log);
    previous_log = NULL;
}


int inkboy_controller_diagnostic(void)
{
#ifdef INKBOY_DIAGNOSTICS
    return diagnostics_controller();
#else
    return -1;
#endif
}
