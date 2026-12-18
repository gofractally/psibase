#pragma once

#include <psibase/Service.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/emitUi.hpp>

// Emits UI events on request, for tests (gofractally/psibase#2311)
struct UiEmitter : psibase::Service
{
   static constexpr auto service = psibase::AccountNumber{"ui-emitter"};
   // Public event of type bit `bit`
   void pub(std::uint8_t bit, std::string text);
   // Event for the listed accounts only
   void priv(std::uint8_t bit, std::vector<psibase::AccountNumber> audience, std::string text);
   // `count` public events of `size` bytes each
   void many(std::uint32_t count, std::uint32_t size);
   // Emits, then fails: nobody may see the event
   void fail(std::string text);
   // Whatever bytes the caller likes, as the event
   void raw(std::vector<char> event);
   // A history event for the listed accounts (none: stored, not streamed)
   void hist(std::uint8_t bit, std::vector<psibase::AccountNumber> audience, std::string text);
   // UI, history, UI, history, all public, in that order: "a" "b" "c" "d"
   void mixed();
   // An event declared as a record (psibase/emitUi.hpp), bit 5, for the
   // listed accounts; with none listed, to anybody
   void typed(std::vector<psibase::AccountNumber> audience, std::string text);

   /// The record `typed` emits
   struct Note
   {
      static constexpr unsigned bit = 5;
      std::string               text;
   };
};
PSIO_REFLECT(UiEmitter::Note, text)
PSIO_REFLECT(UiEmitter,
             method(pub, bit, text),
             method(priv, bit, audience, text),
             method(many, count, size),
             method(fail, text),
             method(raw, event),
             method(hist, bit, audience, text),
             method(mixed),
             method(typed, audience, text))
