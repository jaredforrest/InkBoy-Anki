#pragma once

typedef struct {
    char ssid[33], password[65], key[129], timezone[96];
} local_config_t;

/* Opens the offline reviewer and returns to Home when finished. */
void anki_standalone_open(void);
