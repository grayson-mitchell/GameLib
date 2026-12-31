// TEST-ONLY host build of the generated Windows shim's ISteamRemoteStorage code (quick
// 261230-vn4). The test writes `rs_transport.inc` (bridge_handshake, bridge_transact_once and
// bridge_transact_locked cut verbatim out of the generated shim), `rs_local.inc`
// (REMOTE_STORAGE_LOCAL_C) and `rs_ids.h` (ordinals and slots from the manifests) beside a build of
// this file, so the game-side chunking runs unchanged against the real compiled helper.
//
// Usage: host <port> <scenario>. The launch secret comes from GAMELIB_BRIDGE_SECRET.
// GL_DROP_FRAME=N drops the Nth storage frame as a lost connection (nothing is sent).
// GL_CUT_READ=N closes the connection before the Nth resendable storage frame; it is then sent on
// a new one.
#include <arpa/inet.h>
#include <netinet/in.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#include "rs_ids.h"

typedef int SOCKET;
typedef int SRWLOCK;
#define INVALID_SOCKET (-1)
#define SRWLOCK_INIT 0
#define closesocket close
static void AcquireSRWLockExclusive(SRWLOCK *l) {
  if (*l) {
    fprintf(stderr, "recursive lock\n");
    abort();
  }
  *l = 1;
}
static void ReleaseSRWLockExclusive(SRWLOCK *l) {
  if (!*l) {
    fprintf(stderr, "unlock without lock\n");
    abort();
  }
  *l = 0;
}

#define BRIDGE_CONTROL_ORDINAL 0xffff
#define BRIDGE_CONTROL_SLOT_HELLO 2
#define BRIDGE_SECRET_HEX_LEN 64

static SOCKET g_bridge_sock = INVALID_SOCKET;
static uint32_t g_next_request_id = 1;
static SRWLOCK g_bridge_lock = SRWLOCK_INIT;
static const char *g_bridge_secret;
static int g_port;

static int bridge_handshake(SOCKET s);
static int bridge_ensure_connected(void) {
  if (g_bridge_sock != INVALID_SOCKET) return 1;
  SOCKET s = socket(AF_INET, SOCK_STREAM, 0);
  struct sockaddr_in a;
  memset(&a, 0, sizeof a);
  a.sin_family = AF_INET;
  a.sin_port = htons((uint16_t)g_port);
  a.sin_addr.s_addr = inet_addr("127.0.0.1");
  int one = 1;
  setsockopt(s, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one);
  if (connect(s, (struct sockaddr *)&a, sizeof a) != 0 || !bridge_handshake(s)) {
    close(s);
    return 0;
  }
  g_bridge_sock = s;
  return 1;
}

static int g_drop_frame, g_frames;
static int bridge_transact_once(uint16_t ordinal, uint16_t slot, const uint8_t *argBuf,
                                uint32_t argLen, uint8_t *retBuf, uint32_t retBufCap,
                                uint32_t *retLenOut, int *transportFailed);
static int bridge_transact_locked(uint16_t ordinal, uint16_t slot, const uint8_t *argBuf,
                                  uint32_t argLen, uint8_t *retBuf, uint32_t retBufCap,
                                  uint32_t *retLenOut);

#include "rs_transport.inc"

// Fault injection sits between the storage code and the real transport.
static int gl_test_once(uint16_t ordinal, uint16_t slot, const uint8_t *argBuf, uint32_t argLen,
                        uint8_t *retBuf, uint32_t retBufCap, uint32_t *retLenOut,
                        int *transportFailed) {
  if (ordinal != BRIDGE_CONTROL_ORDINAL && ++g_frames == g_drop_frame) {
    *retLenOut = 0;
    *transportFailed = 1;
    return 0;
  }
  return bridge_transact_once(ordinal, slot, argBuf, argLen, retBuf, retBufCap, retLenOut,
                              transportFailed);
}
static int g_cut_read, g_reads;
static int gl_test_locked(uint16_t ordinal, uint16_t slot, const uint8_t *argBuf, uint32_t argLen,
                          uint8_t *retBuf, uint32_t retBufCap, uint32_t *retLenOut) {
  if (ordinal != BRIDGE_CONTROL_ORDINAL && ++g_reads == g_cut_read) {
    close(g_bridge_sock);
    g_bridge_sock = INVALID_SOCKET;
  }
  return bridge_transact_locked(ordinal, slot, argBuf, argLen, retBuf, retBufCap, retLenOut);
}
#define bridge_transact_once gl_test_once
#define bridge_transact_locked gl_test_locked
#include "rs_local.inc"
#undef bridge_transact_once
#undef bridge_transact_locked

#define BIG 200000

static uint8_t *pattern(size_t n, unsigned seed) {
  uint8_t *p = malloc(n ? n : 1);
  for (size_t i = 0; i < n; i++) p[i] = (uint8_t)((i * 131u + seed + (i >> 9)) & 0xff);
  return p;
}

// Waits (bounded) for one call result through CONTROL slot 11, as SteamAPI_RunCallbacks does.
// Returns the callback id, filling `failed` and up to 32 bytes of `out`.
static int drain(uint64_t want, int *failed, uint8_t *out, uint32_t *cubOut) {
  for (int tries = 0; tries < 100; tries++) {
    uint8_t buf[4096];
    uint32_t len = 0;
    AcquireSRWLockExclusive(&g_bridge_lock);
    int ok = bridge_transact_locked(BRIDGE_CONTROL_ORDINAL, 11, NULL, 0, buf, sizeof buf, &len);
    ReleaseSRWLockExclusive(&g_bridge_lock);
    uint32_t count = 0;
    if (ok && len >= 4) memcpy(&count, buf, 4);
    if (count == 1) {
      uint64_t h;
      int32_t id;
      uint32_t f, cub;
      memcpy(&h, buf + 4, 8);
      memcpy(&id, buf + 12, 4);
      memcpy(&f, buf + 16, 4);
      memcpy(&cub, buf + 20, 4);
      if (h != want || cub > 32) return -1;
      *failed = (int)f;
      *cubOut = cub;
      memcpy(out, buf + 24, cub);
      return id;
    }
    usleep(20000);
  }
  return 0;
}

int main(int argc, char **argv) {
  if (argc != 3) return 64;
  g_port = atoi(argv[1]);
  g_bridge_secret = getenv("GAMELIB_BRIDGE_SECRET");
  const char *drop = getenv("GL_DROP_FRAME");
  g_drop_frame = drop ? atoi(drop) : 0;
  const char *cut = getenv("GL_CUT_READ");
  g_cut_read = cut ? atoi(cut) : 0;
  const char *sc = argv[2];
  uint8_t *data = pattern(BIG, 7);
  uint8_t *back = malloc(BIG + 1000);

  if (strcmp(sc, "write") == 0) {
    printf("write=%d\n", gl_rs_file_write(RS_FileWrite, "slot-a", data, BIG));
    return 0;
  }
  if (strcmp(sc, "roundtrip") == 0) {
    printf("write=%d\n", gl_rs_file_write(RS_FileWrite, "slot-a", data, BIG));
    memset(back, 0xAA, BIG + 1000);
    int32_t got = gl_rs_file_read(RS_FileRead, "slot-a", back, BIG + 1000);
    printf("read=%d same=%d tail=%d\n", got, memcmp(data, back, BIG) == 0, back[BIG] == 0xAA);
    memset(back, 0xAA, BIG + 1000);
    got = gl_rs_file_read(RS_FileRead, "slot-a", back, 100);
    printf("short=%d same=%d tail=%d\n", got, memcmp(data, back, 100) == 0, back[100] == 0xAA);
    memset(back, 0xAA, BIG + 1000);
    got = gl_rs_file_read(RS_FileRead, "absent", back, 100);
    printf("absent=%d untouched=%d\n", got, back[0] == 0xAA);
    return 0;
  }
  if (strcmp(sc, "lostread") == 0) {
    printf("write=%d\n", gl_rs_file_write(RS_FileWrite, "slot-a", data, BIG));
    memset(back, 0xAA, BIG);
    // The connection drops and comes back between chunks: the snapshot is gone.
    AcquireSRWLockExclusive(&g_bridge_lock);
    uint32_t token = ++g_rs_token, want = BIG, got = 0;
    memcpy(g_rs_req, &token, 4);
    memcpy(g_rs_req + 4, &want, 4);
    uint32_t reqLen = gl_rs_put_name(12, "slot-a");
    uint32_t offset = 0;
    memcpy(g_rs_req + 8, &offset, 4);
    int first = bridge_transact_locked(RS_FileRead, g_rs_req, reqLen, g_rs_reply,
                                       sizeof g_rs_reply, &got);
    close(g_bridge_sock);
    g_bridge_sock = INVALID_SOCKET;
    offset = GL_RS_CHUNK_BYTES;
    memcpy(g_rs_req + 8, &offset, 4);
    int second = bridge_transact_locked(RS_FileRead, g_rs_req, reqLen, g_rs_reply,
                                        sizeof g_rs_reply, &got);
    ReleaseSRWLockExclusive(&g_bridge_lock);
    printf("first=%d second=%d\n", first, second);
    return 0;
  }
  if (strcmp(sc, "async") == 0) {
    int failed = 1;
    uint8_t res[32];
    uint32_t cub = 0;
    uint64_t h = gl_rs_file_write_async(RS_FileWriteAsync, "slot-a", data, BIG);
    int id = drain(h, &failed, res, &cub);
    printf("writeHandle=%d id=%d failed=%d cub=%u\n", h != 0, id, failed, cub);
    h = gl_rs_file_read_async(RS_FileReadAsync, "slot-a", 1000, BIG);
    id = drain(h, &failed, res, &cub);
    uint32_t offset = 0, got = 0;
    uint64_t inside = 0;
    memcpy(&inside, res, 8);
    memcpy(&offset, res + 12, 4);
    memcpy(&got, res + 16, 4);
    printf("readHandle=%d id=%d failed=%d cub=%u echo=%d offset=%u got=%u\n", h != 0, id, failed,
           cub, inside == h, offset, got);
    memset(back, 0, BIG);
    int ok = gl_rs_file_read_async_complete(RS_FileReadAsyncComplete, h, back, got);
    printf("complete=%d same=%d\n", ok, memcmp(back, data + 1000, BIG - 1000) == 0);
    printf("again=%d\n", gl_rs_file_read_async_complete(RS_FileReadAsyncComplete, h, back, got));
    return 0;
  }
  if (strcmp(sc, "stream") == 0 || strcmp(sc, "idle") == 0) {
    uint64_t h = gl_rs_stream_open(RS_FileWriteStreamOpen, "slot-s");
    int a = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, BIG / 2);
    // The helper closes a connection idle for 5 s: a stream must outlive it.
    if (strcmp(sc, "idle") == 0) sleep(7);
    int z = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, 0);
    int b = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data + BIG / 2, BIG / 2);
    int c = gl_rs_stream_close(RS_FileWriteStreamClose, h);
    printf("open=%d chunks=%d%d%d close=%d\n", h != 0 && h != GL_RS_STREAM_INVALID, a, z, b, c);
    int32_t got = gl_rs_file_read(RS_FileRead, "slot-s", back, BIG + 1000);
    printf("read=%d same=%d\n", got, got == BIG && memcmp(data, back, BIG) == 0);
    return 0;
  }
  if (strcmp(sc, "streambad") == 0) {
    uint64_t h = gl_rs_stream_open(RS_FileWriteStreamOpen, "slot-s");
    int a = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, BIG);
    int n = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, NULL, 10);
    int b = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, 10);
    int c = gl_rs_stream_close(RS_FileWriteStreamClose, h);
    printf("chunks=%d%d%d close=%d\n", a, n, b, c);
    h = gl_rs_stream_open(RS_FileWriteStreamOpen, "slot-s");
    gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, 10);
    printf("negative=%d\n", gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, -1));
    printf("cancel=%d\n", gl_rs_stream_cancel(RS_FileWriteStreamCancel, h));
    printf("closedTwice=%d\n", gl_rs_stream_close(RS_FileWriteStreamClose, h));
    return 0;
  }
  if (strcmp(sc, "streamempty") == 0) {
    uint64_t h = gl_rs_stream_open(RS_FileWriteStreamOpen, "slot-s");
    int z = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, 0);
    printf("chunk=%d close=%d\n", z, gl_rs_stream_close(RS_FileWriteStreamClose, h));
    return 0;
  }
  if (strcmp(sc, "streamdrop") == 0) {
    uint64_t h = gl_rs_stream_open(RS_FileWriteStreamOpen, "slot-s");
    int a = gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, h, data, BIG);
    int c = gl_rs_stream_close(RS_FileWriteStreamClose, h);
    printf("chunk=%d close=%d\n", a, c);
    return 0;
  }
  if (strcmp(sc, "badargs") == 0) {
    static char longName[5001];
    memset(longName, 'n', 5000);
    int w = 0;
    w += gl_rs_file_write(RS_FileWrite, NULL, data, 10);
    w += gl_rs_file_write(RS_FileWrite, "", data, 10);
    w += gl_rs_file_write(RS_FileWrite, longName, data, 10);
    w += gl_rs_file_write(RS_FileWrite, "slot-a", NULL, 10);
    w += gl_rs_file_write(RS_FileWrite, "slot-a", data, 0);
    w += gl_rs_file_write(RS_FileWrite, "slot-a", data, -1);
    w += gl_rs_file_read(RS_FileRead, NULL, back, 10);
    w += gl_rs_file_read(RS_FileRead, "slot-a", NULL, 10);
    w += gl_rs_file_read(RS_FileRead, "slot-a", back, -5);
    w += gl_rs_file_write_async(RS_FileWriteAsync, "slot-a", data, 0) != 0;
    w += gl_rs_file_write_async(RS_FileWriteAsync, longName, data, 10) != 0;
    w += gl_rs_file_read_async(RS_FileReadAsync, NULL, 0, 10) != 0;
    w += gl_rs_file_read_async(RS_FileReadAsync, "slot-a", 0, 0) != 0;
    w += gl_rs_file_read_async_complete(RS_FileReadAsyncComplete, 1, NULL, 10);
    w += gl_rs_stream_chunk(RS_FileWriteStreamWriteChunk, 12345, data, 10);
    w += gl_rs_stream_close(RS_FileWriteStreamClose, 12345);
    printf("accepted=%d\n", w);
    printf("streamNull=%d\n", gl_rs_stream_open(RS_FileWriteStreamOpen, NULL) == GL_RS_STREAM_INVALID);
    return 0;
  }
  if (strcmp(sc, "info") == 0) {
    int32_t size = -7;
    const char *first = gl_rs_file_name_and_size(RS_GetFileNameAndSize, 0, &size);
    printf("name=%s size=%d\n", first, size);
    for (int i = 1; i < 8; i++) gl_rs_file_name_and_size(RS_GetFileNameAndSize, i, NULL);
    printf("still=%s\n", first);
    size = -7;
    const char *huge = gl_rs_file_name_and_size(RS_GetFileNameAndSize, 99, &size);
    printf("huge=[%s] size=%d\n", huge, size);
    size = -7;
    const char *neg = gl_rs_file_name_and_size(RS_GetFileNameAndSize, -1, &size);
    printf("neg=[%s] size=%d\n", neg, size);
    int32_t change = -7, path = -7;
    const char *c = gl_rs_local_file_change(RS_GetLocalFileChange, 0, &change, &path);
    printf("change=%s %d %d\n", c, change, path);
    uint64_t total64 = 7, avail64 = 7;
    int q = gl_rs_get_quota(RS_GetQuota, &total64, &avail64, 8);
    printf("quota64=%d %llu %llu\n", q, (unsigned long long)total64, (unsigned long long)avail64);
    int32_t total32[2] = {7, 7}, avail32[2] = {7, 7};
    q = gl_rs_get_quota(RS_GetQuota, total32, avail32, 4);
    printf("quota32=%d %d %d untouched=%d\n", q, total32[0], avail32[0],
           total32[1] == 7 && avail32[1] == 7);
    printf("quotaNull=%d\n", gl_rs_get_quota(RS_GetQuota, NULL, NULL, 4));
    return 0;
  }
  return 64;
}
