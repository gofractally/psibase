#include <wasi/api.h>
#include "polyfill.hpp"

extern "C" __wasi_errno_t POLYFILL_NAME(fd_write)(__wasi_fd_t            fd,
                                                  const __wasi_ciovec_t* iovs,
                                                  size_t                 iovs_len,
                                                  __wasi_size_t*         nwritten)
    __attribute__((__import_module__("wasi_snapshot_preview1"), __import_name__("fd_write")))
{
   // Whatever a service writes goes to the console, which only a debug
   // build has (doc/consensus/host-api.md, section 6): a release build
   // takes the bytes as written and drops them.
#ifdef PSIBASE_DEBUG_CONSOLE
   [[clang::import_name("writeConsole")]] void writeConsole(const void*, uint32_t);
#endif
   if (nwritten)
      *nwritten = 0;
   for (; iovs_len; --iovs_len, ++iovs)
   {
#ifdef PSIBASE_DEBUG_CONSOLE
      writeConsole(iovs->buf, iovs->buf_len);
#endif
      if (nwritten)
         *nwritten += iovs->buf_len;
   }
   return 0;
}
