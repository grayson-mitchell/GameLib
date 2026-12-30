/*
 * gamelib_remotestorage.h -- GameLib-owned (not Valve / Wine code).
 *
 * quick 261230-vn4. The helper half of the ISteamRemoteStorage methods that
 * need more than one scalar frame: whole files, write streams, async reads,
 * returned names and the quota. The shim half is REMOTE_STORAGE_LOCAL_C in
 * meta/gen_vtables.ts; the BD_RS_* limits come from the generated
 * bridge_dispatch.h, so both ends use the same numbers.
 *
 * Every function here is reached through a generated dispatch case that has
 * already refused the call unless the helper was started with `--cloud ready`
 * and the helper is not in identity-only mode. None of them may be reached any
 * other way.
 *
 * The rules that keep a save intact:
 *   - a file arrives in chunks into a per-connection stage and goes to Mac Steam
 *     in ONE call, only when every byte arrived in order; anything else frees
 *     the stage and writes nothing;
 *   - a chunked read serves one snapshot taken with one Steam read;
 *   - a write stream is closed (committed) only when the bytes Steam accepted
 *     equal the bytes the game sent and are more than none; otherwise it is
 *     cancelled;
 *   - a name is passed through unchanged, or the call fails.
 * Logs carry the method, a byte count and a result. Never a file name.
 *
 * Requests and replies (all little-endian):
 *   write / write async  [u32 token][u32 total][u32 offset][u32 nlen][name]
 *                        [u32 clen][bytes] -> [u8 0] more | [u8 1][u8 ok]
 *                        | [u8 1][u64 hCall]
 *   read                 [u32 token][u32 want][u32 offset][u32 nlen][name]
 *                        -> [u32 total][u32 n][n bytes]
 *   read async           [u32 nOffset][u32 cubToRead][u32 nlen][name] -> [u64 hCall]
 *   read async complete  [u64 hCall][u32 want][u32 offset] -> [u32 want][u32 n][bytes]
 *   stream open          [u32 nlen][name] -> [u64 handle]
 *   stream chunk         [u64 handle][u32 n][bytes] -> [u8 ok]
 *   stream close         [u64 handle][u32 expected][u8 poisoned] -> [u8 ok]
 *   stream cancel        [u64 handle] -> [u8 ok]
 *   name and size        [i32 iFile] -> [i32 size][u32 len][name]
 *   local file change    [i32 iFile] -> [i32 change][i32 path][u32 len][name]
 *   quota                (none) -> [u8 ok][u64 total][u64 available]
 *
 * Included by bridge_helper.c after its g_cr, manual-dispatch globals, logts_f
 * and gl_helper_cr_track. Single-threaded, like the rest of the helper.
 */
#ifndef GAMELIB_REMOTESTORAGE_H
#define GAMELIB_REMOTESTORAGE_H

#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define GL_RS_CONNS 16
#define GL_RS_STREAMS 16
#define GL_RS_ASYNC_SLOTS 8
#define GL_RS_STREAM_INVALID UINT64_MAX
#define GL_RS_LOG_LINES 64

static void *gl_rs_sym(const char *name); /* bridge_helper.c, over the loaded dylib */

typedef bool (*gl_rs_FileWrite_t)(void *, const char *, const void *, int32_t);
typedef int32_t (*gl_rs_FileRead_t)(void *, const char *, void *, int32_t);
typedef uint64_t (*gl_rs_FileWriteAsync_t)(void *, const char *, const void *, uint32_t);
typedef uint64_t (*gl_rs_FileReadAsync_t)(void *, const char *, uint32_t, uint32_t);
typedef bool (*gl_rs_FileReadAsyncComplete_t)(void *, uint64_t, void *, uint32_t);
typedef uint64_t (*gl_rs_StreamOpen_t)(void *, const char *);
typedef bool (*gl_rs_StreamChunk_t)(void *, uint64_t, const void *, int32_t);
typedef bool (*gl_rs_StreamEnd_t)(void *, uint64_t);
typedef int32_t (*gl_rs_GetFileSize_t)(void *, const char *);
typedef const char *(*gl_rs_NameAndSize_t)(void *, int32_t, int32_t *);
typedef const char *(*gl_rs_LocalChange_t)(void *, int32_t, int32_t *, int32_t *);
typedef bool (*gl_rs_GetQuota_t)(void *, uint64_t *, uint64_t *);

#define GL_RS_FLAT(type, method) ((type)gl_rs_sym("SteamAPI_ISteamRemoteStorage_" method))

/* A write being assembled, or a read snapshot being served. */
typedef struct {
  uint8_t *data;
  uint32_t total;
  uint32_t have;
  uint32_t token;
  char name[BD_RS_NAME_MAX_BYTES + 1];
} gl_rs_buf;

static gl_rs_buf g_rs_stage[GL_RS_CONNS];
static gl_rs_buf g_rs_snap[GL_RS_CONNS];
static struct {
  uint64_t h;
  uint32_t written;
  int used;
  int poisoned;
} g_rs_stream[GL_RS_STREAMS];
/* Finished async reads, waiting for the game's FileReadAsyncComplete. */
static struct {
  uint64_t h;
  uint8_t *data;
  uint32_t len;
  uint32_t age;
} g_rs_async[GL_RS_ASYNC_SLOTS];
static uint32_t g_rs_async_clock;
static void *g_rs_self;
static int g_rs_conn = 0; /* the connection being served (gl_conn_service) */
static uint32_t g_rs_log_lines;

static void gl_rs_log(const char *method, uint32_t bytes, int result) {
  if (g_rs_log_lines >= GL_RS_LOG_LINES) return;
  g_rs_log_lines++;
  logts_f("RS", "method=%s bytes=%u result=%d", method, bytes, result);
}

static void gl_rs_free(gl_rs_buf *b) {
  free(b->data);
  memset(b, 0, sizeof *b);
}

/* A closed connection can never finish its write or its read. */
static void gl_rs_conn_closed(int conn) {
  if (conn < 0 || conn >= GL_RS_CONNS) return;
  gl_rs_free(&g_rs_stage[conn]);
  gl_rs_free(&g_rs_snap[conn]);
}

/* ---- request parsing ---- */

typedef struct {
  const uint8_t *p;
  uint32_t len;
  uint32_t off;
  int bad;
} gl_rs_rd;

static const uint8_t *gl_rs_take(gl_rs_rd *r, uint32_t n) {
  if (r->bad || n > r->len - r->off) {
    r->bad = 1;
    return NULL;
  }
  const uint8_t *at = r->p + r->off;
  r->off += n;
  return at;
}

static uint32_t gl_rs_u32(gl_rs_rd *r) {
  uint32_t v = 0;
  const uint8_t *at = gl_rs_take(r, 4);
  if (at) memcpy(&v, at, 4);
  return v;
}

static uint64_t gl_rs_u64(gl_rs_rd *r) {
  uint64_t v = 0;
  const uint8_t *at = gl_rs_take(r, 8);
  if (at) memcpy(&v, at, 8);
  return v;
}

/* [u32 len][name]. 0 and `out` terminated only for 1..BD_RS_NAME_MAX_BYTES bytes
 * with no NUL inside; -1 otherwise. A name is never shortened. */
static int gl_rs_name(gl_rs_rd *r, char *out) {
  uint32_t n = gl_rs_u32(r);
  if (r->bad || n == 0 || n > BD_RS_NAME_MAX_BYTES) return -1;
  const uint8_t *at = gl_rs_take(r, n);
  if (!at || memchr(at, 0, n) != NULL) return -1;
  memcpy(out, at, n);
  out[n] = '\0';
  return 0;
}

static int gl_rs_reply(uint8_t *resp, uint32_t respCap, uint32_t *respLen,
                       const void *bytes, uint32_t n) {
  if (n > respCap) return -1;
  memcpy(resp, bytes, n);
  *respLen = n;
  return 0;
}

/* ---- whole-file writes ---- */

/* Takes one chunk into this connection's stage. 0: more to come. 1: every byte
 * is staged. -1: refused, and the stage is freed. */
static int gl_rs_stage_chunk(const uint8_t *args, uint32_t argLen) {
  gl_rs_rd r = {args, argLen, 0, 0};
  gl_rs_buf *st = &g_rs_stage[g_rs_conn];
  static char name[BD_RS_NAME_MAX_BYTES + 1];
  uint32_t token = gl_rs_u32(&r);
  uint32_t total = gl_rs_u32(&r);
  uint32_t offset = gl_rs_u32(&r);
  if (gl_rs_name(&r, name) != 0) goto refuse;
  uint32_t n = gl_rs_u32(&r);
  const uint8_t *bytes = gl_rs_take(&r, n);
  if (r.bad || r.off != argLen || n == 0 || n > BD_RS_CHUNK_BYTES || total == 0 ||
      total > BD_RS_MAX_FILE_BYTES || offset > total || n > total - offset)
    goto refuse;
  if (offset == 0) {
    gl_rs_free(st);
    st->data = (uint8_t *)malloc(total);
    if (!st->data) goto refuse;
    st->total = total;
    st->token = token;
    memcpy(st->name, name, strlen(name) + 1);
  } else if (!st->data || st->token != token || st->total != total ||
             st->have != offset || strcmp(st->name, name) != 0) {
    goto refuse;
  }
  memcpy(st->data + offset, bytes, n);
  st->have = offset + n;
  return st->have == st->total ? 1 : 0;
refuse:
  gl_rs_free(st);
  return -1;
}

int gl_rs_file_write(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                     uint32_t respCap, uint32_t *respLen) {
  gl_rs_FileWrite_t write_fn = GL_RS_FLAT(gl_rs_FileWrite_t, "FileWrite");
  if (!write_fn || respCap < 2) return -1;
  int done = gl_rs_stage_chunk(args, argLen);
  if (done < 0) return -1;
  uint8_t out[2] = {(uint8_t)done, 0};
  if (!done) return gl_rs_reply(resp, respCap, respLen, out, 1);
  gl_rs_buf *st = &g_rs_stage[g_rs_conn];
  uint32_t total = st->total;
  out[1] = write_fn(self, st->name, st->data, (int32_t)total) ? 1 : 0;
  gl_rs_free(st);
  gl_rs_log("FileWrite", total, out[1]);
  return gl_rs_reply(resp, respCap, respLen, out, 2);
}

/* ---- async ---- */

/* A call result must have room from the moment its call is made: a lost one
 * leaves the game waiting for ever. */
static int gl_rs_async_room(void) {
  return g_manual_dispatch && g_md_get_api_call_result != NULL &&
         gl_cr_inflight(&g_cr) < GL_CR_RING_SLOTS;
}

int gl_rs_file_write_async(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                           uint32_t respCap, uint32_t *respLen) {
  gl_rs_FileWriteAsync_t write_fn = GL_RS_FLAT(gl_rs_FileWriteAsync_t, "FileWriteAsync");
  if (!write_fn || respCap < 9) return -1;
  int done = gl_rs_stage_chunk(args, argLen);
  if (done < 0) return -1;
  uint8_t out[9] = {(uint8_t)done};
  if (!done) return gl_rs_reply(resp, respCap, respLen, out, 1);
  gl_rs_buf *st = &g_rs_stage[g_rs_conn];
  uint32_t total = st->total;
  uint64_t h = gl_rs_async_room() ? write_fn(self, st->name, st->data, total) : 0;
  gl_rs_free(st);
  if (h != 0) gl_helper_cr_track(h, GL_CR_ID_FILE_WRITE_ASYNC);
  gl_rs_log("FileWriteAsync", total, h != 0);
  memcpy(out + 1, &h, 8);
  return gl_rs_reply(resp, respCap, respLen, out, 9);
}

int gl_rs_file_read_async(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                          uint32_t respCap, uint32_t *respLen) {
  gl_rs_FileReadAsync_t read_fn = GL_RS_FLAT(gl_rs_FileReadAsync_t, "FileReadAsync");
  gl_rs_rd r = {args, argLen, 0, 0};
  static char name[BD_RS_NAME_MAX_BYTES + 1];
  uint32_t offset = gl_rs_u32(&r);
  uint32_t n = gl_rs_u32(&r);
  if (!read_fn || gl_rs_name(&r, name) != 0 || r.off != argLen || n == 0 ||
      n > BD_RS_MAX_FILE_BYTES || respCap < 8)
    return -1;
  g_rs_self = self;
  uint64_t h = gl_rs_async_room() ? read_fn(self, name, offset, n) : 0;
  if (h != 0) gl_helper_cr_track(h, GL_CR_ID_FILE_READ_ASYNC);
  gl_rs_log("FileReadAsync", n, h != 0);
  return gl_rs_reply(resp, respCap, respLen, &h, 8);
}

/* Called by the manual-dispatch pump with a successful Mac
 * RemoteStorageFileReadAsyncComplete_t {u64 h, i32 eResult, u32 offset,
 * u32 cubRead} BEFORE the callback is freed, which is when Steam still holds the
 * bytes. Takes them into a snapshot for the game's FileReadAsyncComplete.
 * Returns -1 when the bytes could not be taken: the result is then delivered as
 * failed. */
static int gl_rs_on_read_complete(uint64_t h, const uint8_t *mac, uint32_t cub) {
  int32_t result = 0;
  uint32_t got = 0;
  if (cub != 20) return -1;
  memcpy(&result, mac + 8, 4);
  memcpy(&got, mac + 16, 4);
  if (result != 1 || got == 0) return 0; /* nothing to fetch */
  gl_rs_FileReadAsyncComplete_t done_fn =
      GL_RS_FLAT(gl_rs_FileReadAsyncComplete_t, "FileReadAsyncComplete");
  if (!done_fn || !g_rs_self || got > BD_RS_MAX_FILE_BYTES) return -1;
  uint8_t *data = (uint8_t *)calloc(got, 1);
  if (!data) return -1;
  if (!done_fn(g_rs_self, h, data, got)) {
    free(data);
    gl_rs_log("FileReadAsyncComplete", got, 0);
    return -1;
  }
  int slot = 0;
  for (int i = 0; i < GL_RS_ASYNC_SLOTS; i++) {
    if (!g_rs_async[i].data) {
      slot = i;
      break;
    }
    if (g_rs_async[i].age < g_rs_async[slot].age) slot = i;
  }
  free(g_rs_async[slot].data);
  g_rs_async[slot].h = h;
  g_rs_async[slot].data = data;
  g_rs_async[slot].len = got;
  g_rs_async[slot].age = ++g_rs_async_clock;
  gl_rs_log("FileReadAsyncComplete", got, 1);
  return 0;
}

/* [u32 total][u32 n][n bytes] from `data`. */
static int gl_rs_chunk_reply(const uint8_t *data, uint32_t total, uint32_t offset,
                             uint8_t *resp, uint32_t respCap, uint32_t *respLen) {
  uint32_t n = total - offset > BD_RS_CHUNK_BYTES ? BD_RS_CHUNK_BYTES : total - offset;
  if (respCap < 8 + n) return -1;
  memcpy(resp, &total, 4);
  memcpy(resp + 4, &n, 4);
  if (n > 0) memcpy(resp + 8, data + offset, n);
  *respLen = 8 + n;
  return 0;
}

int gl_rs_file_read_async_complete(void *self, const uint8_t *args, uint32_t argLen,
                                   uint8_t *resp, uint32_t respCap, uint32_t *respLen) {
  (void)self;
  gl_rs_rd r = {args, argLen, 0, 0};
  uint64_t h = gl_rs_u64(&r);
  uint32_t want = gl_rs_u32(&r);
  uint32_t offset = gl_rs_u32(&r);
  if (r.bad || r.off != argLen || h == 0) return -1;
  for (int i = 0; i < GL_RS_ASYNC_SLOTS; i++) {
    if (!g_rs_async[i].data || g_rs_async[i].h != h) continue;
    if (want == 0 || want > g_rs_async[i].len || offset >= want) return -1;
    int rc = gl_rs_chunk_reply(g_rs_async[i].data, want, offset, resp, respCap, respLen);
    if (rc == 0 && want - offset <= BD_RS_CHUNK_BYTES) {
      free(g_rs_async[i].data);
      memset(&g_rs_async[i], 0, sizeof g_rs_async[i]);
    }
    return rc;
  }
  return -1;
}

/* ---- synchronous read ---- */

int gl_rs_file_read(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                    uint32_t respCap, uint32_t *respLen) {
  gl_rs_FileRead_t read_fn = GL_RS_FLAT(gl_rs_FileRead_t, "FileRead");
  gl_rs_GetFileSize_t size_fn = GL_RS_FLAT(gl_rs_GetFileSize_t, "GetFileSize");
  gl_rs_rd r = {args, argLen, 0, 0};
  gl_rs_buf *snap = &g_rs_snap[g_rs_conn];
  static char name[BD_RS_NAME_MAX_BYTES + 1];
  uint32_t token = gl_rs_u32(&r);
  uint32_t want = gl_rs_u32(&r);
  uint32_t offset = gl_rs_u32(&r);
  if (!read_fn || !size_fn || gl_rs_name(&r, name) != 0 || r.off != argLen || want == 0 ||
      want > INT32_MAX)
    goto refuse;
  if (offset == 0) {
    /* One Steam read for the whole call: chunks are served from it. */
    gl_rs_free(snap);
    uint32_t cap = want;
    if (cap > BD_RS_MAX_FILE_BYTES) {
      int32_t size = size_fn(self, name);
      if (size < 0 || (uint32_t)size > BD_RS_MAX_FILE_BYTES) goto refuse;
      cap = BD_RS_MAX_FILE_BYTES;
    }
    snap->data = (uint8_t *)calloc(cap, 1);
    if (!snap->data) goto refuse;
    int32_t got = read_fn(self, name, snap->data, (int32_t)cap);
    if (got < 0 || (uint32_t)got > cap) goto refuse;
    snap->total = (uint32_t)got;
    snap->token = token;
    memcpy(snap->name, name, strlen(name) + 1);
    gl_rs_log("FileRead", snap->total, 1);
  } else if (!snap->data || snap->token != token || offset >= snap->total ||
             strcmp(snap->name, name) != 0) {
    goto refuse;
  }
  uint32_t total = snap->total;
  int rc = gl_rs_chunk_reply(snap->data, total, offset, resp, respCap, respLen);
  if (rc != 0 || total - offset <= BD_RS_CHUNK_BYTES) gl_rs_free(snap);
  return rc;
refuse:
  gl_rs_free(snap);
  return -1;
}

/* ---- write streams ---- */

static int gl_rs_stream_find(uint64_t h) {
  for (int i = 0; i < GL_RS_STREAMS; i++)
    if (g_rs_stream[i].used && g_rs_stream[i].h == h) return i;
  return -1;
}

int gl_rs_stream_open(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                      uint32_t respCap, uint32_t *respLen) {
  gl_rs_StreamOpen_t open_fn = GL_RS_FLAT(gl_rs_StreamOpen_t, "FileWriteStreamOpen");
  gl_rs_StreamEnd_t cancel_fn = GL_RS_FLAT(gl_rs_StreamEnd_t, "FileWriteStreamCancel");
  gl_rs_rd r = {args, argLen, 0, 0};
  static char name[BD_RS_NAME_MAX_BYTES + 1];
  uint64_t h = GL_RS_STREAM_INVALID;
  if (!open_fn || !cancel_fn || respCap < 8) return -1;
  int i = 0;
  while (i < GL_RS_STREAMS && g_rs_stream[i].used) i++;
  if (gl_rs_name(&r, name) == 0 && r.off == argLen && i < GL_RS_STREAMS) {
    h = open_fn(self, name);
    if (h != GL_RS_STREAM_INVALID && h != 0) {
      g_rs_stream[i].h = h;
      g_rs_stream[i].written = 0;
      g_rs_stream[i].used = 1;
      g_rs_stream[i].poisoned = 0;
    }
  }
  gl_rs_log("FileWriteStreamOpen", 0, h != GL_RS_STREAM_INVALID && h != 0);
  return gl_rs_reply(resp, respCap, respLen, &h, 8);
}

int gl_rs_stream_chunk(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                       uint32_t respCap, uint32_t *respLen) {
  gl_rs_StreamChunk_t chunk_fn = GL_RS_FLAT(gl_rs_StreamChunk_t, "FileWriteStreamWriteChunk");
  gl_rs_rd r = {args, argLen, 0, 0};
  uint64_t h = gl_rs_u64(&r);
  uint32_t n = gl_rs_u32(&r);
  const uint8_t *bytes = gl_rs_take(&r, n);
  int i = gl_rs_stream_find(h);
  if (!chunk_fn || respCap < 1 || i < 0) return -1;
  uint8_t ok = 0;
  if (!g_rs_stream[i].poisoned && !r.bad && r.off == argLen && n > 0 &&
      n <= BD_RS_MAX_FILE_BYTES - g_rs_stream[i].written)
    ok = chunk_fn(self, h, bytes, (int32_t)n) ? 1 : 0;
  if (ok)
    g_rs_stream[i].written += n;
  else
    g_rs_stream[i].poisoned = 1;
  gl_rs_log("FileWriteStreamWriteChunk", n, ok);
  return gl_rs_reply(resp, respCap, respLen, &ok, 1);
}

int gl_rs_stream_close(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                       uint32_t respCap, uint32_t *respLen) {
  gl_rs_StreamEnd_t close_fn = GL_RS_FLAT(gl_rs_StreamEnd_t, "FileWriteStreamClose");
  gl_rs_StreamEnd_t cancel_fn = GL_RS_FLAT(gl_rs_StreamEnd_t, "FileWriteStreamCancel");
  gl_rs_rd r = {args, argLen, 0, 0};
  uint64_t h = gl_rs_u64(&r);
  uint32_t expected = gl_rs_u32(&r);
  const uint8_t *poisoned = gl_rs_take(&r, 1);
  int i = gl_rs_stream_find(h);
  if (!close_fn || !cancel_fn || respCap < 1 || i < 0) return -1;
  uint8_t ok = 0;
  int complete = !r.bad && r.off == argLen && poisoned != NULL && *poisoned == 0 &&
                 !g_rs_stream[i].poisoned && g_rs_stream[i].written == expected &&
                 expected > 0; /* closing an empty stream would write a zero-length file */
  uint32_t written = g_rs_stream[i].written;
  if (complete)
    ok = close_fn(self, h) ? 1 : 0;
  else
    (void)cancel_fn(self, h); /* a partial file is never committed */
  g_rs_stream[i].used = 0;
  gl_rs_log(complete ? "FileWriteStreamClose" : "FileWriteStreamCancel", written, ok);
  return gl_rs_reply(resp, respCap, respLen, &ok, 1);
}

int gl_rs_stream_cancel(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                        uint32_t respCap, uint32_t *respLen) {
  gl_rs_StreamEnd_t cancel_fn = GL_RS_FLAT(gl_rs_StreamEnd_t, "FileWriteStreamCancel");
  gl_rs_rd r = {args, argLen, 0, 0};
  uint64_t h = gl_rs_u64(&r);
  int i = gl_rs_stream_find(h);
  if (!cancel_fn || respCap < 1 || r.bad || r.off != argLen || i < 0) return -1;
  uint8_t ok = cancel_fn(self, h) ? 1 : 0;
  g_rs_stream[i].used = 0;
  gl_rs_log("FileWriteStreamCancel", g_rs_stream[i].written, ok);
  return gl_rs_reply(resp, respCap, respLen, &ok, 1);
}

/* ---- names and quota ---- */

/* `fixed` bytes are already in `resp`; appends [u32 len][name]. A NULL name is
 * an empty one; a name over the cap fails the call. */
static int gl_rs_append_name(const char *name, uint32_t fixed, uint8_t *resp,
                             uint32_t respCap, uint32_t *respLen) {
  size_t len = name ? strnlen(name, BD_RS_NAME_MAX_BYTES + 1) : 0;
  if (len > BD_RS_NAME_MAX_BYTES || (size_t)respCap < (size_t)fixed + 4 + len) return -1;
  uint32_t n = (uint32_t)len;
  memcpy(resp + fixed, &n, 4);
  if (n > 0) memcpy(resp + fixed + 4, name, n);
  *respLen = fixed + 4 + n;
  return 0;
}

int gl_rs_file_name_and_size(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                             uint32_t respCap, uint32_t *respLen) {
  gl_rs_NameAndSize_t name_fn = GL_RS_FLAT(gl_rs_NameAndSize_t, "GetFileNameAndSize");
  gl_rs_rd r = {args, argLen, 0, 0};
  int32_t index = (int32_t)gl_rs_u32(&r);
  if (!name_fn || r.bad || r.off != argLen || index < 0 || respCap < 4) return -1;
  int32_t size = 0;
  const char *name = name_fn(self, index, &size);
  memcpy(resp, &size, 4);
  return gl_rs_append_name(name, 4, resp, respCap, respLen);
}

int gl_rs_local_file_change(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                            uint32_t respCap, uint32_t *respLen) {
  gl_rs_LocalChange_t change_fn = GL_RS_FLAT(gl_rs_LocalChange_t, "GetLocalFileChange");
  gl_rs_rd r = {args, argLen, 0, 0};
  int32_t index = (int32_t)gl_rs_u32(&r);
  if (!change_fn || r.bad || r.off != argLen || index < 0 || respCap < 8) return -1;
  int32_t change = 0, path = 0;
  const char *name = change_fn(self, index, &change, &path);
  memcpy(resp, &change, 4);
  memcpy(resp + 4, &path, 4);
  return gl_rs_append_name(name, 8, resp, respCap, respLen);
}

/* Version 016 takes uint64 counters; the shim narrows them for older games. */
int gl_rs_get_quota(void *self, const uint8_t *args, uint32_t argLen, uint8_t *resp,
                    uint32_t respCap, uint32_t *respLen) {
  (void)args;
  gl_rs_GetQuota_t quota_fn = GL_RS_FLAT(gl_rs_GetQuota_t, "GetQuota");
  if (!quota_fn || argLen != 0 || respCap < 17) return -1;
  uint64_t total = 0, available = 0;
  uint8_t out[17];
  out[0] = quota_fn(self, &total, &available) ? 1 : 0;
  memcpy(out + 1, &total, 8);
  memcpy(out + 9, &available, 8);
  return gl_rs_reply(resp, respCap, respLen, out, 17);
}

#endif /* GAMELIB_REMOTESTORAGE_H */
