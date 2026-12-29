#pragma once

#include <cstdint>
#include <string_view>

namespace psibase
{
   /// What a host function costs an index service, in gas, and which host
   /// functions an index service may call at all
   /// (rust/node/psinode-native/INDEX-THREADS.md, "Host calls"; the Rust
   /// node's twin is src/index_gas.rs). The engine counts one gas for a
   /// call to a host function, whatever the host then does. So that an
   /// event's stated gas bounds its time, the node takes more: a fixed
   /// amount for the call and an amount for each byte the call reads or
   /// writes. The amounts decide which events fail: they are consensus,
   /// and they are all here. On the thread of the services that cannot
   /// fail nothing is counted, and the same functions are refused.
   namespace index_gas
   {
      /// For any host function an index service may call: what the call
      /// costs besides its bytes.
      inline constexpr std::uint64_t hostCall = 500;
      /// For a call that reads or writes the database (kvPut, kvRemove,
      /// kvGet, kvScan, kvRemoveRange): in place of hostCall.
      inline constexpr std::uint64_t databaseCall = 5'000;
      /// For each byte of a key or a value that a database call is given
      /// or finds, and for each byte any other call copies in or out.
      inline constexpr std::uint64_t hostByte = 1;
      /// For each byte sha256 is given, in place of hostByte.
      inline constexpr std::uint64_t sha256Byte = 20;
      /// For each row a kvScan returns, besides its bytes.
      inline constexpr std::uint64_t scanRow = 1'000;
      /// For each row a kvRemoveRange removes, besides the bytes of its
      /// key.
      inline constexpr std::uint64_t removeRow = 2'500;

      /// What an index service's call of a host function is held to.
      struct Rule
      {
         /// The call fails, and with it the event.
         bool refused = true;
         /// Otherwise: this much gas, and its bytes.
         std::uint64_t gas = 0;
         friend bool   operator==(const Rule&, const Rule&) = default;
      };
      struct NamedRule
      {
         std::string_view name;
         Rule             rule;
      };
      inline constexpr Rule charged(std::uint64_t gas)
      {
         return {false, gas};
      }
      /// The rule for every host function, by the name a module imports
      /// it by.
      inline constexpr NamedRule rules[] = {
          // What the event was given, and what it leaves
          {"getResult", charged(hostCall)},
          {"setRetval", charged(hostCall)},
          {"writeConsole", charged(hostCall)},
          {"abortMessage", charged(0)},
          // Its own database: the two handles it starts with, of its
          // thread's `events` database (0 its own rows, 1 its family's rows
          // to read), and what kvOpenAt opens beneath them. No call gives
          // it a handle, so importHandles answers the empty list.
          {"importHandles", charged(hostCall)},
          {"kvOpenAt", charged(hostCall)},
          {"kvClose", charged(hostCall)},
          {"kvPut", charged(databaseCall)},
          {"kvRemove", charged(databaseCall)},
          {"kvGet", charged(databaseCall)},
          {"kvScan", charged(databaseCall)},
          {"kvRemoveRange", charged(databaseCall)},
          // The root, for a service that cannot fail (nothing is counted
          // there)
          {"indexSetRoot", charged(hostCall)},
          // A hash: sha256Byte for each byte of its input, not hostByte,
          // and nothing for the 32 bytes it writes
          {"sha256", charged(hostCall)},
          // A sequence number of the thread's own root (no bytes)
          {"getSequence", charged(hostCall)},
          // Everything else: other services, the clock, chance, this
          // node's own limits and stores, the network, and the events a
          // transaction makes (no database by its number, whatever the
          // service's flags). `call` is refused whatever it names: an
          // index service is alone with its database
          // (doc/consensus/host-api.md, section 3).
          {"call", {}},
          {"kvOpen", {}},
          {"exportHandles", {}},
          {"kvGetStorageUsage", {}},
          {"getCalledServices", {}},
          {"clockTimeGet", {}},
          {"getRandom", {}},
          {"setMaxCpuTime", {}},
          {"checkoutSubjective", {}},
          {"commitSubjective", {}},
          {"abortSubjective", {}},
          {"socketOpen", {}},
          {"socketSend", {}},
          {"socketSetFlags", {}},
          {"socketSubscribe", {}},
          {"readFile", {}},
          {"fileAppend", {}},
          {"fileCommit", {}},
          {"fileRemove", {}},
          {"fileSize", {}},
          {"fileRead", {}},
          {"emitEvent", {}},
          {"indexEvent", {}},
          {"indexGasStated", {}},
          {"eventsRegion", {}},
          {"eventsWait", {}},
          {"vault", {}},
      };
      /// A name that is not in the list is refused.
      constexpr Rule rule(std::string_view name)
      {
         for (const auto& known : rules)
            if (known.name == name)
               return known.rule;
         return {};
      }
   }  // namespace index_gas

}  // namespace psibase
