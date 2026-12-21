#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   // One call of `marked`: which it was, who called, and what it was given
   struct MarkedTakenRow
   {
      std::uint32_t          n = 0;
      psibase::AccountNumber sender;
      psibase::MarkedBlock   block;
   };
   PSIO_REFLECT(MarkedTakenRow, n, sender, block)
   using MarkedTakenTable = psibase::Table<MarkedTakenRow, &MarkedTakenRow::n>;

   // Writes, reads and removes the MarkedOutletRow (nativeSubjective): the
   // row that turns a node's hand-off of marked UI events on and off
   // (gofractally/psibase#2856). A node takes a put or a removal of that
   // row from the code of the local service x-notify only; a test installs
   // this code under that name and under others and asks each to try.
   //
   //   /on, /off   put the row
   //   /remove     remove it
   //   /read       "on", "off" or "none"
   //   /misplaced  put the row's bytes under a key that is not the row's
   //   /malformed  put bytes that are not the row under the row's key
   //
   // Under the name x-notify on a Rust node it also stands in for that
   // service at the end of the hand-off: it has the action the node calls
   // with the marked events of an irreversible block, and keeps what it
   // was given.
   //
   //   /taken      every call of `marked` so far, in order, as JSON
   struct MarkedOutletWriter : psibase::Service
   {
      using Tables                = psibase::SubjectiveTables<MarkedTakenTable>;
      static constexpr auto flags = psibase::CodeRow::isPrivileged;

      // What the node calls, with no sender. A call by anybody else is
      // refused, as x-notify refuses it. A block whose first event's data
      // is "fail" is refused too: a call that fails, when a test asks for
      // one.
      void marked(psibase::MarkedBlock block);

      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest req);
   };
   PSIO_REFLECT(MarkedOutletWriter, method(marked, block), method(serveSys, req))
}  // namespace TestService
