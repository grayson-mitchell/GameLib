/* Shared by the two halves of the Workshop query round-trip harness. */
#ifndef UGC_QUERY_HARNESS_H
#define UGC_QUERY_HARNESS_H
#include <stdint.h>

#define FAKE_QUERY 0x1234567890ABCDEFull
#define FAKE_CALL 0xFEDCBA0987654321ull

typedef struct {
  int selfOk;
  int refuseSend;
  uint64_t handle, released;
  uint32_t u[7];
  uint32_t n;
  uint64_t ids[8];
  char str[256];
} fake_state;
extern fake_state g_fake;

void helper_init(void);
void helper_identity_only(int on);
int helper_transact(uint16_t ordinal, uint16_t slot, const uint8_t *req, uint32_t reqLen,
                    uint8_t *resp, uint32_t cap, uint32_t *lenOut);
int helper_complete(int failed);
int helper_drain_cr(uint8_t *buf, uint32_t cap, uint32_t *lenOut);
#endif
