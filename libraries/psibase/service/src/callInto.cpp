#include <psibase/api.hpp>
#include <psibase/arguments.hpp>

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
}  // namespace psibase
