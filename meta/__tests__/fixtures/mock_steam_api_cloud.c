// TEST-ONLY mock libsteam_api.dylib for the bridge helper's ISteamRemoteStorage path (quick
// 261230-vn4): InitFlat, manual dispatch with call results, and the v016 storage flats over an
// in-memory file table. It never talks to Steam. Every storage call appends one line to
// $HOME/mock-rs-calls.txt: the method, a length and an FNV-1a hash of the bytes. Names are the
// tests' own synthetic ones and are never written to the log.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define EXPORT __attribute__((visibility("default")))
#define MAX_FILES 8
#define MAX_STREAMS 32
#define MAX_PENDING 16

static struct file {
  char name[8192];
  uint8_t *data;
  int32_t len;
} g_files[MAX_FILES];

static struct stream {
  uint64_t h;
  char name[8192];
  uint8_t *data;
  int32_t len;
} g_streams[MAX_STREAMS];

static struct pending {
  uint64_t h;
  int32_t id;
  int posted;
  uint32_t offset, cub;
  int file;
} g_pending[MAX_PENDING];

static uint64_t g_next_handle = 100;

static uint64_t fnv(const uint8_t *p, size_t n) {
  uint64_t h = 1469598103934665603ULL;
  for (size_t i = 0; i < n; i++) h = (h ^ p[i]) * 1099511628211ULL;
  return h;
}

static void note(const char *method, const void *bytes, int64_t len) {
  char path[2048];
  snprintf(path, sizeof path, "%s/mock-rs-calls.txt", getenv("HOME"));
  FILE *f = fopen(path, "a");
  if (!f) return;
  fprintf(f, "%s len=%lld hash=%016llx\n", method, (long long)len,
          bytes && len > 0 ? (unsigned long long)fnv(bytes, (size_t)len) : 0ULL);
  fclose(f);
}

static int find(const char *name) {
  for (int i = 0; i < MAX_FILES; i++)
    if (g_files[i].data && strcmp(g_files[i].name, name) == 0) return i;
  return -1;
}

static bool store(const char *name, const void *data, int32_t len) {
  int i = find(name);
  if (i < 0)
    for (i = 0; i < MAX_FILES && g_files[i].data; i++) {}
  if (i >= MAX_FILES || strlen(name) >= sizeof g_files[i].name) return false;
  uint8_t *copy = malloc(len ? (size_t)len : 1);
  memcpy(copy, data, (size_t)len);
  free(g_files[i].data);
  g_files[i].data = copy;
  g_files[i].len = len;
  snprintf(g_files[i].name, sizeof g_files[i].name, "%s", name);
  return true;
}

EXPORT int SteamAPI_InitFlat(char *err) {
  err[0] = 0;
  return 0;
}
EXPORT void SteamAPI_RunCallbacks(void) {}

// ---- manual dispatch: one SteamAPICallCompleted_t per finished async call ----
typedef struct __attribute__((packed, aligned(4))) {
  int32_t user, callback;
  uint8_t *param;
  int32_t cub;
} callback_msg;
static struct {
  uint64_t h;
  int32_t id;
  uint32_t cub;
} g_completed;

EXPORT int32_t SteamAPI_GetHSteamPipe(void) { return 1; }
EXPORT void SteamAPI_ManualDispatch_Init(void) {}
EXPORT void SteamAPI_ManualDispatch_RunFrame(int32_t pipe) { (void)pipe; }
EXPORT void SteamAPI_ManualDispatch_FreeLastCallback(int32_t pipe) { (void)pipe; }
EXPORT bool SteamAPI_ManualDispatch_GetNextCallback(int32_t pipe, callback_msg *msg) {
  (void)pipe;
  for (int i = 0; i < MAX_PENDING; i++) {
    struct pending *p = &g_pending[i];
    if (!p->h || p->posted) continue;
    p->posted = 1;
    g_completed.h = p->h;
    g_completed.id = p->id;
    g_completed.cub = p->id == 1331 ? 4 : 20;
    msg->user = 1;
    msg->callback = 703;
    msg->param = (uint8_t *)&g_completed;
    msg->cub = 16;
    return true;
  }
  return false;
}
EXPORT bool SteamAPI_ManualDispatch_GetAPICallResult(int32_t pipe, uint64_t h, void *out, int cub,
                                                     int id, bool *failed) {
  (void)pipe;
  *failed = false;
  for (int i = 0; i < MAX_PENDING; i++) {
    struct pending *p = &g_pending[i];
    if (p->h != h || p->id != id) continue;
    int32_t ok = 1;
    if (id == 1331 && cub == 4) {
      memcpy(out, &ok, 4);
      p->h = 0;
      return true;
    }
    if (id == 1332 && cub == 20) {
      uint8_t *o = out;
      memcpy(o, &h, 8);
      memcpy(o + 8, &ok, 4);
      memcpy(o + 12, &p->offset, 4);
      memcpy(o + 16, &p->cub, 4);
      return true;
    }
    return false;
  }
  return false;
}

static uint64_t queue(int32_t id, int file, uint32_t offset, uint32_t cub) {
  for (int i = 0; i < MAX_PENDING; i++) {
    if (g_pending[i].h) continue;
    g_pending[i] = (struct pending){g_next_handle++, id, 0, offset, cub, file};
    return g_pending[i].h;
  }
  return 0;
}

// ---- ISteamRemoteStorage, version 016 ----
static int g_self;
EXPORT void *SteamAPI_SteamRemoteStorage_v016(void) { return &g_self; }

#define RS(name) EXPORT name

RS(bool SteamAPI_ISteamRemoteStorage_FileWrite)(void *s, const char *n, const void *d, int32_t len) {
  (void)s;
  note("FileWrite", d, len);
  return store(n, d, len);
}
RS(int32_t SteamAPI_ISteamRemoteStorage_FileRead)(void *s, const char *n, void *d, int32_t len) {
  (void)s;
  int i = find(n);
  int32_t got = i < 0 ? 0 : (g_files[i].len < len ? g_files[i].len : len);
  if (got > 0) memcpy(d, g_files[i].data, (size_t)got);
  note("FileRead", d, got);
  return got;
}
RS(uint64_t SteamAPI_ISteamRemoteStorage_FileWriteAsync)(void *s, const char *n, const void *d,
                                                         uint32_t len) {
  (void)s;
  note("FileWriteAsync", d, len);
  if (!store(n, d, (int32_t)len)) return 0;
  return queue(1331, find(n), 0, len);
}
RS(uint64_t SteamAPI_ISteamRemoteStorage_FileReadAsync)(void *s, const char *n, uint32_t off,
                                                        uint32_t len) {
  (void)s;
  note("FileReadAsync", NULL, len);
  int i = find(n);
  if (i < 0 || off > (uint32_t)g_files[i].len) return 0;
  uint32_t left = (uint32_t)g_files[i].len - off;
  return queue(1332, i, off, len < left ? len : left);
}
RS(bool SteamAPI_ISteamRemoteStorage_FileReadAsyncComplete)(void *s, uint64_t h, void *d,
                                                            uint32_t len) {
  (void)s;
  for (int i = 0; i < MAX_PENDING; i++) {
    struct pending *p = &g_pending[i];
    if (p->h != h || p->id != 1332 || len > p->cub) continue;
    memcpy(d, g_files[p->file].data + p->offset, len);
    note("FileReadAsyncComplete", d, len);
    p->h = 0;
    return true;
  }
  return false;
}
RS(bool SteamAPI_ISteamRemoteStorage_FileForget)(void *s, const char *n) {
  (void)s;
  note("FileForget", NULL, 0);
  return find(n) >= 0;
}
RS(bool SteamAPI_ISteamRemoteStorage_FileDelete)(void *s, const char *n) {
  (void)s;
  note("FileDelete", NULL, 0);
  int i = find(n);
  if (i < 0) return false;
  free(g_files[i].data);
  g_files[i].data = NULL;
  return true;
}
RS(bool SteamAPI_ISteamRemoteStorage_FileExists)(void *s, const char *n) {
  (void)s;
  note("FileExists", NULL, 0);
  return find(n) >= 0;
}
RS(bool SteamAPI_ISteamRemoteStorage_FilePersisted)(void *s, const char *n) {
  (void)s;
  note("FilePersisted", NULL, 0);
  return find(n) >= 0;
}
RS(int32_t SteamAPI_ISteamRemoteStorage_GetFileSize)(void *s, const char *n) {
  (void)s;
  note("GetFileSize", NULL, 0);
  int i = find(n);
  return i < 0 ? 0 : g_files[i].len;
}
RS(int64_t SteamAPI_ISteamRemoteStorage_GetFileTimestamp)(void *s, const char *n) {
  (void)s;
  (void)n;
  note("GetFileTimestamp", NULL, 0);
  return 1234567;
}
RS(bool SteamAPI_ISteamRemoteStorage_SetSyncPlatforms)(void *s, const char *n, uint32_t p) {
  (void)s;
  (void)n;
  note("SetSyncPlatforms", NULL, p);
  return true;
}
RS(uint32_t SteamAPI_ISteamRemoteStorage_GetSyncPlatforms)(void *s, const char *n) {
  (void)s;
  (void)n;
  note("GetSyncPlatforms", NULL, 0);
  return 1;
}

RS(uint64_t SteamAPI_ISteamRemoteStorage_FileWriteStreamOpen)(void *s, const char *n) {
  (void)s;
  note("FileWriteStreamOpen", NULL, 0);
  for (int i = 0; i < MAX_STREAMS; i++) {
    if (g_streams[i].h) continue;
    g_streams[i].h = g_next_handle++;
    g_streams[i].len = 0;
    snprintf(g_streams[i].name, sizeof g_streams[i].name, "%s", n);
    return g_streams[i].h;
  }
  return UINT64_MAX;
}
static struct stream *stream_of(uint64_t h) {
  for (int i = 0; i < MAX_STREAMS; i++)
    if (h && g_streams[i].h == h) return &g_streams[i];
  return NULL;
}
RS(bool SteamAPI_ISteamRemoteStorage_FileWriteStreamWriteChunk)(void *s, uint64_t h, const void *d,
                                                                int32_t len) {
  (void)s;
  note("FileWriteStreamWriteChunk", d, len);
  struct stream *st = stream_of(h);
  if (!st) return false;
  st->data = realloc(st->data, (size_t)st->len + (size_t)len);
  memcpy(st->data + st->len, d, (size_t)len);
  st->len += len;
  return true;
}
RS(bool SteamAPI_ISteamRemoteStorage_FileWriteStreamClose)(void *s, uint64_t h) {
  (void)s;
  struct stream *st = stream_of(h);
  if (!st) return false;
  note("FileWriteStreamClose", st->data, st->len);
  bool ok = store(st->name, st->data ? st->data : (const uint8_t *)"", st->len);
  st->h = 0;
  return ok;
}
RS(bool SteamAPI_ISteamRemoteStorage_FileWriteStreamCancel)(void *s, uint64_t h) {
  (void)s;
  struct stream *st = stream_of(h);
  if (!st) return false;
  note("FileWriteStreamCancel", NULL, st->len);
  st->h = 0;
  return true;
}

RS(int32_t SteamAPI_ISteamRemoteStorage_GetFileCount)(void *s) {
  (void)s;
  note("GetFileCount", NULL, 0);
  return 3;
}
RS(const char *SteamAPI_ISteamRemoteStorage_GetFileNameAndSize)(void *s, int32_t i, int32_t *size) {
  (void)s;
  static char name[64];
  static char huge[5000];
  note("GetFileNameAndSize", NULL, i);
  *size = 0;
  if (i == 99) {
    memset(huge, 'x', sizeof huge - 1);
    return huge;
  }
  if (i < 0 || i > 20) return "";
  snprintf(name, sizeof name, "name-%d", i);
  *size = 1000 + i;
  return name;
}
RS(bool SteamAPI_ISteamRemoteStorage_GetQuota)(void *s, uint64_t *total, uint64_t *avail) {
  (void)s;
  note("GetQuota", NULL, 0);
  *total = 5000000000ULL;
  *avail = 1000;
  return true;
}
RS(bool SteamAPI_ISteamRemoteStorage_IsCloudEnabledForAccount)(void *s) {
  (void)s;
  note("IsCloudEnabledForAccount", NULL, 0);
  return true;
}
RS(bool SteamAPI_ISteamRemoteStorage_IsCloudEnabledForApp)(void *s) {
  (void)s;
  note("IsCloudEnabledForApp", NULL, 0);
  return true;
}
RS(int32_t SteamAPI_ISteamRemoteStorage_GetLocalFileChangeCount)(void *s) {
  (void)s;
  note("GetLocalFileChangeCount", NULL, 0);
  return 1;
}
RS(const char *SteamAPI_ISteamRemoteStorage_GetLocalFileChange)(void *s, int32_t i, int32_t *change,
                                                                int32_t *path) {
  (void)s;
  note("GetLocalFileChange", NULL, i);
  *change = 2;
  *path = 1;
  return "changed-0";
}
RS(bool SteamAPI_ISteamRemoteStorage_BeginFileWriteBatch)(void *s) {
  (void)s;
  note("BeginFileWriteBatch", NULL, 0);
  return true;
}
RS(bool SteamAPI_ISteamRemoteStorage_EndFileWriteBatch)(void *s) {
  (void)s;
  note("EndFileWriteBatch", NULL, 0);
  return true;
}
