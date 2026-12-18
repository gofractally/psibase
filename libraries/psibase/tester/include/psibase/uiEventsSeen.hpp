#pragma once

// For tests: the UI events a service emitted, as a test compares them
// (gofractally/psibase#2593). `TestChain::takeEvents` gives what the blocks
// finished since it was last called emitted, for every service and of every
// kind; `uiEventsOf` keeps one service's UI events, in the order they were
// emitted, each as its number, its readers in the order the service named
// them, and its data in hex.

#include <psibase/UiEvent.hpp>
#include <psibase/check.hpp>
#include <psio/pssz.hpp>

#include <bit>
#include <ostream>
#include <span>
#include <string>
#include <vector>

namespace psibase
{
   struct SeenUiEvent
   {
      /// Which of the service's events (the `bit` of its record)
      unsigned bit = 0;
      /// Who it was sent to. An event to anybody has `everyone` set.
      std::vector<AccountNumber> readers;
      /// Its data, in hex
      std::string data;
      bool        everyone = false;

      friend bool operator==(const SeenUiEvent&, const SeenUiEvent&) = default;
      friend std::ostream& operator<<(std::ostream& os, const SeenUiEvent& e)
      {
         os << "{bit " << e.bit << " to";
         if (e.everyone)
            os << " EVERYONE";
         for (auto reader : e.readers)
            os << " " << reader.str();
         return os << ": " << e.data << "}";
      }
   };

   inline std::string hexOf(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (auto byte : bytes)
      {
         result += digits[(static_cast<unsigned char>(byte) >> 4) & 15];
         result += digits[static_cast<unsigned char>(byte) & 15];
      }
      return result;
   }

   /// The event a service emits with `emitUi(event, readers)`
   template <typename E>
   SeenUiEvent uiEvent(const E& event, std::vector<AccountNumber> readers)
   {
      return SeenUiEvent{E::bit, std::move(readers), hexOf(psio::to_pssz(event)), false};
   }

   /// The UI events of `service` among `events`, in order
   inline std::vector<SeenUiEvent> uiEventsOf(AccountNumber                    service,
                                              const std::vector<EmittedEvent>& events)
   {
      std::vector<SeenUiEvent> result;
      for (const auto& e : events)
      {
         if (e.service != service || static_cast<EventKind>(e.kind) != EventKind::ui)
            continue;
         check(psio::validate_strict<UiEvent>(psio::pssz{}, e.event).ok(), "not a packed UiEvent");
         auto event = psio::from_pssz<UiEvent>(e.event);
         auto body  = event.body.decode();
         auto bits  = body.type & eventTypeBits;
         check(std::popcount(bits) == 1, "a UI event's type is one bit");
         SeenUiEvent seen{static_cast<unsigned>(std::countr_zero(bits)),
                          {},
                          hexOf(body.data),
                          false};
         if (auto readers = std::get_if<EventReaders>(&event.audience))
            seen.readers = readers->accounts;
         else
            seen.everyone = true;
         result.push_back(std::move(seen));
      }
      return result;
   }
}  // namespace psibase
