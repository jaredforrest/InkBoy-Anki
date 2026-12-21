#pragma once
#include <stdbool.h>
bool anki_wifi_start(const char *ssid, const char *password);
void anki_wifi_stop(void);
