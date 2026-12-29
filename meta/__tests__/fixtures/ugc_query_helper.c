/*
 * Helper half of the Workshop query round trip (see ugcQueryRoundTrip.test.ts).
 * The generated dispatch header and the real gamelib_callresult.h are compiled
 * against a fake libsteam_api whose functions have the Mac flat signatures and
 * whose structs have the Mac pack(4) layout, written out independently of
 * CALLBACK_LAYOUTS.
 */
#include <dlfcn.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static void *fake_dlsym(void *handle, const char *name);
#define dlsym fake_dlsym
#include "gl_ugc_dispatch.h"
#undef dlsym
#include "ugc_query_harness.h"

static void logts(const char *cat, const char *msg) { (void)cat; (void)msg; }
void gl_net_evidence(int game, int kind, int iface, int32_t cb, uint32_t n, int path) {
  (void)game; (void)kind; (void)iface; (void)cb; (void)n; (void)path;
}

static gl_cr_state g_cr;
int gl_helper_cr_track(uint64_t hCall, int32_t iCallback) {
  return gl_cr_track(&g_cr, hCall, iCallback);
}

#pragma pack(push, 4)
typedef struct {
  uint64_t fileId;
  uint32_t eResult, eFileType, creator, consumer;
  char title[129], desc[8000];
  uint64_t owner;
  uint32_t created, updated, added, visibility;
  bool banned, accepted, tagsTruncated;
  char tags[1025];
  uint64_t hFile, hPreview;
  char fileName[260];
  int32_t fileSize, previewSize;
  char url[256];
  uint32_t up, down;
  float score;
  uint32_t numChildren;
  uint64_t totalSize;
  uint64_t futureField; /* a later SDK appended something */
} mac_details;
typedef struct {
  uint64_t handle;
  uint32_t eResult, returned, total;
  bool cached;
  char cursor[256];
} mac_completed;
typedef struct {
  const char **strs;
  int32_t n;
} mac_strings;
#pragma pack(pop)

fake_state g_fake;
static int g_self;
static void *f_accessor(void) { return &g_self; }

static uint64_t f_create_user(void *s, uint32_t a, int l, int m, int o, uint32_t cr, uint32_t co, uint32_t page) {
  g_fake.selfOk = s == &g_self;
  uint32_t v[7] = {a, (uint32_t)l, (uint32_t)m, (uint32_t)o, cr, co, page};
  memcpy(g_fake.u, v, sizeof v);
  return FAKE_QUERY;
}
static uint64_t f_create_page(void *s, int q, int m, uint32_t cr, uint32_t co, uint32_t page) {
  (void)s; (void)q; (void)m; (void)cr; (void)co;
  g_fake.u[0] = page;
  return FAKE_QUERY + 1;
}
static uint64_t f_create_cursor(void *s, int q, int m, uint32_t cr, uint32_t co, const char *cursor) {
  (void)s; (void)q; (void)m; (void)cr; (void)co;
  snprintf(g_fake.str, sizeof g_fake.str, "%s", cursor ? cursor : "(null)");
  return FAKE_QUERY + 2;
}
static uint64_t f_create_details(void *s, uint64_t *ids, uint32_t n) {
  (void)s;
  g_fake.n = n;
  for (uint32_t i = 0; i < n && i < 8; i++) g_fake.ids[i] = ids[i];
  return FAKE_QUERY + 3;
}
static uint64_t f_send(void *s, uint64_t h) {
  (void)s;
  g_fake.handle = h;
  return g_fake.refuseSend ? 0 : FAKE_CALL;
}
static bool f_result(void *s, uint64_t h, uint32_t i, mac_details *d) {
  (void)s; (void)h;
  if (i != 3) return false;
  memset(d, 0x5A, sizeof *d);
  d->fileId = 0x1122334455667788ull;
  d->eResult = 1; d->eFileType = 2; d->creator = 2706020; d->consumer = 2706021;
  strcpy(d->title, "Crane pack");
  strcpy(d->desc, "Tall cranes");
  d->owner = 76561197960287930ull;
  d->created = 11; d->updated = 12; d->added = 13; d->visibility = 0;
  d->banned = false; d->accepted = true; d->tagsTruncated = false;
  strcpy(d->tags, "crane,port");
  d->hFile = 0xAABBCCDDEEFF0011ull; d->hPreview = 0x99ull;
  strcpy(d->fileName, "crane.bin");
  d->fileSize = 4242; d->previewSize = 17;
  strcpy(d->url, "https://example.invalid/w");
  d->up = 100; d->down = 7; d->score = 0.75f; d->numChildren = 5;
  d->totalSize = 5000000000ull;
  return true;
}
static uint32_t f_num_tags(void *s, uint64_t h, uint32_t i) { (void)s; (void)h; return i + 2; }
static bool f_tag(void *s, uint64_t h, uint32_t i, uint32_t t, char *out, uint32_t cap) {
  (void)s; (void)h; (void)i;
  g_fake.n = cap;
  snprintf(out, cap, "tag-number-%u", t);
  return true;
}
static bool f_metadata(void *s, uint64_t h, uint32_t i, char *out, uint32_t cap) {
  (void)s; (void)h; (void)i;
  if (cap < 5000) return false;
  memset(out, 'm', 4999);
  out[4999] = 0;
  return true;
}
static bool f_children(void *s, uint64_t h, uint32_t i, uint64_t *ids, uint32_t cap) {
  (void)s; (void)h; (void)i;
  g_fake.n = cap;
  for (uint32_t k = 0; k < cap; k++) ids[k] = 0x100000000ull + k;
  return true;
}
static uint32_t f_descriptors(void *s, uint64_t h, uint32_t i, uint32_t *d, uint32_t cap) {
  (void)s; (void)h; (void)i;
  g_fake.n = cap;
  if (cap >= 2) { d[0] = 1; d[1] = 5; }
  return 2;
}
static bool f_statistic(void *s, uint64_t h, uint32_t i, int stat, uint64_t *v) {
  (void)s; (void)h; (void)i;
  *v = 0x700000000ull + (uint32_t)stat;
  return true;
}
static bool f_preview(void *s, uint64_t h, uint32_t i, uint32_t p, char *url, uint32_t ucap,
                      char *file, uint32_t fcap, int *type) {
  (void)s; (void)h; (void)i; (void)p;
  snprintf(url, ucap, "https://example.invalid/p");
  if (fcap) snprintf(file, fcap, "shot.png");
  *type = 1;
  return true;
}
static bool f_kv(void *s, uint64_t h, uint32_t i, uint32_t k, char *key, uint32_t kcap, char *val, uint32_t vcap) {
  (void)s; (void)h; (void)i; (void)k;
  snprintf(key, kcap, "map");
  snprintf(val, vcap, "harbour");
  return true;
}
static bool f_group(void *s, uint64_t h, const mac_strings *g) {
  (void)s; (void)h;
  g_fake.n = (uint32_t)g->n;
  g_fake.str[0] = 0;
  for (int32_t i = 0; i < g->n; i++) {
    strcat(g_fake.str, g->strs[i]);
    strcat(g_fake.str, "|");
  }
  return true;
}
static bool f_u32(void *s, uint64_t h, uint32_t v) {
  (void)s;
  g_fake.handle = h;
  g_fake.u[0] = v;
  return true;
}
static bool f_release(void *s, uint64_t h) { (void)s; g_fake.released = h; return true; }

static void *fake_dlsym(void *handle, const char *name) {
  (void)handle;
  static const struct { const char *name; void *fn; } T[] = {
      {"SteamAPI_SteamUGC_v021", (void *)f_accessor},
      {"SteamAPI_ISteamUGC_CreateQueryUserUGCRequest", (void *)f_create_user},
      {"SteamAPI_ISteamUGC_CreateQueryAllUGCRequestPage", (void *)f_create_page},
      {"SteamAPI_ISteamUGC_CreateQueryAllUGCRequestCursor", (void *)f_create_cursor},
      {"SteamAPI_ISteamUGC_CreateQueryUGCDetailsRequest", (void *)f_create_details},
      {"SteamAPI_ISteamUGC_SendQueryUGCRequest", (void *)f_send},
      {"SteamAPI_ISteamUGC_GetQueryUGCResult", (void *)f_result},
      {"SteamAPI_ISteamUGC_GetQueryUGCNumTags", (void *)f_num_tags},
      {"SteamAPI_ISteamUGC_GetQueryUGCTag", (void *)f_tag},
      {"SteamAPI_ISteamUGC_GetQueryUGCMetadata", (void *)f_metadata},
      {"SteamAPI_ISteamUGC_GetQueryUGCChildren", (void *)f_children},
      {"SteamAPI_ISteamUGC_GetQueryUGCContentDescriptors", (void *)f_descriptors},
      {"SteamAPI_ISteamUGC_GetQueryUGCStatistic", (void *)f_statistic},
      {"SteamAPI_ISteamUGC_GetQueryUGCAdditionalPreview", (void *)f_preview},
      {"SteamAPI_ISteamUGC_GetQueryUGCKeyValueTag", (void *)f_kv},
      {"SteamAPI_ISteamUGC_AddRequiredTagGroup", (void *)f_group},
      {"SteamAPI_ISteamUGC_SetRankedByTrendDays", (void *)f_u32},
      {"SteamAPI_ISteamUGC_ReleaseQueryUGCRequest", (void *)f_release},
  };
  for (size_t i = 0; i < sizeof T / sizeof T[0]; i++)
    if (strcmp(T[i].name, name) == 0) return T[i].fn;
  return NULL;
}

void helper_init(void) { bridge_dispatch_init(&g_self, logts); }
void helper_identity_only(int on) { bridge_dispatch_set_identity_only(on, 480); }

int helper_transact(uint16_t ordinal, uint16_t slot, const uint8_t *req, uint32_t reqLen,
                    uint8_t *resp, uint32_t cap, uint32_t *lenOut) {
  static uint8_t scratch[BRIDGE_DISPATCH_RESP_SCRATCH_BYTES];
  uint32_t n = 0;
  if (bridge_dispatch(ordinal, slot, req, reqLen, scratch, sizeof scratch, &n) != 0) return 0;
  if (n > cap) return 0; /* as bridge_transact: an oversize response is dropped */
  memcpy(resp, scratch, n);
  *lenOut = n;
  return 1;
}

/* What the pump does when 703 names the tracked call. */
int helper_complete(int failed) {
  mac_completed c;
  memset(&c, 0, sizeof c);
  c.handle = FAKE_QUERY; c.eResult = 1; c.returned = 9; c.total = 321; c.cached = true;
  strcpy(c.cursor, "next-page");
  if (sizeof c != gl_cr_mac_size(3401) || sizeof c > GL_CR_MAX_MAC_SIZE) return 0;
  return gl_cr_complete(&g_cr, FAKE_CALL, failed ? NULL : (const uint8_t *)&c,
                        failed ? 0 : (uint32_t)sizeof c, failed);
}
int helper_drain_cr(uint8_t *buf, uint32_t cap, uint32_t *lenOut) {
  *lenOut = gl_cr_pop(&g_cr, buf, cap);
  return *lenOut != 0;
}
