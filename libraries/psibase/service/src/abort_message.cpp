#include <stdint.h>
#include <string.h>

#ifdef PSIBASE_DEBUG_CONSOLE
extern "C" [[clang::import_name("writeConsole")]] void writeConsole(const char*, uint32_t);
#endif

extern "C" [[noreturn]] void abort();

// Replace libc++abi's abort message, which pulls in *printf.
//
// Its name is __abort_message: that is what the members of the SDK's
// libc++abi call (wasi-sdk 29, LLVM 21), and its own definition is taken
// out of the copy of the library that services link
// (libc++abi-replacements, CMakeLists.txt). Under the old name,
// abort_message, this function was never called and the SDK's was linked.
//
// The message goes to the console, which only a debug build has
// (doc/consensus/host-api.md, section 6); both builds end the same way.
extern "C" [[noreturn]] void __abort_message([[maybe_unused]] const char* msg, ...)
{
#ifdef PSIBASE_DEBUG_CONSOLE
   writeConsole(msg, strlen(msg));
#endif
   abort();
}
