#include "esp_transport.h"
#include "esp_crt_bundle.h"
#include "esp_log.h"
#include <limits.h>
#include <fcntl.h>
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <strings.h>
#include <ctype.h>

extern bool inkboy_trusted_endpoint(const char *url, char *output, size_t capacity);

static esp_err_t on_event(esp_http_client_event_t *event)
{
    anki_esp_context_t *context = event->user_data;
    if (event->event_id == HTTP_EVENT_ON_HEADER && event->header_key && event->header_value &&
        !strcasecmp(event->header_key, "Location"))
        (void)inkboy_trusted_endpoint(event->header_value, context->redirect, sizeof(context->redirect));
    return ESP_OK;
}

int inkboy_http_open_once(void *opaque, const char *method, const char *header,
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

void inkboy_http_log(const char *method, int status, bool redirect, bool shard)
{
    if (shard) ESP_LOGI("anki-https", "%s shard HTTP %d", method, status);
    else ESP_LOGI("anki-https", "%s HTTP %d redirect=%d", method, status, redirect);
}

int inkboy_http_read(void *opaque, void *buffer, size_t capacity)
{
    anki_esp_context_t *context = opaque;
    if (!context->client || capacity > INT_MAX) return -1;
    int count = esp_http_client_read(context->client, buffer, (int)capacity);
    if (!count && !esp_http_client_is_complete_data_received(context->client)) return -1;
    return count;
}

void inkboy_http_close(void *opaque)
{
    anki_esp_context_t *context = opaque;
    if (context->client) {
        esp_http_client_cleanup(context->client);
        context->client = NULL;
    }
}

/* ESP-IDF's Picolibc and Newlib use different O_CREAT values. Compile
 * against the active SDK headers so exclusive creation works with either. */
int inkboy_open_download(const char *path)
{
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (fd < 0) ESP_LOGE("anki-storage", "Download file open failed: errno=%d", errno);
    return fd;
}
