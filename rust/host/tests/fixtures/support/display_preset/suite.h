#pragma once

#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "display_preset_test.h"
#include "gray_default_profile.h"
#include "host_fakes.h"

#include "defaults.h"
#include "persistence.h"
#include "damage.h"
#include "migration.h"
#include "validation.h"

static int run_scenario(const char *name) {
    if (!strcmp(name, "defaults")) {
        test_defaults();
        return 0;
    }
    if (!strcmp(name, "fresh")) {
        fresh_device();
        return 0;
    }
    if (!strcmp(name, "persist")) {
        persists_active_state();
        return 0;
    }
    if (!strcmp(name, "immutable")) {
        default_is_never_changed();
        return 0;
    }
    if (!strcmp(name, "damaged")) {
        damaged_storage();
        return 0;
    }
    if (!strcmp(name, "labels")) {
        damaged_labels();
        return 0;
    }
    if (!strcmp(name, "update")) {
        firmware_update_replaces_only_unedited_default();
        return 0;
    }
    if (!strcmp(name, "previous")) {
        previous_calibrated_default();
        return 0;
    }
    if (!strcmp(name, "failures")) {
        rejects_invalid_and_failed_writes();
        return 0;
    }
    if (!strcmp(name, "names")) {
        name_rules();
        return 0;
    }
    assert(0);
    return 1;
}
