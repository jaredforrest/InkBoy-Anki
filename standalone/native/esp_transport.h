#ifndef INKBOY_ESP_TRANSPORT_H
#define INKBOY_ESP_TRANSPORT_H
#include "sync_wire.h"
#include "esp_http_client.h"

typedef struct {
    const char *endpoint;
    esp_http_client_handle_t client;
    char redirect[128];
    char active_endpoint[128];
} anki_esp_context_t;

anki_transport_t anki_esp_transport(anki_esp_context_t *context);
#endif
