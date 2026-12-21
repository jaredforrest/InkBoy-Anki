#include "esp_transport.h"
#include "esp_crt_bundle.h"
#include "esp_log.h"
#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <strings.h>
#include <ctype.h>

static bool trusted_endpoint(const char *url, char *output, size_t capacity)
{
    const char *prefix = "https://sync";
    const char *suffix = ".ankiweb.net";
    if (strncmp(url, prefix, strlen(prefix))) return false;
    const char *cursor = url + strlen(prefix);
    while (isdigit((unsigned char)*cursor)) cursor++;
    if (strncmp(cursor, suffix, strlen(suffix))) return false;
    cursor += strlen(suffix);
    if (*cursor && strcmp(cursor, "/")) return false;
    size_t length = (size_t)(cursor - url);
    if (length >= capacity) return false;
    memcpy(output, url, length); output[length] = 0;
    return true;
}

static esp_err_t on_event(esp_http_client_event_t *event)
{
    anki_esp_context_t *context = event->user_data;
    if (event->event_id == HTTP_EVENT_ON_HEADER && event->header_key && event->header_value &&
        !strcasecmp(event->header_key, "Location"))
        (void)trusted_endpoint(event->header_value, context->redirect, sizeof(context->redirect));
    return ESP_OK;
}

static int open_once(void *opaque, const char *method, const char *header,
                     const void *payload, size_t length)
{
    anki_esp_context_t *context = opaque;
    char url[256];
    if (length > INT_MAX || context->client) return -1;
    context->redirect[0] = 0;
    int count = snprintf(url, sizeof(url), "%s/sync/%s", context->active_endpoint, method);
    if (count < 0 || (size_t)count >= sizeof(url)) return -1;
    esp_http_client_config_t config = {
        .url = url, .method = HTTP_METHOD_POST, .timeout_ms = 60000,
        .crt_bundle_attach = esp_crt_bundle_attach, .disable_auto_redirect = true,
        .buffer_size = 4096, .buffer_size_tx = 4096, .event_handler = on_event, .user_data = context,
    };
    context->client = esp_http_client_init(&config);
    if (!context->client) return -1;
    if (esp_http_client_set_header(context->client, "anki-sync", header) != ESP_OK ||
        esp_http_client_open(context->client, (int)length) != ESP_OK) return -1;
    const char *cursor = payload;
    while (length) {
        int written = esp_http_client_write(context->client, cursor, (int)length);
        if (written <= 0 || (size_t)written > length) return -1;
        cursor += written;
        length -= (size_t)written;
    }
    if (esp_http_client_fetch_headers(context->client) < 0) return -1;
    return esp_http_client_get_status_code(context->client);
}

static int open_post(void *opaque, const char *method, const char *header,
                     const void *payload, size_t length)
{
    anki_esp_context_t *context = opaque;
    if (!context->active_endpoint[0] && (!context->endpoint ||
        !trusted_endpoint(context->endpoint, context->active_endpoint, sizeof(context->active_endpoint)))) return -1;
    int status = open_once(opaque, method, header, payload, length);
    ESP_LOGI("anki-https", "%s HTTP %d redirect=%d", method, status, context->redirect[0] != 0);
    if (status == 308 && context->redirect[0] && (!strcmp(method, "meta") || !strcmp(method, "hostKey"))) {
        esp_http_client_cleanup(context->client); context->client = NULL;
        memcpy(context->active_endpoint, context->redirect, strlen(context->redirect) + 1);
        status = open_once(opaque, method, header, payload, length);
        ESP_LOGI("anki-https", "%s shard HTTP %d", method, status);
    }
    return status;
}

static int read_response(void *opaque, void *buffer, size_t capacity)
{
    anki_esp_context_t *context = opaque;
    if (!context->client || capacity > INT_MAX) return -1;
    int count = esp_http_client_read(context->client, buffer, (int)capacity);
    if (!count && !esp_http_client_is_complete_data_received(context->client)) return -1;
    return count;
}

static void close_post(void *opaque)
{
    anki_esp_context_t *context = opaque;
    if (context->client) {
        esp_http_client_cleanup(context->client);
        context->client = NULL;
    }
}

anki_transport_t anki_esp_transport(anki_esp_context_t *context)
{
    return (anki_transport_t){context, open_post, read_response, close_post};
}
