#pragma once
#include "display_preset.h"

/* Test compatibility helper. The production interface copies a snapshot;
 * each test gets its own per-mode storage, never a pointer to live state. */
static inline const display_preset_t *display_preset_active(display_mode_t mode)
{
    static _Thread_local display_preset_t snapshots[2];
    if ((unsigned)mode >= 2 || !display_preset_copy_active(mode, &snapshots[mode])) return NULL;
    return &snapshots[mode];
}
