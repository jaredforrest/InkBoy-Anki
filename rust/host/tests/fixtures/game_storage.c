/* Exercise the Rust game-storage ABI against the original file codecs.
 * Substitute a temporary directory and a deterministic emulator validation. */
#define game_catalog_paths fixture_catalog_paths
#define game_catalog_scan fixture_catalog_scan
#include "game_catalog.c"
#undef game_catalog_paths
#undef game_catalog_scan
#include "game_storage.h"
#include "esp_heap_caps.h"
#include "host_fakes.h"
#include <assert.h>
#include <unistd.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <sys/stat.h>

static char root[] = "/tmp/inkboy-storage-XXXXXX";
static bool mounted;
bool inkboy_storage_mounted(void) { return mounted; }
esp_err_t game_storage_mount(void) { mounted = true; return ESP_OK; }
esp_err_t inkboy_storage_file_info(const char *path, size_t *size)
{
    struct stat info;
    if (stat(path, &info)) return ESP_ERR_NOT_FOUND;
    if (!S_ISREG(info.st_mode)) return 0x104;
    *size = (size_t)info.st_size;
    return ESP_OK;
}
bool game_catalog_paths(const char *directory, const game_entry_t *entry, char rom[GAME_PATH_BYTES], char save[GAME_PATH_BYTES])
{ (void)directory; return fixture_catalog_paths(root, entry, rom, save); }
bool game_catalog_scan(const char *directory, game_entry_t *entries, size_t capacity, size_t *count, bool *truncated)
{ (void)directory; return fixture_catalog_scan(root, entries, capacity, count, truncated); }
bool gb_emulator_validate_rom(const uint8_t *rom, size_t size) { return size == 32768 && rom[0] == 42; }
bool gb_emulator_rom_save_accepted(const uint8_t *rom, size_t size, size_t save_size)
{ return gb_emulator_validate_rom(rom, size) && save_size == 8; }
void esp_log_write(int level, const char *tag, const char *format, ...)
{ (void)level; (void)tag; (void)format; }
static void write_file(const char *path, const uint8_t *data, size_t size)
{
    FILE *file = fopen(path, "wb");
    assert(file && fwrite(data, 1, size, file) == size && !fclose(file));
}
int main(void)
{
    assert(mkdtemp(root));
    game_entry_t entry = {.name = "example.gb"};
    char rom_path[GAME_PATH_BYTES], save_path[GAME_PATH_BYTES], video_path[GAME_PATH_BYTES];
    assert(game_catalog_paths(root, &entry, rom_path, save_path));
    assert(!game_storage_video_path(&entry, video_path));
    uint8_t rom_data[32768] = {42};
    write_file(rom_path, rom_data, sizeof(rom_data));
    game_entry_t entries[2];
    size_t count = 0;
    bool truncated = false;
    assert(game_storage_list(entries, 2, &count, &truncated) == ESP_OK);
    assert(count == 1 && !truncated && !strcmp(entries[0].name, entry.name));
    assert(game_storage_video_path(&entry, video_path));
    assert(strstr(video_path, "example.gb.video"));
    uint8_t *rom = NULL;
    size_t size = 0;
    host_heap_fail_all = true;
    assert(game_storage_read(&entry, &rom, &size) == ESP_ERR_NO_MEM && !rom && !size);
    host_heap_fail_all = false;
    assert(game_storage_read(&entry, &rom, &size) == ESP_OK && size == sizeof(rom_data));
    assert(!memcmp(rom, rom_data, size));
    uint8_t old[8] = {1}, latest[8] = {2}, readback[8];
    size_t loaded = 0;
    assert(game_storage_load_save(&entry, rom, size, readback, 8, &loaded) == ESP_ERR_NOT_FOUND);
    assert(game_storage_save(&entry, old, 8) == ESP_OK);
    assert(game_storage_save(&entry, latest, 8) == ESP_OK);
    assert(game_storage_load_save(&entry, rom, size, readback, 8, &loaded) == ESP_OK);
    assert(loaded == 8 && readback[0] == 2);
    write_file(save_path, latest, 1);
    assert(game_storage_load_save(&entry, rom, size, readback, 8, &loaded) == ESP_OK && readback[0] == 1);
    uint32_t crc = game_storage_crc32(rom, size);
    bool exists = true;
    assert(game_storage_has_state(&entry, crc, size, 8, &exists) == ESP_OK && !exists);
    assert(game_storage_save_state(&entry, crc, size, old, 8) == ESP_OK);
    assert(game_storage_has_state(&entry, crc, size, 8, &exists) == ESP_OK && exists);
    assert(game_storage_load_state(&entry, crc, size, readback, 8) == ESP_OK && readback[0] == 1);
    assert(game_storage_save_slot(&entry, 2, crc, size, latest, 8) == ESP_OK);
    assert(game_storage_load_slot(&entry, 2, crc, size, readback, 8) == ESP_OK && readback[0] == 2);
    assert(game_storage_load_slot(&entry, 2, crc+1, size, readback, 8) == ESP_ERR_NOT_SUPPORTED);
    assert(game_storage_load_slot(&entry, 2, crc, size, readback, 7) == 0x104);
    heap_caps_free(rom);
    char path[512];
    for (const char **suffix = (const char *[]){"example.gb", "example.sav", "example.sav.bak", "example.gb.state", "example.gb.state.2", NULL}; *suffix; ++suffix) {
        snprintf(path, sizeof(path), "%s/%s", root, *suffix);
        unlink(path);
    }
    assert(!rmdir(root));
    return 0;
}
