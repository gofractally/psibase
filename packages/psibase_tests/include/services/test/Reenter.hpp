#pragma once

#include <psibase/Service.hpp>
#include <psibase/Table.hpp>

#include <cstdint>

namespace TestService
{
   struct ReenterRow
   {
      std::uint32_t puts;
   };
   PSIO_REFLECT(ReenterRow, puts)
   using ReenterTable = psibase::Table<ReenterRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(ReenterTable)

   /// A probe (not a rule): an abort given back to a caller (returnAborts)
   /// through a service that is entered more than once in the transaction.
   /// The same code is set on two accounts, which call each other: level 0 is
   /// `service`, level 1 `other`, level 2 `service` again (the same instance,
   /// its first activation still waiting in its call), and so on. The deepest
   /// level aborts; every level above is told, looks at what it finds of
   /// itself, and aborts with that and with what it was told. Level 0 does
   /// what `after` says once it is told.
   struct Reenter : psibase::Service
   {
      using Tables = psibase::ServiceTables<ReenterTable>;
      static constexpr auto service = psibase::AccountNumber{"reenter-a"};
      static constexpr auto other   = psibase::AccountNumber{"reenter-b"};

      // What level 0 does once it is told of the abort
      static constexpr std::uint8_t abortsItself   = 0;
      static constexpr std::uint8_t putsFirst      = 1;
      static constexpr std::uint8_t returns        = 2;
      static constexpr std::uint8_t callsAgain     = 3;
      static constexpr std::uint8_t readsThenAbort = 4;

      // guarded: the SDK's guard against re-entry is left as it is, so the
      //    second entry of an account aborts in the SDK ("Cannot reenter
      //    service") before `run`; else it is lifted for the call, as
      //    `recurse()` lifts it.
      void run(psibase::AccountNumber peer,
               std::uint8_t           depth,
               std::uint8_t           deepest,
               std::uint8_t           after,
               bool                   guarded);
      // The row's count: what was stored by transactions that were applied
      std::uint32_t puts();
      // A transaction that is applied
      void put();
   };
   PSIO_REFLECT(Reenter,
                method(run, peer, depth, deepest, after, guarded),
                method(puts),
                method(put))
   PSIBASE_REFLECT_TABLES(Reenter, Reenter::Tables)
}  // namespace TestService
