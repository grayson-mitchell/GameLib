/*
 * gamelib_cloudsync.h -- GameLib-owned (not Valve / Wine code).
 *
 * quick 261230-vn4. `steam-bridge-helper --steam-cloud-sync <appId> --wait
 * <seconds> [--dry-run]` asks the RUNNING native macOS Steam client to DOWNLOAD
 * that app's Steam Cloud files before a bridged game starts, through
 * steamclient.dylib's internal IClientRemoteStorage (spike 099), and reports
 * whether the game may use Steam Cloud this session.
 *
 * Why. Steam downloads cloud saves when it launches a game. A bridged launch is
 * not a Steam launch, so nothing is downloaded: a game given the cloud calls
 * would read stale saves and write them over the newer ones.
 *
 * Download only. SynchronizeApp is called with sync type 1 (Down) and flags 0,
 * both literals: there is no upload mode, no flags argument and no conflict
 * resolution anywhere in this file.
 *
 * Trust model (as the sibling subcommands): nothing is called on a hard-coded
 * slot. The engine getter is found by calling candidates in fork()ed disposable
 * children and checking the RTTI name; each method is called only when exactly
 * one slot inside steamclient.dylib carries its function-ID high half, and
 * IsAppSyncInProgress must sit at SynchronizeApp + 1. Argument widths were read
 * from the arm64 IPC proxies (spike 099; GetQuota and GetFileCount from the
 * 2026-12-30 build).
 *
 * Output: exactly ONE JSON line on the original stdout; everything Steam logs
 * goes to stderr. No SteamID or file name is read or printed.
 *   {"result":"ok","ready":1,"reason":"synced","hasCloud":0|1,"state":N,"waitMs":N}  exit 0
 *   {"result":"ok","ready":0,"reason":R,"hasCloud":0|1,"state":N,"waitMs":N}         exit 0
 *       R: cloud-disabled | conflict | not-synced | refused | timeout
 *   {"result":"unavailable","reason":"..."}                                          exit 2
 *   {"result":"usage","error":"..."}                                                 exit 64
 * ready is 1 only when Steam posted its own "sync finished" callback for this
 * app with result OK, was logged on before and after, and then
 * HaveLatestFilesLocally reads 1, there are no conflicting timestamps and the
 * sync state is 2 (synchronized) or 5 (only local changes waiting to upload).
 * The callback is the evidence: the other reads describe the last sync Steam
 * knows of, so they still look synchronized after a download that failed.
 *
 * --dry-run resolves everything and reads state, calls no sync, and prints
 * ready 0 / reason "not-synced" with "dryRun":true and the raw reads.
 *
 * The whole body is arm64-only (the function-ID decode reads AArch64
 * instructions); other slices print `unsupported-arch`.
 */
#ifndef GAMELIB_CLOUDSYNC_H
#define GAMELIB_CLOUDSYNC_H

#include "gamelib_ownedapps.h"

#define GL_CS_FN_SYNCHRONIZEAPP 0x7b22u
#define GL_CS_FN_ISAPPSYNCINPROGRESS 0xd3e0u
#define GL_CS_FN_SYNCSTATE 0x0a03u
#define GL_CS_FN_HAVELATEST 0x0ebau
#define GL_CS_FN_CONFLICTS 0xa7fau
#define GL_CS_FN_CLOUDFORACCOUNT 0x8694u
#define GL_CS_FN_CLOUDFORAPP 0x88a7u
/* IClientRemoteStorageMap (OpenSteamClient); only used for hasCloud. */
#define GL_CS_FN_GETQUOTA 0xc2e7u
#define GL_CS_FN_GETFILECOUNT 0xc69au

/* ERemoteStorageSyncType: Down. There is no other value in this file. */
#define GL_CS_SYNC_DOWN 1
/* ERemoteStorageSyncState. */
#define GL_CS_STATE_SYNCHRONIZED 2
#define GL_CS_STATE_CHANGES_LOCALLY 5
#define GL_CS_STATE_CONFLICT 7

#define GL_CS_MAX_SLOTS 200
#define GL_CS_WAIT_MIN_S 1
#define GL_CS_WAIT_MAX_S 60
/* alarm() margin above the wait: the getter scan cap plus the reads. */
#define GL_CS_OVERHEAD_S (GL_IA_SCAN_CAP_MS / 1000 + 10)
#define GL_CS_POLL_MS 20
/* No sync running and no callback for this long: it ended without a result. */
#define GL_CS_SILENT_MS 5000
/* Posted to every client pipe when an app's sync ends: {u32 app, i32 EResult,
 * u32}. Measured live 2026-12-30 on two apps, in the poll where
 * IsAppSyncInProgress fell to 0. */
#define GL_CS_CB_SYNC_FINISHED 1250001
#define GL_CS_CB_SYNC_FINISHED_BYTES 12
#define GL_CS_RESULT_OK 1

#if defined(__aarch64__)

/* IPC function-ID high half of one proxy: a movz, then a movk(lsl 16) on the
 * same register within 8 words, in the first 64 words (the spike 099 decode).
 * -1 if none. */
static int gl_cs_slot_hi(void **vtable, int slot) {
  const uint32_t *w = (const uint32_t *)vtable[slot];
  if (!w) return -1;
  for (int i = 0; i < 64; i++) {
    if ((w[i] & 0xFFE00000u) != 0x52800000u) continue;
    uint32_t rd = w[i] & 31u;
    for (int j = i + 1; j < i + 9 && j < 64; j++) {
      if ((w[j] & 0xFFE0001Fu) == (0x72A00000u | rd))
        return (int)((w[j] >> 5) & 0xFFFFu);
    }
  }
  return -1;
}

/* Slot carrying `hi`, only if exactly one does; else -1. */
static int gl_cs_find_unique(void **vtable, int nslots, uint32_t hi) {
  int found = -1, matches = 0;
  for (int s = 0; s < nslots; s++) {
    if (gl_cs_slot_hi(vtable, s) == (int)hi) {
      found = s;
      matches++;
    }
  }
  return matches == 1 ? found : -1;
}

/* The engine getter that returns IClientRemoteStorage, proven by RTTI in a
 * disposable child (24 on the measured build, tried first). -1 with *reason set
 * otherwise. */
static int gl_cs_find_getter_slot(const char **reason) {
  static const int cand[] = {24, 23, 25, 22, 26, 21, 27, 20, 28};
  static char status[256];
  long started = gl_ia_now_ms();

  for (size_t i = 0; i < sizeof cand / sizeof cand[0]; i++) {
    long elapsed = gl_ia_now_ms() - started;
    if (elapsed >= GL_IA_SCAN_CAP_MS) {
      *reason = "probe-timeout";
      return -1;
    }
    int fds[2];
    if (pipe(fds) != 0) break;
    fflush(NULL);
    pid_t pid = fork();
    if (pid < 0) {
      close(fds[0]);
      close(fds[1]);
      break;
    }
    if (pid == 0) {
      close(fds[0]);
      gl_ia_scan_child(cand[i], fds[1]);
      _exit(0);
    }
    close(fds[1]);

    long remaining = GL_IA_SCAN_CAP_MS - elapsed;
    int wait_ms = remaining < GL_IA_CHILD_TIMEOUT_MS ? (int)remaining
                                                     : GL_IA_CHILD_TIMEOUT_MS;
    struct pollfd pfd = {.fd = fds[0], .events = POLLIN, .revents = 0};
    int pr = poll(&pfd, 1, wait_ms);
    size_t got = 0;
    if (pr > 0) {
      ssize_t r = read(fds[0], status, sizeof status - 1);
      if (r > 0) got = (size_t)r;
    }
    status[got] = '\0';
    if (got == 0) kill(pid, SIGKILL);
    close(fds[0]);
    int wst = 0;
    waitpid(pid, &wst, 0);

    if (strncmp(status, "pre:", 4) == 0) {
      /* A pre-getter failure is the same for every candidate: stop. */
      static char pre[128];
      snprintf(pre, sizeof pre, "%s", status + 4);
      *reason = pre;
      return -1;
    }
    if (strncmp(status, "rtti:", 5) == 0 &&
        strstr(status + 5, "IClientRemoteStorage") != NULL) {
      return cand[i];
    }
  }
  *reason = "remote-storage-not-found";
  return -1;
}

typedef struct {
  void *obj;
  void **vt;
  int sync, in_progress, state, latest, conflicts, cloud_account, cloud_app;
  int quota, file_count; /* -1 when unresolved (hasCloud only) */
} gl_cs_rs;

static int gl_cs_bool1(const gl_cs_rs *rs, int slot, uint32_t app) {
  return (((int (*)(void *, uint32_t))rs->vt[slot])(rs->obj, app) & 0xff) != 0;
}

static int gl_cs_state(const gl_cs_rs *rs, uint32_t app) {
  return ((int32_t (*)(void *, uint32_t))rs->vt[rs->state])(rs->obj, app);
}

static int gl_cs_conflict(const gl_cs_rs *rs, uint32_t app) {
  uint32_t local_ts = 0, remote_ts = 0;
  typedef int (*fn)(void *, uint32_t, uint32_t *, uint32_t *);
  return (((fn)rs->vt[rs->conflicts])(rs->obj, app, &local_ts, &remote_ts) &
          0xff) != 0;
}

/* The app has cloud quota or any cloud file; 0 when neither read resolved. */
static int gl_cs_has_cloud(const gl_cs_rs *rs, uint32_t app) {
  if (rs->quota >= 0) {
    uint64_t total = 0, avail = 0;
    typedef int (*fn)(void *, uint32_t, uint64_t *, uint64_t *);
    if ((((fn)rs->vt[rs->quota])(rs->obj, app, &total, &avail) & 0xff) != 0 &&
        total > 0)
      return 1;
  }
  if (rs->file_count >= 0) {
    typedef int32_t (*fn)(void *, uint32_t, int);
    if (((fn)rs->vt[rs->file_count])(rs->obj, app, 0) > 0) return 1;
  }
  return 0;
}

/* steamclient's flat callback pump, on this run's own pipe. */
typedef struct {
  int32_t user;
  int32_t id;
  uint8_t *data;
  int32_t len;
} gl_cs_callback;
typedef bool (*gl_cs_get_callback_t)(int32_t, gl_cs_callback *);
typedef void (*gl_cs_free_callback_t)(int32_t);

typedef struct {
  int32_t pipe;
  gl_cs_get_callback_t get;
  gl_cs_free_callback_t release;
} gl_cs_pump;

static int gl_cs_pump_open(gl_cs_pump *pump, int32_t pipe, void *in_client) {
  Dl_info di;
  if (!dladdr(in_client, &di) || !di.dli_fname) return -1;
  void *lib = dlopen(di.dli_fname, RTLD_NOW | RTLD_LOCAL | RTLD_NOLOAD);
  if (!lib) return -1;
  pump->pipe = pipe;
  pump->get = (gl_cs_get_callback_t)dlsym(lib, "Steam_BGetCallback");
  pump->release = (gl_cs_free_callback_t)dlsym(lib, "Steam_FreeLastCallback");
  return pump->get && pump->release ? 0 : -1;
}

/* Drains the pipe. The EResult of the last sync-finished callback for `app`, or
 * 0 (not an EResult) when there was none. */
static int32_t gl_cs_pump_result(const gl_cs_pump *pump, uint32_t app) {
  int32_t result = 0;
  gl_cs_callback m = {0};
  while (pump->get(pump->pipe, &m)) {
    if (m.id == GL_CS_CB_SYNC_FINISHED && m.data != NULL &&
        m.len == GL_CS_CB_SYNC_FINISHED_BYTES) {
      uint32_t id = 0;
      int32_t code = 0;
      memcpy(&id, m.data, 4);
      memcpy(&code, m.data + 4, 4);
      if (id == app) result = code;
    }
    pump->release(pump->pipe);
  }
  return result;
}

static int gl_cs_emit(int ready, const char *reason, int has_cloud, int state,
                      long wait_ms) {
  gl_ia_emit(
      "{\"result\":\"ok\",\"ready\":%d,\"reason\":\"%s\",\"hasCloud\":%d,"
      "\"state\":%d,\"waitMs\":%ld}",
      ready, reason, has_cloud, state, wait_ms);
  return GL_IA_EXIT_OK;
}

static int gl_cs_run(uint32_t app, int wait_s, int dry_run) {
  /* Steam / steamclient may print on stdout; keep fd 1 for our one line only. */
  fflush(NULL);
  gl_ia_out_fd = dup(1);
  if (gl_ia_out_fd < 0) gl_ia_out_fd = 1;
  else dup2(2, 1);
  alarm(GL_CS_OVERHEAD_S + wait_s); /* a hung client call must not hang us */

  /* Before attaching: the scan forks, and the children attach on their own. */
  const char *reason = NULL;
  int getter = gl_cs_find_getter_slot(&reason);
  if (getter < 0) return gl_ia_unavailable(reason);

  gl_ia_session s = {0};
  const char *why = gl_ia_attach(&s);
  if (why) return gl_ia_unavailable(why);

  gl_cs_rs rs = {0};
  rs.obj = gl_ia_call_getter(&s, getter);
  if (!rs.obj || !strstr(gl_ia_rtti(rs.obj), "IClientRemoteStorage"))
    return gl_ia_unavailable("remote-storage-not-found");
  rs.vt = gl_ia_vt(rs.obj);
  int n = 0;
  while (n < GL_CS_MAX_SLOTS && gl_oa_in_steamclient(rs.vt[n])) n++;

  /* Everything this run will call is resolved before anything is called. */
  rs.sync = gl_cs_find_unique(rs.vt, n, GL_CS_FN_SYNCHRONIZEAPP);
  if (rs.sync < 0) return gl_ia_unavailable("method-unverified:SynchronizeApp");
  rs.in_progress = gl_cs_find_unique(rs.vt, n, GL_CS_FN_ISAPPSYNCINPROGRESS);
  if (rs.in_progress < 0)
    return gl_ia_unavailable("method-unverified:IsAppSyncInProgress");
  /* The neighbour guard: a rearranged vtable is not one we have measured. */
  if (rs.in_progress != rs.sync + 1)
    return gl_ia_unavailable("method-unverified:SynchronizeApp");
  rs.state = gl_cs_find_unique(rs.vt, n, GL_CS_FN_SYNCSTATE);
  if (rs.state < 0)
    return gl_ia_unavailable("method-unverified:GetRemoteStorageSyncState");
  rs.latest = gl_cs_find_unique(rs.vt, n, GL_CS_FN_HAVELATEST);
  if (rs.latest < 0)
    return gl_ia_unavailable("method-unverified:HaveLatestFilesLocally");
  rs.conflicts = gl_cs_find_unique(rs.vt, n, GL_CS_FN_CONFLICTS);
  if (rs.conflicts < 0)
    return gl_ia_unavailable("method-unverified:GetConflictingFileTimestamps");
  rs.cloud_account = gl_cs_find_unique(rs.vt, n, GL_CS_FN_CLOUDFORACCOUNT);
  if (rs.cloud_account < 0)
    return gl_ia_unavailable("method-unverified:IsCloudEnabledForAccount");
  rs.cloud_app = gl_cs_find_unique(rs.vt, n, GL_CS_FN_CLOUDFORAPP);
  if (rs.cloud_app < 0)
    return gl_ia_unavailable("method-unverified:IsCloudEnabledForApp");
  rs.quota = gl_cs_find_unique(rs.vt, n, GL_CS_FN_GETQUOTA);
  rs.file_count = gl_cs_find_unique(rs.vt, n, GL_CS_FN_GETFILECOUNT);

  gl_cs_pump pump = {0};
  if (gl_cs_pump_open(&pump, s.pipe, rs.vt[rs.in_progress]) != 0)
    return gl_ia_unavailable("no-callback-pump");
  void *cu = gl_ia_call_getter(&s, GL_OA_ENGINE_SLOT_GETICLIENTUSER);
  if (!cu || !strstr(gl_ia_rtti(cu), "IClientUser"))
    return gl_ia_unavailable("no-iclientuser");
  void **uvt = gl_ia_vt(cu);
  int un = 0;
  while (un < GL_OA_MAX_SLOTS && gl_oa_in_steamclient(uvt[un])) un++;
  int s_on = gl_oa_find_unique(uvt, un, GL_OA_FN_BLOGGEDON);
  if (s_on < 0) return gl_ia_unavailable("method-unverified:BLoggedOn");
#define GL_CS_LOGGED_ON() ((((int (*)(void *))uvt[s_on])(cu) & 0xff) != 0)

  int has_cloud = gl_cs_has_cloud(&rs, app);
  int acct = (((int (*)(void *))rs.vt[rs.cloud_account])(rs.obj) & 0xff) != 0;
  int appc = gl_cs_bool1(&rs, rs.cloud_app, app);

  if (dry_run) {
    gl_ia_emit(
        "{\"result\":\"ok\",\"ready\":0,\"reason\":\"not-synced\","
        "\"hasCloud\":%d,\"state\":%d,\"waitMs\":0,\"dryRun\":true,"
        "\"cloudAccount\":%d,\"cloudApp\":%d,\"haveLatest\":%d,"
        "\"conflict\":%d,\"inProgress\":%d,\"getterSlot\":%d,\"syncSlot\":%d,"
        "\"quotaSlot\":%d,\"fileCountSlot\":%d}",
        has_cloud, gl_cs_state(&rs, app), acct, appc,
        gl_cs_bool1(&rs, rs.latest, app), gl_cs_conflict(&rs, app),
        gl_cs_bool1(&rs, rs.in_progress, app), getter, rs.sync, rs.quota,
        rs.file_count);
    return GL_IA_EXIT_OK;
  }

  /* The user's own Steam switches. Off: nothing is synced. */
  if (!acct || !appc)
    return gl_cs_emit(0, "cloud-disabled", has_cloud, gl_cs_state(&rs, app), 0);

  /* Without a logon Steam cannot ask the cloud, and may keep old good reads. */
  if (!GL_CS_LOGGED_ON()) return gl_ia_unavailable("not-logged-on");

  (void)gl_cs_pump_result(&pump, app); /* an earlier sync's result is not ours */
  long started = gl_ia_now_ms();
  typedef int (*sync_fn)(void *, uint32_t, int32_t, uint64_t);
  int accepted = (((sync_fn)rs.vt[rs.sync])(rs.obj, app, GL_CS_SYNC_DOWN,
                                            (uint64_t)0) &
                  0xff) != 0;
  if (!accepted)
    return gl_cs_emit(0, "refused", has_cloud || gl_cs_has_cloud(&rs, app),
                      gl_cs_state(&rs, app), gl_ia_now_ms() - started);

  int32_t result = 0;
  long idle_since = started;
  for (;;) {
    int32_t got = gl_cs_pump_result(&pump, app);
    if (got != 0) result = got;
    int busy = gl_cs_bool1(&rs, rs.in_progress, app);
    long now = gl_ia_now_ms();
    if (busy) idle_since = now;
    if (result != 0 && !busy) break;
    if (now - started >= (long)wait_s * 1000L)
      return gl_cs_emit(0, "timeout", has_cloud || gl_cs_has_cloud(&rs, app),
                        gl_cs_state(&rs, app), now - started);
    if (now - idle_since >= GL_CS_SILENT_MS) break;
    struct timespec nap = {0, GL_CS_POLL_MS * 1000000L};
    nanosleep(&nap, NULL);
  }
  long waited = gl_ia_now_ms() - started;
  int logged_on = GL_CS_LOGGED_ON();
#undef GL_CS_LOGGED_ON

  /* A sync downloads new files: an app with no cloud before may have it now. */
  if (!has_cloud) has_cloud = gl_cs_has_cloud(&rs, app);
  int conflict = gl_cs_conflict(&rs, app);
  int latest = gl_cs_bool1(&rs, rs.latest, app);
  int state = gl_cs_state(&rs, app);
  if (conflict || state == GL_CS_STATE_CONFLICT)
    return gl_cs_emit(0, "conflict", has_cloud, state, waited);
  if (result == GL_CS_RESULT_OK && logged_on && latest &&
      (state == GL_CS_STATE_SYNCHRONIZED ||
       state == GL_CS_STATE_CHANGES_LOCALLY))
    return gl_cs_emit(1, "synced", has_cloud, state, waited);
  return gl_cs_emit(0, "not-synced", has_cloud, state, waited);
}

#endif /* __aarch64__ */

/* Digits only, 1..max_digits long, value <= max. */
static bool gl_cs_parse_uint(const char *v, size_t max_digits,
                             unsigned long long max, unsigned long long *out) {
  size_t len = strlen(v);
  if (len < 1 || len > max_digits) return false;
  unsigned long long value = 0;
  for (size_t i = 0; i < len; i++) {
    if (v[i] < '0' || v[i] > '9') return false;
    value = value * 10 + (unsigned long long)(v[i] - '0');
  }
  if (value > max) return false;
  *out = value;
  return true;
}

/* argv[1] == "--steam-cloud-sync" <appId> --wait <1..60> [--dry-run]. Same
 * isolation as the sibling subcommands: no secret env block, no steam_appid.txt,
 * no libsteam_api, no socket server; AppID sources dropped and cwd "/" before it
 * attaches, so Mac Steam never tracks this process as a running game. */
static int gamelib_cloudsync_main(int argc, char **argv) {
  unsigned long long app = 0, wait_s = 0;
  int dry_run = 0, have_wait = 0;
  if (argc < 3 || !gl_cs_parse_uint(argv[2], 10, 0xffffffffull, &app) ||
      app == 0)
    return gl_ia_usage("bad-appid");
  for (int i = 3; i < argc; i++) {
    if (strcmp(argv[i], "--dry-run") == 0) {
      dry_run = 1;
    } else if (strcmp(argv[i], "--wait") == 0 && i + 1 < argc) {
      if (!gl_cs_parse_uint(argv[++i], 2, GL_CS_WAIT_MAX_S, &wait_s) ||
          wait_s < GL_CS_WAIT_MIN_S)
        return gl_ia_usage("bad-wait");
      have_wait = 1;
    } else {
      return gl_ia_usage("unknown-argument");
    }
  }
  if (!have_wait && !dry_run) return gl_ia_usage("missing-wait");

  unsetenv("SteamAppId");
  unsetenv("SteamGameId");
  unsetenv("SteamOverlayGameId");
  if (chdir("/") != 0) return gl_ia_unavailable("chdir-failed");

#if defined(__aarch64__)
  return gl_cs_run((uint32_t)app, (int)wait_s, dry_run);
#else
  (void)app;
  (void)dry_run;
  return gl_ia_unavailable("unsupported-arch");
#endif
}

#endif /* GAMELIB_CLOUDSYNC_H */
