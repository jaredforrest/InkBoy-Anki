#ifndef INKBOY_SNAPSHOT_VFS_H
#define INKBOY_SNAPSHOT_VFS_H
#include <sqlite3.h>

/* Register a read-only, single-process VFS for a closed Anki snapshot. */
int snapshot_vfs_register(void);
#endif
