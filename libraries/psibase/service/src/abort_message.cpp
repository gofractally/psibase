#include <stdint.h>
#include <string.h>

#ifdef PSIBASE_DEBUG_CONSOLE
extern "C" [[clang::import_name("writeConsole")]] void writeConsole(const char*, uint32_t);
#endif

extern "C" [[noreturn]] void abort();

// Replace libc++abi abort_message, which pulls in *printf.
//
// The message goes to the console, which only a debug build has
// (doc/consensus/host-api.md, section 6); both builds end the same way.
extern "C" [[noreturn]] void abort_message([[maybe_unused]] const char* msg, ...)
{
#ifdef PSIBASE_DEBUG_CONSOLE
   writeConsole(msg, strlen(msg));
#endif
   abort();
}
