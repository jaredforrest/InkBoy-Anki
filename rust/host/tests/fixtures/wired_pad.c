/* Keep the non-local return wholly inside the C task runner. */
#include <setjmp.h>
#include "host_fakes.h"
static jmp_buf stop;
static unsigned delays_left;
static void limit(void) {
    if (!--delays_left)
        longjmp(stop, 1);
}
/* The task polls without blocking while it samples, so cut it off after n delays. */
unsigned run_limited(TaskHandle_t task, unsigned n) {
    delays_left = n;
    host_delay_hook = limit;
    if (!setjmp(stop))
        host_task_run(task);
    host_delay_hook = NULL;
    return delays_left;
}
