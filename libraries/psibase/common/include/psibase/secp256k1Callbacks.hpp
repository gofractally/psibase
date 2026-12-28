#pragma once

// libsecp256k1's two default callbacks, for a module that links the library
// as the tree builds it: told to take them from outside
// (USE_EXTERNAL_DEFAULT_CALLBACKS; in the library's own build the option
// SECP256K1_USE_EXTERNAL_DEFAULT_CALLBACKS).
//
// Why they are here and not the library's own: its own print with fprintf
// before they abort, and a module that links them links the C library's
// printing with them, which holds floating-point code. A claim's code may
// hold none, so a verifier linked that way is refused. Told to take them from
// outside, the library asks the module for these two functions, and a module
// without them does not link.
//
// INCLUDE THIS FILE IN EACH SOURCE THAT INCLUDES <secp256k1.h>.
//
// Each stops the module with abortMessage. The words say which of the two was
// called, as the library's own say it, and carry the library's text whole.
// Nothing is printed. Neither returns: the library goes on after a callback
// that returns (after the first the call's result is undefined, after the
// second "anything may happen", its header says).
//
// They are inline, so that two sources of one module may both include this
// file, and marked used, so that each is there although nothing in the source
// that includes it calls it: the caller is the library.

#include <psibase/check.hpp>

#include <cstring>
#include <string_view>

namespace psibase::secp256k1Callbacks
{
   // The words and then the library's text, put together on the stack: on the
   // way out no memory is asked for, so that a module at the end of its memory
   // still says them.
   [[noreturn]] inline void stop(std::string_view called, const char* text)
   {
      std::string_view said{text};
      auto             words = static_cast<char*>(__builtin_alloca(called.size() + said.size()));
      std::memcpy(words, called.data(), called.size());
      std::memcpy(words + called.size(), said.data(), said.size());
      abortMessage(std::string_view{words, called.size() + said.size()});
   }
}  // namespace psibase::secp256k1Callbacks

extern "C"
{
   // An argument the library's header forbids was passed to it.
   [[gnu::used, noreturn]] inline void secp256k1_default_illegal_callback_fn(const char* text,
                                                                             void*)
   {
      psibase::secp256k1Callbacks::stop("[libsecp256k1] illegal argument: ", text);
   }

   // A check the library makes of itself failed.
   [[gnu::used, noreturn]] inline void secp256k1_default_error_callback_fn(const char* text, void*)
   {
      psibase::secp256k1Callbacks::stop("[libsecp256k1] internal consistency check failed: ", text);
   }
}
