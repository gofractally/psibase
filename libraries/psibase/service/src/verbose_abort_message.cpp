#include <stdint.h>
#include <string.h>
#include <__verbose_abort>

namespace psibase::raw
{
   // (as simple_malloc.cpp declares it: nothing of the library is needed)
   [[clang::import_name("abortMessage"), noreturn]] void abortMessage(const char* message,
                                                                      uint32_t    len);
}  // namespace psibase::raw

// Replace libc++'s verbose abort, which pulls in *printf.
//
// libc++ ends here when it cannot go on: a hardening check, or a throw in a
// service, which is built without exceptions (vector::at out of range,
// stoi of no number, bad_function_call ...). Its own definition formats the
// message with vfprintf to stderr and aborts, so every service carried the
// printf family and its message was lost: the transaction failed with the
// trap of abort and no text.
//
// Here the text is the service's abort message, as it is given: the FORMAT
// STRING, NOT FORMATTED. What is given up is the arguments, for instance
//    out_of_range was thrown in -fno-exceptions mode with message "%s"
// names the kind of failure and not vector's own words. Formatting them
// would bring the printf family back.
//
// libc++'s definition is weak, and the linker takes the first library on
// the line that has one: this object is in a library of its own that stands
// before -lc++ (psibase-service-verbose-abort, CMakeLists.txt).
void std::__libcpp_verbose_abort(const char* format, ...) noexcept
{
   psibase::raw::abortMessage(format, strlen(format));
}
