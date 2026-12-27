#pragma once

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/check.hpp>
#include <psibase/nativeTables.hpp>
#include <string>
#include <vector>

namespace TestService
{
   // One call and the calls made inside it: what doc/consensus/vectors/
   // service-count.json is made of.
   struct CallNode
   {
      // The service called. It runs `calls` in order, then writes, then
      // aborts, as asked.
      psibase::AccountNumber service;
      // "" for an ordinary call; "rpc" for a call in RPC mode
      // (CallFlags::runModeRpc), which the producer makes and a node
      // applying the block does not; "callback" for one in callback mode
      // (CallFlags::runModeCallback), which a node applying the block
      // makes and whose outcome it ignores.
      std::string mode;
      // The service writes a row of its own. The node calls no service
      // for a write (gofractally/psibase#2437); it counts what is stored.
      bool write = false;
      // The service aborts ("stop") when its calls are done.
      bool                  abort = false;
      std::vector<CallNode> calls;
   };
   PSIO_REFLECT(CallNode, service, mode, write, abort, calls)

   struct CallsRow
   {
      std::uint32_t count;
   };
   PSIO_REFLECT(CallsRow, count)
   using CallsTable = psibase::Table<CallsRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(CallsTable)

   // Makes the calls a CallNode describes. The same code is deployed under
   // many names (calls, callsa .. callsz, then callsaa and on), so that a
   // tree of calls can name as many services as a test needs.
   struct Calls : psibase::Service
   {
      using Tables = psibase::ServiceTables<CallsTable>;
      static constexpr auto service = psibase::AccountNumber{"calls"};
      // Every name it runs under is called in both run modes, which its
      // code row must allow (gofractally/psibase#2416)
      static constexpr auto flags =
          psibase::CodeRow::allowSubjectiveMode | psibase::CodeRow::allowCallbackMode;
      // rpc: this call is in another run mode (RPC or callback), or
      // inside one that is
      void                          run(CallNode node, bool rpc);
      // Fails unless this service has written `expected` times; the
      // message says how many ("writes=N"). A node answers a refusal
      // itself, so this reads its own state.
      void requireWrites(std::uint32_t expected);
      // The names beside `calls`, by number: callsa .. callsz for 0 .. 25,
      // then callsaa .. callsaz for 26 .. 51 (the names the package Calls
      // of the top CMakeLists.txt goes on with after callsz). There is no
      // name for a number beyond those: a test that asks for one fails
      // here, and is not handed a name it has had already.
      static psibase::AccountNumber peer(std::uint32_t index)
      {
         psibase::check(index < 52, "Calls::peer: there is no name for a number over 51");
         std::string name = "calls";
         if (index >= 26)
            name += 'a';
         name += char('a' + index % 26);
         return psibase::AccountNumber{name};
      }
   };
   PSIO_REFLECT(Calls, method(run, node, rpc), method(requireWrites, expected))
   PSIBASE_REFLECT_TABLES(Calls, Calls::Tables)
}  // namespace TestService
