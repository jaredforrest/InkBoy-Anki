#pragma once
#include <stdbool.h>
#include <stddef.h>

/* Map a sound tag in one note field to an opaque local cache filename. */
bool inkboy_media_name(const char *fields, unsigned ordinal, char *name, size_t capacity);
