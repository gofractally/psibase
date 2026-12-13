#include <psibase/api.hpp>

namespace psibase
{
   namespace
   {
      // A return value this long is in the caller's hands after one host
      // call; a longer one takes a second (getResult). It is on the stack:
      // an entry of this service that the callee makes cannot write to
      // it, which it could to a buffer of the instance.
      //
      // It is small because a service has 8 KiB of stack, and every entry
      // of a service that is in a call holds one of these. At 256 bytes
      // an entry of the test service Nest took 720 bytes of stack:
      // entered again and again, the service ran out at its twelfth
      // entry, and its transaction failed with a trap before the chain's
      // limit on nested calls (14) stopped it. At 64 an entry takes 528,
      // and the deepest chain the limit allows fits
      // (packages/psibase_tests/test/test_trace_depth.cpp).
      constexpr std::uint32_t firstResultSize = 64;

      const internal::RunningAction& runningAction()
      {
         check(internal::running != nullptr, "no action is running");
         return *internal::running;
      }
   }  // namespace

   Action getCurrentAction()
   {
      auto& running = runningAction();
      return Action{running.sender, running.service, running.method,
                    std::vector<char>(running.args.begin(), running.args.end())};
   }

   psio::shared_pssz<Action> getCurrentActionView()
   {
      return psio::shared_pssz<Action>::unchecked(psio::to_pssz(getCurrentAction()));
   }

   psio::pssz_buffer<Action> getCurrentActionPacked()
   {
      return psio::pssz_buffer<Action>::unchecked(psio::to_pssz(getCurrentAction()));
   }

   std::vector<char> call(AccountNumber         sender,
                          AccountNumber         service,
                          MethodNumber          method,
                          std::span<const char> args,
                          CallFlags             flags)
   {
      char first[firstResultSize];
      auto size = callOrAbort(sender, service, method, args, flags, first);
      std::vector<char> result(size);
      if (size <= sizeof(first))
      {
         std::memcpy(result.data(), first, size);
      }
      else
      {
         std::memcpy(result.data(), first, sizeof(first));
         raw::getResult(result.data() + sizeof(first), size - sizeof(first), sizeof(first));
      }
      return result;
   }

   void callIgnoringResult(AccountNumber         sender,
                           AccountNumber         service,
                           MethodNumber          method,
                           std::span<const char> args,
                           CallFlags             flags)
   {
      // A destination of the caller's own, however small: an empty one
      // would ask the node to allocate what the callee returns. It has
      // room for the bytes of an abort only where those are passed on.
      char nothing[passAbortOn ? passedAbortSize : 1];
      callOrAbort(sender, service, method, args, flags, nothing);
   }

   std::vector<char> call(const char* action, uint32_t len, CallFlags flags)
   {
      return call(std::span<const char>{action, len}, flags);
   }

   std::vector<char> call(std::span<const char> action, CallFlags flags)
   {
      check(psio::validate_strict<Action>(psio::pssz{}, action).ok(), "invalid action format");
      psio::pssz_view<Action> view{action};
      return call(view.sender().unpack(), view.service().unpack(), view.method().unpack(),
                  view.rawData(), flags);
   }

   std::vector<char> call(const Action& action, CallFlags flags)
   {
      return call(action.sender, action.service, action.method, action.rawData, flags);
   }
}  // namespace psibase
