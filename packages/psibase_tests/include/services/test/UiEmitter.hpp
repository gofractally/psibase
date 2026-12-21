#pragma once

#include <psibase/Service.hpp>
#include <psibase/UiEvent.hpp>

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
   // The notify mark (gofractally/psibase#2853), where it is allowed and
   // where it is not, as five UI events of type bit `bit` in this order:
   // "named" to `audience` with the mark of step `soon` (emitUiEventNotify);
   // "public" to everybody with the same mark written in; "soon only" to
   // `audience` with the how-soon bits and no notify bit; "spare" to
   // `audience` with the spare bit; and, as a HISTORY event to `audience`
   // with the mark, "history".
   void notify(std::uint8_t bit, std::vector<psibase::AccountNumber> audience, std::uint8_t soon);
};
PSIO_REFLECT(UiEmitter,
             method(pub, bit, text),
             method(priv, bit, audience, text),
             method(many, count, size),
             method(fail, text),
             method(raw, event),
             method(hist, bit, audience, text),
             method(mixed),
             method(notify, bit, audience, soon))
