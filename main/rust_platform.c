// ESP-IDF critical section for short Rust state snapshots.
#include "freertos/FreeRTOS.h"
#include "freertos/portmacro.h"

static portMUX_TYPE state_lock = portMUX_INITIALIZER_UNLOCKED;

void inkboy_state_lock(void) { portENTER_CRITICAL(&state_lock); }
void inkboy_state_unlock(void) { portEXIT_CRITICAL(&state_lock); }
