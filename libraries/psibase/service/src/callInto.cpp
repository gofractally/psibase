#include <psibase/api.hpp>
#include <psibase/arguments.hpp>
#include <psibase/checker.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/serviceState.hpp>

// The stack pointer of a wasm instance is a global that no C++ expression
// names: these two read and write it.
__asm__(R"(
	.text
	.globaltype	__stack_pointer, i32

	.globl	psibase_stack_get
	.type	psibase_stack_get,@function
psibase_stack_get:
	.functype	psibase_stack_get () -> (i32)
	global.get	__stack_pointer
	end_function

	.globl	psibase_stack_set
	.type	psibase_stack_set,@function
psibase_stack_set:
	.functype	psibase_stack_set (i32) -> ()
	local.get	0
	global.set	__stack_pointer
	end_function
)");

extern "C" std::uint32_t psibase_stack_get();
extern "C" void          psibase_stack_set(std::uint32_t);

namespace psibase
{
   std::int64_t callInto(AccountNumber         sender,
                         AccountNumber         service,
                         MethodNumber          method,
                         std::span<const char> args,
                         CallFlags             flags,
                         std::span<char>       dest)
   {
      // THE RUN MODE `verify` IS ASKED THROUGH `checkerAccepts`, below, and
      // through nothing else of the SDK (doc/consensus/claims-build.md,
      // 3.5): what such code answered is taken for a yes only where it is
      // exactly the one byte 01, and no reader of a returned value above
      // this call is held to that. Every other call of the SDK comes
      // through here, a typed call of an action among them. (The words are
      // the Rust SDK's, which names its function: rust/psibase/src/
      // native.rs, `not_run_mode_verify`.)
      if (flags == CallFlags::runModeVerify) [[unlikely]]
         abortMessage("the run mode verify is asked through checker_accepts");

      // WHAT AN ENTRY THAT NEVER RETURNS LEAVES BEHIND. If the callee, or
      // something below it, enters this service again and that entry
      // aborts, the node drops its frames and tells each caller in turn;
      // nothing of this instance is put back by the node. The stack
      // pointer stands where the dropped entry had it (a service has
      // 8 KiB, so the caller could run out while it words its own abort),
      // its arguments are still taken, and it is still the action that
      // runs. All three are put back here. Other statics (the sender, the
      // re-entry guard, the kept handles) are not: a service that is told
      // can only abort, and aborting reads none of them.
      auto stack     = psibase_stack_get();
      auto arguments = internal::argumentsMark();
      auto running   = internal::running;
      // The node places nothing for this call itself (`dest` is not
      // empty), only the arguments of an entry of this service made while
      // the callee runs: those are the region's, whatever the caller has
      // asked for its own answers (`AnswersToHeap`).
      auto toHeap             = internal::answersToHeap;
      internal::answersToHeap = 0;
      auto answer = raw::call(sender.value, service.value, method.value, args.data(), args.size(),
                              flags, dest.data(), dest.size());
      internal::answersToHeap = toHeap;
      if (answer < 0) [[unlikely]]
      {
         psibase_stack_set(stack);
         internal::argumentsReset(arguments);
         internal::running = running;
      }
      return answer;
   }

   // See psibase/checker.hpp. The one use of the run mode `verify` in the
   // SDK, and with `callInto` the one place that makes the node's `call`.
   bool checkerAccepts(const Checksum256&    hash,
                       const Checksum256&    signedHash,
                       std::span<const char> key,
                       std::span<const char> proof)
   {
      // The claim the code is shown and the action by hash are formed from
      // the one hash, so the claim names the code that is asked. The
      // action is the library's one (`makeVerify`, psibase/
      // serviceEntry.hpp): `service` 0 and the 32 bytes of the hash before
      // the arguments (doc/consensus/claims-build.md, H.5). The sender,
      // below, is this service's own account, which the rule of every
      // call asks of it. The twin of Rust's `asks_code`
      // (rust/psibase/src/verifier.rs).
      const auto action = makeVerify(signedHash, keyClaim(hash, key), proof);
      // A buffer of this question's own, zeroed. The node states the full
      // size of what the code returned, whatever fits here, and a negative
      // number for an abort, whose bytes it writes here in place of a
      // value: so `true` is a size of exactly 1 and the byte 01, and an
      // abort whose first byte is 01 is none.
      //
      // Nothing of this instance is put back after the call, as `callInto`
      // does it: the code that is asked runs in instances made for the
      // question, of which none is this service's, so no entry of this
      // service is dropped by an abort below; and after an abort of the
      // code this run goes on.
      char       answer[1] = {0};
      const auto size      = raw::call(getReceiver().value, action.service.value,
                                       action.method.value, action.rawData.data(),
                                       static_cast<std::uint32_t>(action.rawData.size()),
                                       CallFlags::runModeVerify, answer, sizeof(answer));
      return size == 1 && answer[0] == 1;
   }
}  // namespace psibase
