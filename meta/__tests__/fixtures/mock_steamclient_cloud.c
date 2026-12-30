// TEST-ONLY mock of the two steamclient.dylib surfaces `steam-bridge-helper --steam-cloud-sync`
// walks (quick 261230-vn4): IClientEngine (CreateSteamPipe slot 0, ConnectToGlobalUser slot 3, the
// IClientRemoteStorage getter at slot 24) and IClientRemoteStorage itself, each with a hand-made
// vtable and RTTI name. Every method carries a movz/movk pair the way Steam's IPC proxies do, so
// the helper's real function-ID decode resolves them. Never shipped, never contacts Steam. Built as
// `steamclient.dylib` under a fake HOME; arm64 only.
//
// GL_FAKE_CLOUD is a space-separated key=value list; every key has a default that ends in ready 1.
// Each SynchronizeApp call appends "sync <app> <type> <flags>" to $HOME/cloud-sync-calls.txt.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int opt(const char *key, int fallback) {
  const char *all = getenv("GL_FAKE_CLOUD");
  if (!all) return fallback;
  size_t klen = strlen(key);
  for (const char *p = all; (p = strstr(p, key)) != NULL; p += klen) {
    if ((p == all || p[-1] == ' ') && p[klen] == '=') return atoi(p + klen + 1);
  }
  return fallback;
}

#define FID(lo, hi)                                                  \
  __asm__ volatile("movz w9, #" #lo "\n\tmovk w9, #" #hi            \
                   ", lsl #16" ::: "w9")

static int g_synced;
static int g_polls;

static bool m_sync(void *self, uint32_t app, int32_t type, uint64_t flags) {
  FID(0x1111, 0x7b22);
  (void)self;
  char path[2048];
  snprintf(path, sizeof path, "%s/cloud-sync-calls.txt", getenv("HOME"));
  FILE *f = fopen(path, "a");
  if (f) {
    fprintf(f, "sync %u %d %llu\n", app, type, (unsigned long long)flags);
    fclose(f);
  }
  if (!opt("accept", 1)) return false;
  g_synced = 1;
  g_polls = opt("polls", 1);
  return true;
}
static bool m_in_progress(void *self, uint32_t app) {
  FID(0x1111, 0xd3e0);
  (void)self;
  (void)app;
  if (g_polls > 0) {
    g_polls--;
    return true;
  }
  return false;
}
static int32_t m_state(void *self, uint32_t app) {
  FID(0x1111, 0x0a03);
  (void)self;
  (void)app;
  return g_synced ? opt("state", 2) : 8;
}
static bool m_latest(void *self, uint32_t app) {
  FID(0x1111, 0x0eba);
  (void)self;
  (void)app;
  return g_synced && opt("latest", 1);
}
static bool m_conflicts(void *self, uint32_t app, uint32_t *local, uint32_t *remote) {
  FID(0x1111, 0xa7fa);
  (void)self;
  (void)app;
  *local = 0;
  *remote = 0;
  return opt("conflict", 0);
}
static bool m_cloud_account(void *self) {
  FID(0x1111, 0x8694);
  (void)self;
  return opt("acct", 1);
}
static bool m_cloud_app(void *self, uint32_t app) {
  FID(0x1111, 0x88a7);
  (void)self;
  (void)app;
  return opt("app", 1);
}
static bool m_quota(void *self, uint32_t app, uint64_t *total, uint64_t *avail) {
  FID(0x1111, 0xc2e7);
  (void)self;
  (void)app;
  *total = (uint64_t)opt("quota", 1000);
  *avail = *total;
  return true;
}
static int32_t m_file_count(void *self, uint32_t app, bool flag) {
  FID(0x1111, 0xc69a);
  (void)self;
  (void)app;
  (void)flag;
  return opt("files", 0);
}

static void m_filler_a(void) { FID(0x1111, 0x0001); }
static void m_filler_b(void) { FID(0x1111, 0x0002); }

typedef struct {
  const void *vtable_for_type_info;
  const char *name;
} type_info;
static const type_info engine_ti = {NULL, "12CSteamClient"};
static const type_info rs_ti = {NULL, "23IClientRemoteStorageMap"};

// [0] is the RTTI pointer (vtable[-1]); the object points at [1].
static const void *rs_table[16];
static const void *rs_object[1];
static const void *engine_table[34];
static const void *engine_object[1];

static int32_t e_pipe(void *self) {
  (void)self;
  return opt("pipe", 1);
}
static int32_t e_user(void *self, int32_t pipe) {
  (void)self;
  (void)pipe;
  return opt("user", 1);
}
static void *e_remote_storage(void *self, int32_t user, int32_t pipe) {
  (void)self;
  (void)user;
  (void)pipe;
  return rs_object;
}
static void *e_nothing(void *self, int32_t user, int32_t pipe) {
  (void)self;
  (void)user;
  (void)pipe;
  return NULL;
}

__attribute__((visibility("default"))) void *CreateInterface(const char *name, int *rc) {
  (void)name;
  if (rc) *rc = 0;
  const void *methods[] = {
      (void *)m_filler_a,       (void *)m_sync,      (void *)m_in_progress,
      (void *)m_state,          (void *)m_latest,    (void *)m_conflicts,
      (void *)m_cloud_account,  (void *)m_cloud_app, (void *)m_quota,
      (void *)m_file_count,     NULL};
  rs_table[0] = &rs_ti;
  for (size_t i = 0; i < sizeof methods / sizeof methods[0]; i++)
    rs_table[1 + i] = methods[i];
  // gap=1: IsAppSyncInProgress no longer sits at SynchronizeApp + 1.
  if (opt("gap", 0)) {
    rs_table[3] = (void *)m_state;
    rs_table[4] = (void *)m_in_progress;
  }
  // drop=N: method N (0 based, as listed above) is replaced by an unrelated proxy.
  int drop = opt("drop", -1);
  if (drop >= 0) rs_table[1 + drop] = (void *)m_filler_b;
  rs_object[0] = &rs_table[1];

  engine_table[0] = &engine_ti;
  for (int i = 0; i < 32; i++) engine_table[1 + i] = (void *)e_nothing;
  engine_table[1 + 0] = (void *)e_pipe;
  engine_table[1 + 3] = (void *)e_user;
  engine_table[1 + 24] = (void *)e_remote_storage;
  engine_object[0] = &engine_table[1];
  return engine_object;
}
