#include "snapshot_vfs.h"
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include <stdlib.h>
#include <stdbool.h>
#ifdef ESP_PLATFORM
#include "esp_heap_caps.h"
#endif

#define VFS_PATH_MAX 1024

typedef struct {
    sqlite3_file base;
    int fd;
} snapshot_file_t;

static int close_file(sqlite3_file *file)
{
    snapshot_file_t *snapshot = (snapshot_file_t *)file;
    return close(snapshot->fd) ? SQLITE_IOERR_CLOSE : SQLITE_OK;
}

static int read_file(sqlite3_file *file, void *buffer, int amount, sqlite3_int64 offset)
{
    snapshot_file_t *snapshot = (snapshot_file_t *)file;
    off_t position = (off_t)offset;
    if (offset < 0 || (sqlite3_int64)position != offset || amount < 0 ||
        lseek(snapshot->fd, position, SEEK_SET) != position) return SQLITE_IOERR_SEEK;
    unsigned char *cursor = buffer;
    int remaining = amount;
    while (remaining) {
        ssize_t bytes = read(snapshot->fd, cursor, (size_t)remaining);
        if (bytes < 0 && errno == EINTR) continue;
        if (bytes < 0) return SQLITE_IOERR_READ;
        if (!bytes) {
            memset(cursor, 0, (size_t)remaining);
            return SQLITE_IOERR_SHORT_READ;
        }
        cursor += bytes;
        remaining -= (int)bytes;
    }
    return SQLITE_OK;
}

static int write_file(sqlite3_file *file, const void *buffer, int amount, sqlite3_int64 offset)
{
    (void)file; (void)buffer; (void)amount; (void)offset;
    return SQLITE_READONLY;
}
static int truncate_file(sqlite3_file *file, sqlite3_int64 size)
{
    (void)file; (void)size; return SQLITE_READONLY;
}
static int sync_file(sqlite3_file *file, int flags)
{
    (void)file; (void)flags; return SQLITE_READONLY;
}
static int file_size(sqlite3_file *file, sqlite3_int64 *size)
{
    struct stat info;
    if (fstat(((snapshot_file_t *)file)->fd, &info)) return SQLITE_IOERR_FSTAT;
    *size = info.st_size;
    return SQLITE_OK;
}
static int lock_file(sqlite3_file *file, int lock)
{
    (void)file; return lock <= SQLITE_LOCK_SHARED ? SQLITE_OK : SQLITE_READONLY;
}
static int unlock_file(sqlite3_file *file, int lock)
{
    (void)file; (void)lock; return SQLITE_OK;
}
static int reserved_lock(sqlite3_file *file, int *result)
{
    (void)file; *result = 0; return SQLITE_OK;
}
static int file_control(sqlite3_file *file, int operation, void *argument)
{
    (void)file; (void)operation; (void)argument; return SQLITE_NOTFOUND;
}
static int sector_size(sqlite3_file *file)
{
    (void)file; return 512;
}
static int device_characteristics(sqlite3_file *file)
{
    (void)file; return SQLITE_IOCAP_IMMUTABLE;
}
static const sqlite3_io_methods methods = {
    .iVersion = 1, .xClose = close_file, .xRead = read_file, .xWrite = write_file,
    .xTruncate = truncate_file, .xSync = sync_file, .xFileSize = file_size,
    .xLock = lock_file, .xUnlock = unlock_file, .xCheckReservedLock = reserved_lock,
    .xFileControl = file_control, .xSectorSize = sector_size,
    .xDeviceCharacteristics = device_characteristics,
};

static int open_file(sqlite3_vfs *vfs, const char *name, sqlite3_file *file, int flags, int *actual)
{
    (void)vfs;
    snapshot_file_t *snapshot = (snapshot_file_t *)file;
    memset(snapshot, 0, sizeof(*snapshot));
    if (!name || !(flags & SQLITE_OPEN_MAIN_DB) || !(flags & SQLITE_OPEN_READONLY))
        return SQLITE_CANTOPEN;
    snapshot->fd = open(name, O_RDONLY);
    if (snapshot->fd < 0) return SQLITE_CANTOPEN;
    snapshot->base.pMethods = &methods;
    if (actual) *actual = SQLITE_OPEN_READONLY;
    return SQLITE_OK;
}
static int delete_file(sqlite3_vfs *vfs, const char *name, int sync_dir)
{
    (void)vfs; (void)name; (void)sync_dir; return SQLITE_READONLY;
}
static int access_file(sqlite3_vfs *vfs, const char *name, int flags, int *result)
{
    (void)vfs;
    *result = flags != SQLITE_ACCESS_READWRITE && access(name, F_OK) == 0;
    return SQLITE_OK;
}
static int full_path(sqlite3_vfs *vfs, const char *name, int capacity, char *output)
{
    (void)vfs;
    if (!name || name[0] != '/') return SQLITE_CANTOPEN;
    int n = snprintf(output, (size_t)capacity, "%s", name);
    return n < 0 || n >= capacity ? SQLITE_CANTOPEN : SQLITE_OK;
}
static int random_bytes(sqlite3_vfs *vfs, int n, char *output)
{
    (void)vfs; memset(output, 0, (size_t)n); return n;
}
static int sleep_us(sqlite3_vfs *vfs, int n)
{
    (void)vfs; return n;
}
static int current_time(sqlite3_vfs *vfs, double *now)
{
    (void)vfs; *now = 0; return SQLITE_ERROR;
}
static sqlite3_vfs snapshot_vfs = {
    .iVersion = 1, .szOsFile = sizeof(snapshot_file_t), .mxPathname = VFS_PATH_MAX,
    .zName = "inkboy_snapshot", .xOpen = open_file, .xDelete = delete_file,
    .xAccess = access_file, .xFullPathname = full_path,
    .xRandomness = random_bytes, .xSleep = sleep_us, .xCurrentTime = current_time,
};
#ifdef ESP_PLATFORM
/* SQLite page caches and working allocations belong in PSRAM, leaving internal
 * DMA-capable memory available for Wi-Fi and the e-paper driver. */
static void *sqlite_alloc(int size) { return size > 0 ? heap_caps_malloc((size_t)size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT) : NULL; }
static void sqlite_free(void *ptr) { free(ptr); }
static void *sqlite_realloc(void *ptr, int size) { return size > 0 ? heap_caps_realloc(ptr, (size_t)size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT) : NULL; }
static int sqlite_size(void *ptr) { return ptr ? (int)heap_caps_get_allocated_size(ptr) : 0; }
static int sqlite_round(int size) { return size > 0 && size < INT32_MAX - 7 ? (size + 7) & ~7 : 0; }
static int sqlite_init(void *opaque) { (void)opaque; return SQLITE_OK; }
static void sqlite_shutdown(void *opaque) { (void)opaque; }
#endif
int snapshot_vfs_register(void)
{
#ifdef ESP_PLATFORM
    static bool configured;
    if (!configured) {
        sqlite3_mem_methods allocator = {sqlite_alloc, sqlite_free, sqlite_realloc, sqlite_size,
            sqlite_round, sqlite_init, sqlite_shutdown, NULL};
        int status = sqlite3_config(SQLITE_CONFIG_MALLOC, &allocator);
        if (status != SQLITE_OK) return status;
        configured = true;
    }
#endif
    return sqlite3_vfs_register(&snapshot_vfs, 0);
}
#ifdef INKBOY_SQLITE_OS_OTHER
int sqlite3_os_init(void) { return sqlite3_vfs_register(&snapshot_vfs, 1); }
int sqlite3_os_end(void) { return SQLITE_OK; }
#endif
