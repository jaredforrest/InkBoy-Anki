#pragma once

typedef struct {
    char ssid[33], password[65], endpoint[128], key[129];
} test_config_t;
static void assign_setting(test_config_t *cfg, const char *line, const char *val) {
    char *dst = NULL;
    size_t cap = 0;
    if (!strcmp(line, "ssid")) {
        dst = cfg->ssid;
        cap = sizeof(cfg->ssid);
    } else if (!strcmp(line, "password")) {
        dst = cfg->password;
        cap = sizeof(cfg->password);
    } else if (!strcmp(line, "endpoint")) {
        dst = cfg->endpoint;
        cap = sizeof(cfg->endpoint);
    } else if (!strcmp(line, "key")) {
        dst = cfg->key;
        cap = sizeof(cfg->key);
    }
    if (dst && strlen(val) < cap)
        memcpy(dst, val, strlen(val) + 1);
}
static bool test_config(test_config_t *cfg, bool live) {
    memset(cfg, 0, sizeof(*cfg));
    FILE *f = fopen(live ? PROD_ROOT "/standalone.cfg" : TEST_ROOT "/test.cfg", "r");
    if (!f)
        return false;
    char line[256];
    while (fgets(line, sizeof(line), f)) {
        line[strcspn(line, "\r\n")] = 0;
        char *val = strchr(line, '=');
        if (!val)
            continue;
        *val++ = 0;
        assign_setting(cfg, line, val);
    }
    fclose(f);
    return cfg->ssid[0] && cfg->key[0] &&
           (live || !strncmp(cfg->endpoint, "http://192.168.1.", 17));
}
/* Local disposable server only. This code is excluded from released firmware. */
typedef struct {
    const char *endpoint;
    esp_http_client_handle_t http;
} local_transport_t;
static int open_local(void *opaque, const char *method, const char *header, const void *data,
                      size_t len) {
    local_transport_t *c = opaque;
    char url[256];
    snprintf(url, sizeof(url), "%s/sync/%s", c->endpoint, method);
    esp_http_client_config_t cfg = {
        .url = url, .method = HTTP_METHOD_POST, .timeout_ms = 30000, .disable_auto_redirect = true};
    c->http = esp_http_client_init(&cfg);
    if (!c->http)
        return -1;
    if (esp_http_client_set_header(c->http, "anki-sync", header) != ESP_OK ||
        esp_http_client_open(c->http, (int)len) != ESP_OK)
        return -1;
    const char *cursor = data;
    while (len) {
        int n = esp_http_client_write(c->http, cursor, (int)len);
        if (n <= 0)
            return -1;
        cursor += n;
        len -= n;
    }
    if (esp_http_client_fetch_headers(c->http) < 0)
        return -1;
    return esp_http_client_get_status_code(c->http);
}
static int read_local(void *opaque, void *data, size_t len) {
    local_transport_t *c = opaque;
    int n = esp_http_client_read(c->http, data, (int)len);
    return n == 0 && !esp_http_client_is_complete_data_received(c->http) ? -1 : n;
}
static void close_local(void *opaque) {
    local_transport_t *c = opaque;
    if (c->http) {
        esp_http_client_cleanup(c->http);
        c->http = NULL;
    }
}
static void *external_alloc(size_t size) {
    void *p = heap_caps_malloc(size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    return p ? p : malloc(size);
}
static bool snpt(void) {
    esp_sntp_config_t config = ESP_NETIF_SNTP_DEFAULT_CONFIG("pool.ntp.org");
    if (esp_netif_sntp_init(&config) != ESP_OK)
        return false;
    bool ok = esp_netif_sntp_sync_wait(pdMS_TO_TICKS(12000)) == ESP_OK;
    esp_netif_sntp_deinit();
    return ok;
}
