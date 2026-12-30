// Spike 099: read-only ISteamRemoteStorage client, as the bridge helper would call it.
//   SteamAppId=<id> read <libsteam_api.dylib>     (run from an empty dir)
#include <dlfcn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
int main(int c, char **a) {
  void *l = dlopen(a[1], RTLD_NOW); if (!l) { puts(dlerror()); return 1; }
#define F(ret, name, ...) ret (*name)(__VA_ARGS__) = (ret(*)(__VA_ARGS__))dlsym(l, "SteamAPI_ISteamRemoteStorage_" #name)
  int (*init)(char *) = (int (*)(char *))dlsym(l, "SteamAPI_InitFlat"); char e[1024] = "";
  int r = init(e); printf("init=%d %s\n", r, e); if (r) return 1;
  void *rs = ((void *(*)(void))dlsym(l, "SteamAPI_SteamRemoteStorage_v016"))();
  F(int, GetFileCount, void *); F(const char *, GetFileNameAndSize, void *, int, int *); F(int, GetFileSize, void *, const char *);
  F(bool, FileExists, void *, const char *); F(bool, FilePersisted, void *, const char *); F(int, FileRead, void *, const char *, void *, int);
  F(bool, GetQuota, void *, uint64_t *, uint64_t *); F(bool, IsCloudEnabledForApp, void *); F(int64_t, GetFileTimestamp, void *, const char *);
  uint64_t t = 0, v = 0; bool q = GetQuota(rs, &t, &v); int n = GetFileCount(rs);
  printf("rs=%d quota=%d %llu/%llu appCloud=%d files=%d\n", rs != 0, q, v, t, IsCloudEnabledForApp(rs), n);
  for (int i = 0; i < n; i++) { int sz = 0; const char *nm = GetFileNameAndSize(rs, i, &sz);
    char *b = malloc(sz + 1); int got = FileRead(rs, nm, b, sz);
    printf("  %s size=%d read=%d exists=%d persisted=%d ts=%lld\n", nm, sz, got, FileExists(rs, nm), FilePersisted(rs, nm), (long long)GetFileTimestamp(rs, nm)); free(b); }
  printf("missing: exists=%d size=%d read=%d\n", FileExists(rs, "nope.sav"), GetFileSize(rs, "nope.sav"), FileRead(rs, "nope.sav", e, 8));
  usleep(1500000); ((void (*)(void))dlsym(l, "SteamAPI_Shutdown"))(); return 0; }
