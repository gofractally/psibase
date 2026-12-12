#include <services/test/Reenter.hpp>

#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>

#include <string>
#include <tuple>
#include <vector>

using namespace psibase;
using namespace TestService;

namespace
{
   // What every activation of this account's instance shares
   std::uint32_t            entered = 0;
   std::vector<std::string> notes;

   // Uses the stack in linear memory (the address of `frame` is taken), level
   // after level: what an activation does after it was resumed. A service has
   // 8 KiB of it.
   [[clang::noinline]] std::uint64_t deep(std::uint64_t n, volatile char* sink)
   {
      volatile char frame[96];
      for (std::size_t i = 0; i < sizeof(frame); ++i)
         frame[i] = static_cast<char>(n + i);
      *sink = frame[n % sizeof(frame)];
      if (n == 0)
         return frame[5];
      return deep(n - 1, &frame[7]) * 31 + frame[11];
   }

   // Where the stack in linear memory stands for a function called from here
   [[clang::noinline]] std::uintptr_t stackHere()
   {
      volatile char c = 0;
      return reinterpret_cast<std::uintptr_t>(&c) + c;
   }
}  // namespace

void Reenter::run(AccountNumber peer,
                  std::uint8_t  depth,
                  std::uint8_t  deepest,
                  std::uint8_t  after,
                  bool          guarded)
{
   const auto self = getReceiver();
   // On the stack in linear memory and on the heap: written before the
   // call, read after it
   volatile char local[48];
   for (std::size_t i = 0; i < sizeof(local); ++i)
      local[i] = static_cast<char>('a' + depth + i % 7);
   const std::string onHeap(200, static_cast<char>('A' + depth));
   const auto        mine = ++entered;
   notes.push_back("level " + std::to_string(depth));

   if (depth == deepest)
      abortMessage("deepest " + std::to_string(depth));

   const auto packed = psio::to_pssz(
       Action{.sender  = self,
              .service = peer,
              .method  = MethodNumber{"run"},
              .rawData = psio::to_pssz(std::tuple(self, static_cast<std::uint8_t>(depth + 1),
                                                  deepest, after, guarded))});
   const auto senderBefore = getSender();
   const auto stackBefore  = stackHere();
   const bool wasRunning   = RecursionGuard<Reenter>::running;
   if (!guarded)
      RecursionGuard<Reenter>::running = false;
   const auto size = raw::call(packed.data(), packed.size(), CallFlags::none);
   const bool runningAfter = RecursionGuard<Reenter>::running;
   RecursionGuard<Reenter>::running = wasRunning;
   const auto stackAfter            = stackHere();
   const auto senderAfter           = getSender();

   std::string told = "(it returned)";
   if (static_cast<std::int32_t>(size) < 0)
   {
      const auto bytes = getResult();
      told.assign(bytes.begin(), bytes.end());
   }
   else if (depth != 0)
      return;  // nothing below aborted: not this probe's case

   bool localsAsLeft = true;
   for (std::size_t i = 0; i < sizeof(local); ++i)
      localsAsLeft = localsAsLeft && local[i] == static_cast<char>('a' + depth + i % 7);
   const bool heapAsLeft = onHeap == std::string(200, static_cast<char>('A' + depth));
   // The activation goes on: stack, heap
   volatile char     sink = 0;
   const auto        used = deep(12, &sink);
   std::vector<char> more(5000, static_cast<char>(depth));
   std::string       found =
       "level " + std::to_string(depth) + (localsAsLeft ? " locals ok" : " LOCALS CHANGED") +
       (heapAsLeft ? " heap ok" : " HEAP CHANGED") + " entered " + std::to_string(mine) + " of " +
       std::to_string(entered) + " notes " + std::to_string(notes.size()) +
       " stack left lower by " +
       std::to_string(stackBefore - stackAfter) +
       (senderAfter == senderBefore ? " sender ok" : " SENDER NOW " + senderAfter.str()) +
       (runningAfter ? " guard left set" : " guard clear") +
       (used && more.size() == 5000 ? " went on" : " went on?");
   // The transaction's error is not the place to look: Transact, told of
   // level 0's abort, aborts with nothing of its own, and with a trace the
   // node keeps the first abort as the error. The console is in the trace.
   writeConsole(found + " <- [" + told + "]\n");
   if (depth == 0 && static_cast<std::int32_t>(size) < 0)
   {
      if (after == putsFirst)
      {
         Tables{self}.open<ReenterTable>().put(ReenterRow{1000});
         found += " THE PUT WENT THROUGH";
      }
      else if (after == returns)
         return;
      else if (after == callsAgain)
      {
         const auto again = psio::to_pssz(Action{.sender  = self,
                                                 .service = peer,
                                                 .method  = MethodNumber{"puts"},
                                                 .rawData = psio::to_pssz(std::tuple())});
         const auto n     = raw::call(again.data(), again.size(), CallFlags::none);
         found += " THE CALL WENT THROUGH " + std::to_string(static_cast<std::int32_t>(n));
      }
      else if (after == readsThenAbort)
      {
         auto row = Tables{self}.open<ReenterTable>().get({}).value_or(ReenterRow{0});
         found += " read puts=" + std::to_string(row.puts);
      }
   }
   abortMessage(found + " <- [" + told + "]");
}

std::uint32_t Reenter::puts()
{
   return Tables{getReceiver()}.open<ReenterTable>().get({}).value_or(ReenterRow{0}).puts;
}

void Reenter::put()
{
   auto table = Tables{getReceiver()}.open<ReenterTable>();
   auto row   = table.get({}).value_or(ReenterRow{0});
   ++row.puts;
   table.put(row);
}

PSIBASE_DISPATCH(Reenter)
