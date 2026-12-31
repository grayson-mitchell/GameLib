// Spike 099: raw words of IClientRemoteStorage slot N (engine getter 24), for disassembly. Calls no method.
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int c, char **a) {
  char p[1024]; snprintf(p, sizeof p, "%s/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS/steamclient.dylib", getenv("HOME"));
  void *l = dlopen(p, RTLD_NOW); void *(*ci)(const char*,int*) = (void*(*)(const char*,int*))dlsym(l, "CreateInterface"); int rc;
  void *e = ci("CLIENTENGINE_INTERFACE_VERSION005", &rc); void **ev = *(void***)e;
  int pi = ((int(*)(void*))ev[0])(e), u = ((int(*)(void*,int))ev[3])(e, pi);
  void *rs = ((void*(*)(void*,int,int))ev[24])(e, u, pi); uint32_t *w = (*(uint32_t***)rs)[atoi(a[1])];
  Dl_info d; dladdr(w, &d); printf("0x%lx %s\n", (long)((char*)w - (char*)d.dli_fbase), p); return 0; }
