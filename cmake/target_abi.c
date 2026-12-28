/* Compiled only to extract SDK ABI values. This object is never linked. */
#include <errno.h>
#include <fcntl.h>
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <sys/types.h>
#include <unistd.h>

/* Symbol size preserves the value even for zero; no target execution needed. */
#define ABI(name, value) const unsigned char inkboy_abi_##name[(value) + 1] = {0}
#define CONSTANT(name) const unsigned char inkboy_abi_##name[(name) + 1] = {0}
#define TYPE(name, type) ABI(name##_SIZE, sizeof(type)); ABI(name##_ALIGN, _Alignof(type))
#define FIELD(name, type, field) ABI(name##_##field, offsetof(type, field))

CONSTANT(O_RDONLY);
CONSTANT(O_WRONLY);
CONSTANT(O_CREAT);
CONSTANT(O_EXCL);
CONSTANT(F_OK);
CONSTANT(ENOENT);
CONSTANT(EINTR);
CONSTANT(SEEK_SET);
CONSTANT(SEEK_CUR);
CONSTANT(SEEK_END);
TYPE(OFF_T, off_t);
TYPE(SSIZE_T, ssize_t);
TYPE(LONG, long);
TYPE(INT, int);
TYPE(SIZE_T, size_t);
TYPE(BOOL, bool);
TYPE(POINTER, void *);

/* Native and SDK structures that cross the Rust/C boundary. */
#include "driver/gpio.h"
#include "esp_pm.h"
#include "esp_heap_caps.h"
#include "esp_err.h"
#include "ws154_power.h"
#include "collection.h"
#include "deck_config.h"
#include "display_config.h"
#include "display_preset.h"
#include "epd_present.h"
#include "ssd1681_fast.h"
#include "font_atlas.h"
#include "latest_frame.h"
#include "fsrs.h"
#include "game_catalog.h"
#include "../components/esp32-ws154/components/epd_fast/gray_doses.h"
#include "gray_plan.h"
#include "gray_profile.h"
#include "anki_standalone_ui.h"
#include "preset_store.h"
#include "protobuf.h"
#include "anki_review_controls.h"
#include "scheduler.h"
#include "study_session.h"
#include "sync_client.h"
#include "sync_wire.h"
#include "esp_transport.h"
#include "game_view.h"
#include "drive_counters.h"
#include "zstd.h"

#include "abi/device_layouts.h"
#include "abi/application_layouts.h"
#include "abi/platform_types.h"
#include "abi/signatures.h"
