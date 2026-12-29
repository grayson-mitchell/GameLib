/*
 * Game half of the Workshop query round trip (see ugcQueryRoundTrip.test.ts):
 * the generated vt_STEAMUGC_* wire methods and the generated callback registry,
 * talking straight to the generated helper dispatch in ugc_query_helper.c. The
 * structs below are what a Windows game passes (natural, pack(8) alignment).
 */
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "ugc_query_harness.h"

#define THISCALL
static uint32_t h_now = 1000;
#define GL_CB_LOCK() ((void)0)
#define GL_CB_UNLOCK() ((void)0)
#define GL_CB_THREAD_ID() 1u
#define GL_CB_YIELD() ((void)0)
static uint32_t gl_cb_now_ms(void) { return h_now; }
static int gl_cb_transport_drain(uint8_t *b, uint32_t c, uint32_t *l) { (void)b; (void)c; (void)l; return 0; }
static int gl_cb_transport_drain_cr(uint8_t *b, uint32_t c, uint32_t *l) { return helper_drain_cr(b, c, l); }
static int gl_cb_transport_drain_mms(uint8_t *b, uint32_t c, uint32_t *l) { (void)b; (void)c; (void)l; return 0; }
static int gl_mms_transport(uint16_t s, const uint8_t *q, uint32_t ql, uint8_t *r, uint32_t c, uint32_t *l) {
  (void)s; (void)q; (void)ql; (void)r; (void)c; (void)l;
  return 0;
}
static void gl_cb_report_dispatch(int32_t id, uint32_t n, uint32_t held) { (void)id; (void)n; (void)held; }
static void gl_cb_report_register(int32_t id, uint32_t path) { (void)id; (void)path; }
#include "gl_ugc_registry.h"

static int g_bridge_lock, g_locked, g_transport_down;
#define AcquireSRWLockExclusive(p) ((void)(p), g_locked++)
#define ReleaseSRWLockExclusive(p) ((void)(p), g_locked--)
static int bridge_transact_locked(uint16_t o, uint16_t s, const uint8_t *q, uint32_t ql, uint8_t *r, uint32_t c, uint32_t *l) {
  return g_transport_down ? 0 : helper_transact(o, s, q, ql, r, c, l);
}
#define bridge_transact bridge_transact_locked
#include "gl_ugc_shim.h"

#define V16(m) vt_STEAMUGC_INTERFACE_VERSION016_##m
#define V17(m) vt_STEAMUGC_INTERFACE_VERSION017_##m
#define V20(m) vt_STEAMUGC_INTERFACE_VERSION020_##m
/* A game reads a C++ bool from the low byte; the rest of the register is undefined. */
#define GAME_BOOL(r) (((r) & 0xff) != 0)

#define DETAILS_FIELDS                                                       \
  uint64_t fileId;                                                           \
  uint32_t eResult, eFileType, creator, consumer;                            \
  char title[129], desc[8000];                                               \
  uint64_t owner;                                                            \
  uint32_t created, updated, added, visibility;                              \
  bool banned, accepted, tagsTruncated;                                      \
  char tags[1025];                                                           \
  uint64_t hFile, hPreview;                                                  \
  char fileName[260];                                                        \
  int32_t fileSize, previewSize;                                             \
  char url[256];                                                             \
  uint32_t up, down;                                                         \
  float score;                                                               \
  uint32_t numChildren;
typedef struct { DETAILS_FIELDS } win_details_128x;
typedef struct { DETAILS_FIELDS uint64_t totalSize; } win_details_160;
typedef struct {
  uint64_t handle;
  uint32_t eResult, returned, total;
  bool cached;
  char cursor[256];
} win_completed;
typedef struct { const char **strs; int32_t n; } win_strings;

static int g_failed;
#define CASE(name, c)                                                        \
  do {                                                                       \
    int ok_ = (c);                                                           \
    if (!ok_) g_failed = 1;                                                  \
    printf("%s %s\n", ok_ ? "PASS" : "FAIL", name);                          \
  } while (0)

#define DETAILS_OK(d)                                                        \
  ((d).fileId == 0x1122334455667788ull && (d).eResult == 1 && (d).eFileType == 2 && \
   (d).creator == 2706020 && (d).consumer == 2706021 && !strcmp((d).title, "Crane pack") && \
   !strcmp((d).desc, "Tall cranes") && (d).owner == 76561197960287930ull &&  \
   (d).created == 11 && (d).updated == 12 && (d).added == 13 && (d).visibility == 0 && \
   !(d).banned && (d).accepted && !(d).tagsTruncated && !strcmp((d).tags, "crane,port") && \
   (d).hFile == 0xAABBCCDDEEFF0011ull && (d).hPreview == 0x99ull &&          \
   !strcmp((d).fileName, "crane.bin") && (d).fileSize == 4242 && (d).previewSize == 17 && \
   !strcmp((d).url, "https://example.invalid/w") && (d).up == 100 && (d).down == 7 && \
   (d).score == 0.75f && (d).numChildren == 5)

static int guard_intact(const uint8_t *g, size_t n) {
  for (size_t i = 0; i < n; i++)
    if (g[i] != 0xEE) return 0;
  return 1;
}

int main(void) {
  helper_init();

  uint64_t q = V20(CreateQueryUserUGCRequest)(NULL, 1, 2, 3, 4, 5, 6, 7);
  int args = g_fake.selfOk;
  for (uint32_t i = 0; i < 7; i++) args &= g_fake.u[i] == i + 1;
  CASE("create_user_query", q == FAKE_QUERY && args);
  CASE("create_all_by_page", V20(CreateQueryAllUGCRequest)(NULL, 0, 0, 1, 1, 6) == FAKE_QUERY + 1 && g_fake.u[0] == 6);
  CASE("create_all_by_cursor", V20(CreateQueryAllUGCRequest_2)(NULL, 0, 0, 1, 1, "*") == FAKE_QUERY + 2 && !strcmp(g_fake.str, "*"));
  uint64_t ids[3] = {7, 0x100000001ull, 9};
  CASE("create_details_ids", V20(CreateQueryUGCDetailsRequest)(NULL, ids, 3) == FAKE_QUERY + 3 &&
                                 g_fake.n == 3 && !memcmp(g_fake.ids, ids, sizeof ids));
  CASE("create_details_null_refused", V20(CreateQueryUGCDetailsRequest)(NULL, NULL, 3) == 0);

  CASE("set_trend_days", GAME_BOOL(V20(SetRankedByTrendDays)(NULL, q, 30)) && g_fake.handle == q && g_fake.u[0] == 30);
  const char *tags[2] = {"crane", "port"};
  win_strings group = {tags, 2};
  CASE("tag_group", GAME_BOOL(V20(AddRequiredTagGroup)(NULL, q, &group)) && g_fake.n == 2 && !strcmp(g_fake.str, "crane|port|"));
  tags[1] = NULL;
  CASE("tag_group_null_refused", !GAME_BOOL(V20(AddRequiredTagGroup)(NULL, q, NULL)) && !GAME_BOOL(V20(AddRequiredTagGroup)(NULL, q, &group)));
  static char big[5000];
  memset(big, 'x', sizeof big - 1);
  tags[1] = big;
  CASE("tag_group_oversize_refused", !GAME_BOOL(V20(AddRequiredTagGroup)(NULL, q, &group)));

  /* Send, wait, read the completed struct the way a polling game does. */
  uint8_t io = 9;
  win_completed done;
  uint64_t call = V20(SendQueryUGCRequest)(NULL, q);
  CASE("send_forwards_handle", call == FAKE_CALL && g_fake.handle == q);
  CASE("send_pending", !gl_md_is_api_call_completed(call, &io));
  int queued = helper_complete(0);
  h_now += 100;
  CASE("send_completes", queued && gl_md_is_api_call_completed(call, &io) && io == 0);
  memset(&done, 0xEE, sizeof done);
  CASE("completed_struct", sizeof done == 280 &&
                               gl_md_get_api_call_result(call, &done, sizeof done, 3401, &io) && io == 0 &&
                               done.handle == FAKE_QUERY && done.eResult == 1 && done.returned == 9 &&
                               done.total == 321 && done.cached && !strcmp(done.cursor, "next-page"));
  call = V20(SendQueryUGCRequest)(NULL, q);
  queued = helper_complete(1);
  h_now += 100;
  CASE("send_io_failure", queued && gl_md_is_api_call_completed(call, &io) && io == 1 &&
                              gl_md_get_api_call_result(call, &done, sizeof done, 3401, &io));

  /* Results, both struct generations, with nothing written past the end. */
  struct { win_details_160 d; uint8_t guard[64]; } r20;
  memset(&r20, 0xEE, sizeof r20);
  CASE("details_020", GAME_BOOL(V20(GetQueryUGCResult)(NULL, q, 3, &r20.d)) && DETAILS_OK(r20.d) &&
                          r20.d.totalSize == 5000000000ull && guard_intact(r20.guard, 64));
  struct { win_details_128x d; uint8_t guard[64]; } r16;
  memset(&r16, 0xEE, sizeof r16);
  CASE("details_016", GAME_BOOL(V16(GetQueryUGCResult)(NULL, q, 3, &r16.d)) && DETAILS_OK(r16.d) && guard_intact(r16.guard, 64));
  memset(&r16, 0xEE, sizeof r16);
  CASE("details_017", GAME_BOOL(V17(GetQueryUGCResult)(NULL, q, 3, &r16.d)) && DETAILS_OK(r16.d) && guard_intact(r16.guard, 64));
  memset(&r20, 0xEE, sizeof r20);
  CASE("details_false_untouched", !GAME_BOOL(V20(GetQueryUGCResult)(NULL, q, 4, &r20.d)) &&
                                      guard_intact((uint8_t *)&r20, sizeof r20));

  char text[32];
  CASE("num_tags", V20(GetQueryUGCNumTags)(NULL, q, 3) == 5);
  CASE("tag_text", GAME_BOOL(V20(GetQueryUGCTag)(NULL, q, 0, 4, text, sizeof text)) && !strcmp(text, "tag-number-4"));
  memset(text, 0x7E, sizeof text);
  CASE("tag_text_short_buffer", GAME_BOOL(V20(GetQueryUGCTag)(NULL, q, 0, 4, text, 5)) && !strcmp(text, "tag-") && text[5] == 0x7E);
  static char meta[6000];
  CASE("metadata_5000", GAME_BOOL(V20(GetQueryUGCMetadata)(NULL, q, 0, meta, sizeof meta)) && strlen(meta) == 4999);
  uint64_t kids[4] = {0, 0, 0, 0xEEEEull};
  CASE("children_count_is_elements", GAME_BOOL(V20(GetQueryUGCChildren)(NULL, q, 0, kids, 3)) && g_fake.n == 3 &&
                                         kids[2] == 0x100000002ull && kids[3] == 0xEEEEull);
  uint32_t desc[3] = {0, 0, 77};
  CASE("content_descriptors", V20(GetQueryUGCContentDescriptors)(NULL, q, 0, desc, 2) == 2 && g_fake.n == 2 &&
                                  desc[0] == 1 && desc[1] == 5 && desc[2] == 77);
  uint64_t stat = 0;
  CASE("statistic_u64", GAME_BOOL(V20(GetQueryUGCStatistic)(NULL, q, 0, 6, &stat)) && stat == 0x700000006ull);
  char url[64], file[64];
  uint32_t type = 9;
  CASE("additional_preview", GAME_BOOL(V20(GetQueryUGCAdditionalPreview)(NULL, q, 0, 0, url, sizeof url, file, sizeof file, &type)) &&
                                 !strcmp(url, "https://example.invalid/p") && !strcmp(file, "shot.png") && type == 1);
  CASE("additional_preview_null_name", GAME_BOOL(V20(GetQueryUGCAdditionalPreview)(NULL, q, 0, 0, url, sizeof url, NULL, 0, &type)) &&
                                           !strcmp(url, "https://example.invalid/p"));
  char key[16], val[16];
  CASE("key_value_tag", GAME_BOOL(V20(GetQueryUGCKeyValueTag)(NULL, q, 0, 0, key, sizeof key, val, sizeof val)) &&
                            !strcmp(key, "map") && !strcmp(val, "harbour"));
  CASE("release", GAME_BOOL(V20(ReleaseQueryUGCRequest)(NULL, q)) && g_fake.released == q);

  /* Every way the send can be refused still completes, as a failure. */
  int down;
  for (down = 0; down < 3; down++) {
    static const char *const NAMES[3] = {"send_refused_completes", "send_transport_down_completes",
                                         "send_identity_only_completes"};
    g_fake.refuseSend = down == 0;
    g_transport_down = down == 1;
    helper_identity_only(down == 2);
    call = V20(SendQueryUGCRequest)(NULL, q);
    CASE(NAMES[down], call != 0 && call != FAKE_CALL && gl_md_is_api_call_completed(call, &io) &&
                          gl_md_get_api_call_result(call, &done, sizeof done, 3401, &io) && done.eResult == 2 &&
                          done.returned == 0);
  }
  memset(text, 0x7E, sizeof text);
  CASE("refused_text_is_empty", !GAME_BOOL(V20(GetQueryUGCTag)(NULL, q, 0, 4, text, sizeof text)) && text[0] == 0);
  /* A symbol the pinned library lacks is a plain failure. */
  helper_identity_only(0);
  CASE("missing_symbol_fails", !GAME_BOOL(V20(SetLanguage)(NULL, q, "english")));
  CASE("lock_balanced", g_locked == 0);
  return g_failed;
}
