#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>
#include <services/user/EventsTables.hpp>

namespace UserService
{
   struct EventIndex : psibase::Service
   {
      static constexpr psibase::AccountNumber service{"events+2"};
      static constexpr auto                   serviceFlags =
          psibase::CodeRow::allowCallbackMode;  // events calls update in callback mode

      /// Mark the table as having a pending index update. The sender must
      /// be the events service, which calls it in callback mode.
      void update(EventDb db, psibase::AccountNumber service, psibase::MethodNumber event);
      /// Indexes all new events. This is run automatically at the end of every transaction.
      void sync();
      /// Runs in subjective mode at the end of each block
      void onBlock();
      /// Indexes `count` history events from `first` on, just stored by
      /// `events::deliver`, and tries again those of earlier blocks whose
      /// service had no schema yet when they arrived.
      /// Indexes `count` history events from `first` on, and earlier ones
      /// that could not be indexed when they arrived. Returns the numbers
      /// of stored events that are not events of their service (its schema
      /// lists no history event of that name): the caller removes them.
      std::vector<std::uint64_t> indexNew(std::uint64_t first, std::uint32_t count);
   };
   PSIO_REFLECT(EventIndex,
                method(update, db, service, event),
                method(sync),
                method(onBlock),
                method(indexNew, first, count))
   PSIBASE_REFLECT_TABLES(EventIndex, EventsTables)
}  // namespace UserService
