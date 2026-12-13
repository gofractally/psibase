#pragma once

#include <cstdint>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>

namespace psibase
{
   // The node's fixed cause codes (`causes` of doc/consensus/host-api.json):
   // what a pusher is handed for a failure the node raised, in place of a
   // text. A service's own abort has none: its cause is the service
   // (TransactionContext::serviceAbort tells). The numbers are the table's.
   // The Rust node's twin is `Cause` in psinode-native's error.rs.
   enum class Cause : std::uint32_t
   {
      timeout  = 1,
      stack    = 2,
      trap     = 3,
      memory   = 4,
      storage  = 5,
      gas      = 6,
      refused  = 7,
      argument = 8,
      alloc    = 9,
      code     = 10,
      limit    = 11,
      node     = 12,
   };

   // A failure with the node's cause for it, given by the place that raised
   // it. It is a std::runtime_error and what() is its text, so whatever
   // caught the failure before catches it as it did.
   struct Failure : std::runtime_error
   {
      Failure(Cause cause, const std::string& what) : std::runtime_error(what), cause(cause) {}
      Cause cause;
   };

   [[noreturn]] inline void fail(Cause cause, std::string_view message)
   {
      throw Failure(cause, std::string(message));
   }

   // psibase::check with the node's cause for the failure
   inline void check(bool cond, Cause cause, std::string_view message)
   {
      if (!cond) [[unlikely]]
         fail(cause, message);
   }

   // The node's cause for the exception in flight (call it in a handler),
   // if it has one: none for a failure whose place gave none, a service's
   // own abort among them. What reaches a pusher without one, and is not a
   // service's abort, is the node's (Cause::node). The exception stays in
   // flight; nothing is caught for good here.
   //
   // By type: a Failure says its own; a run that was out of time is
   // `timeout`; of the wasmtime engine a trap is `trap`, or `stack` for a
   // used-up stack; a pointer outside the caller's memory is `argument`; an
   // export that is missing or is not the function the node calls is
   // `code`; anything else of the engine, and a failure of the store, is
   // `node`. (The psizam engines give their failures a cause where they
   // leave the engine: ExecutionContext.cpp, rethrowVMExcept.)
   std::optional<Cause> causeInFlight() noexcept;

   // The body of the node's answer to a run of `serve` that failed
   // (doc/consensus/host-api.md, section 16), status 500 and
   // `application/json`: the refusal, with no action and no transaction.
   // `cause` is the trace's: 0 for a service's abort, otherwise the node's
   // code; `text` the failure's words (what is not UTF-8 in them is
   // U+FFFD). The Rust node's twin is `serve_refusal` in psinode-native's
   // error.rs, and the bytes are the same: the members in the type's
   // order, the three of the action `null`.
   std::string serveRefusal(std::uint32_t cause, std::string_view text);
}  // namespace psibase
