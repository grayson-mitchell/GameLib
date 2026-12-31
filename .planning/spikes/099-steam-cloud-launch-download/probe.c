// Spike 099: ask the running Mac Steam client to do the launch-time Steam Cloud download that it
// skips for a bridged game, through steamclient.dylib's internal IClientRemoteStorage.
//
//   probe scan                  find the engine getter (forked children, RTTI) and decode the slots
//   probe state <appid>         read-only: cloud switches, sync state, HaveLatestFilesLocally
//   probe down <appid> <flags>  SynchronizeApp(appid, Down, flags), then poll until it settles.
//                               flags: 0 = none, 2 = AutoCloud_Launch
//
// The sync type is the literal Down (1). There is deliberately no upload mode and no
// ResolveSyncConflict call here. Attach and slot rules are 065/084's: getter proven by RTTI in a
// disposable child, method called only when exactly one slot carries its function ID high half.
#include <dlfcn.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define SYNC_DOWN 1
#define MAX_SLOTS 200

typedef struct { const char *name; uint32_t fid; int slot; } method;
enum { M_SYNC, M_INPROG, M_STATE, M_LAST, M_LATEST, M_CONFLICT, M_ACCT, M_APP, M_COUNT_, M_RESOLVE, M_RUNLAUNCH, M_N };
static method M[M_N] = {
    [M_SYNC] = {"SynchronizeApp", 2065888793u, -1},
    [M_INPROG] = {"IsAppSyncInProgress", 3554676414u, -1},
    [M_STATE] = {"GetRemoteStorageSyncState", 167981263u, -1},
    [M_LAST] = {"GetLastKnownSyncState", 2456948960u, -1},
    [M_LATEST] = {"HaveLatestFilesLocally", 247100169u, -1},
    [M_CONFLICT] = {"GetConflictingFileTimestamps", 2818229823u, -1},
    [M_ACCT] = {"IsCloudEnabledForAccount", 2257905779u, -1},
    [M_APP] = {"IsCloudEnabledForApp", 2292655716u, -1},
    [M_COUNT_] = {"(unused)", 0, -1},
    [M_RESOLVE] = {"ResolveSyncConflict (guard only)", 1305994826u, -1},
    [M_RUNLAUNCH] = {"RunAutoCloudOnAppLaunch (guard only)", 3089248705u, -1},
};

static void *engine;
static int32_t hpipe, huser;
static void **vt(void *o) { return *(void ***)o; }
static const char *rtti(void *o) {
  if (!o) return "(null)";
  void *ti = vt(o)[-1];
  return ti ? *(const char **)((char *)ti + 8) : "(none)";
}
static int in_client(void *p) {
  Dl_info d;
  return p && dladdr(p, &d) && d.dli_fname && strstr(d.dli_fname, "steamclient.dylib");
}
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

static const char *attach(void) {
  char path[1024];
  snprintf(path, sizeof path, "%s/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS/steamclient.dylib", getenv("HOME"));
  void *lib = dlopen(path, RTLD_NOW | RTLD_LOCAL);
  if (!lib) return "dlopen";
  void *(*ci)(const char *, int *) = (void *(*)(const char *, int *))dlsym(lib, "CreateInterface");
  int rc = 0;
  engine = ci ? ci("CLIENTENGINE_INTERFACE_VERSION005", &rc) : NULL;
  if (!engine) return "engine";
  hpipe = ((int32_t(*)(void *))vt(engine)[0])(engine);
  if (hpipe <= 0) return "steam-not-running";
  huser = ((int32_t(*)(void *, int32_t))vt(engine)[3])(engine, hpipe);
  return huser > 0 ? NULL : "not-signed-in";
}
static void *getter(int slot) {
  return ((void *(*)(void *, int32_t, int32_t))vt(engine)[slot])(engine, huser, hpipe);
}
static int child_probe(int slot, char *out, size_t cap) {
  int fd[2];
  if (pipe(fd)) return 0;
  fflush(NULL);
  pid_t p = fork();
  if (p == 0) {
    alarm(4);
    const char *why = attach();
    char b[200];
    snprintf(b, sizeof b, "%s%s", why ? "pre:" : "", why ? why : rtti(getter(slot)));
    write(fd[1], b, strlen(b));
    _exit(0);
  }
  close(fd[1]);
  struct pollfd pf = {.fd = fd[0], .events = POLLIN};
  ssize_t n = poll(&pf, 1, 3000) > 0 ? read(fd[0], out, cap - 1) : 0;
  out[n > 0 ? n : 0] = 0;
  if (n <= 0) kill(p, SIGKILL);
  close(fd[0]);
  waitpid(p, NULL, 0);
  return n > 0;
}
static int64_t fid_of(void *fn) {
  const uint32_t *w = fn;
  for (int i = 0; i < 64; i++) {
    if ((w[i] & 0xFFE00000u) != 0x52800000u) continue;
    uint32_t rd = w[i] & 31;
    for (int j = i + 1; j < i + 9 && j < 64; j++)
      if ((w[j] & 0xFFE0001Fu) == (0x72A00000u | rd))
        return (int64_t)(((w[j] >> 5) & 0xFFFFu) << 16 | ((w[i] >> 5) & 0xFFFFu));
  }
  return -1;
}

int main(int argc, char **argv) {
  setvbuf(stdout, NULL, _IOLBF, 0);
  const char *mode = argc > 1 ? argv[1] : "scan";
  uint32_t app = argc > 2 ? (uint32_t)strtoul(argv[2], NULL, 10) : 0;
  int gslot = -1;
  char r[200];
  static const int cand[] = {24, 23, 25, 22, 26, 21, 27, 20, 28};
  for (size_t i = 0; i < sizeof cand / sizeof *cand && gslot < 0; i++) {
    int ok = child_probe(cand[i], r, sizeof r);
    if (!strcmp(mode, "scan")) printf("{\"step\":\"getter\",\"slot\":%d,\"rtti\":\"%s\"}\n", cand[i], ok ? r : "(crash/timeout)");
    if (!strncmp(r, "pre:", 4)) { printf("{\"step\":\"attach\",\"ok\":false,\"why\":\"%s\"}\n", r + 4); return 2; }
    if (ok && strstr(r, "IClientRemoteStorage")) gslot = cand[i];
  }
  if (gslot < 0) { printf("{\"step\":\"getter\",\"ok\":false}\n"); return 2; }
  const char *why = attach();
  if (why) { printf("{\"step\":\"attach\",\"ok\":false,\"why\":\"%s\"}\n", why); return 2; }
  void *rs = getter(gslot);
  if (!strstr(rtti(rs), "IClientRemoteStorage")) return 2;
  void **v = vt(rs);
  int n = 0;
  int64_t f[MAX_SLOTS];
  for (; n < MAX_SLOTS && in_client(v[n]); n++) f[n] = fid_of(v[n]);
  int bad = 0;
  for (int m = 0; m < M_N; m++) {
    if (!M[m].fid) continue;
    int hits = 0;
    for (int s = 0; s < n; s++)
      if (f[s] >= 0 && ((uint32_t)f[s] >> 16) == (M[m].fid >> 16)) { M[m].slot = s; hits++; }
    if (hits != 1) { M[m].slot = -1; bad++; }
    if (!strcmp(mode, "scan"))
      printf("{\"step\":\"method\",\"name\":\"%s\",\"slot\":%d,\"hits\":%d,\"fid\":\"0x%llx\",\"dumped\":\"0x%x\"}\n", M[m].name, M[m].slot, hits,
             M[m].slot < 0 ? 0ULL : (unsigned long long)f[M[m].slot], M[m].fid);
  }
  printf("{\"step\":\"resolve\",\"getter\":%d,\"slots\":%d,\"unresolved\":%d}\n", gslot, n, bad);
  if (!strcmp(mode, "scan")) return 0;
  if (bad || !app) return 3;

#define B1(m) (((bool(*)(void *, uint32_t))v[M[m].slot])(rs, app))
#define I1(m) (((int32_t(*)(void *, uint32_t))v[M[m].slot])(rs, app))
  double t0 = now();
#define SNAP(tag) do { uint32_t lt = 0, rt = 0; \
    bool c = ((bool(*)(void *, uint32_t, uint32_t *, uint32_t *))v[M[M_CONFLICT].slot])(rs, app, &lt, &rt); \
    printf("{\"step\":\"%s\",\"t\":%.2f,\"app\":%u,\"acctCloud\":%d,\"appCloud\":%d,\"state\":%d,\"lastKnown\":%d,\"latestLocal\":%d,\"inProgress\":%d,\"conflict\":%d,\"localTs\":%u,\"remoteTs\":%u}\n", \
      tag, now() - t0, app, ((bool(*)(void *))v[M[M_ACCT].slot])(rs), B1(M_APP), I1(M_STATE), I1(M_LAST), B1(M_LATEST), B1(M_INPROG), c, lt, rt); } while (0)
  SNAP("before");
  if (strcmp(mode, "down")) return 0;
  uint64_t flags = argc > 3 ? strtoull(argv[3], NULL, 10) : 0;
  if (flags != 0 && flags != 2) return 64;
  t0 = now();
  bool ok = ((bool(*)(void *, uint32_t, int32_t, uint64_t))v[M[M_SYNC].slot])(rs, app, SYNC_DOWN, flags);
  printf("{\"step\":\"SynchronizeApp\",\"type\":\"Down\",\"flags\":%llu,\"returned\":%d}\n", (unsigned long long)flags, ok);
  int quiet = 0;
  while (now() - t0 < 60 && quiet < 5) {
    usleep(200000);
    SNAP("poll");
    quiet = B1(M_INPROG) ? 0 : quiet + 1;
  }
  SNAP("after");
  return 0;
}
