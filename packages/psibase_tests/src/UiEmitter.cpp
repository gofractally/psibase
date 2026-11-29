#include <psibase/Service.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/dispatch.hpp>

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
};
PSIO_REFLECT(UiEmitter,
             method(pub, bit, text),
             method(priv, bit, audience, text),
             method(many, count, size),
             method(fail, text),
             method(raw, event),
             method(hist, bit, audience, text),
             method(mixed))

using namespace psibase;

void UiEmitter::pub(std::uint8_t bit, std::string text)
{
   emitPublicUiEvent(std::uint64_t{1} << bit, text);
}

void UiEmitter::priv(std::uint8_t bit, std::vector<AccountNumber> audience, std::string text)
{
   emitUiEvent(std::uint64_t{1} << bit, audience, text);
}

void UiEmitter::many(std::uint32_t count, std::uint32_t size)
{
   std::string text(size, 'x');
   for (std::uint32_t i = 0; i < count; ++i)
      emitPublicUiEvent(1, text);
}

void UiEmitter::fail(std::string text)
{
   emitPublicUiEvent(1, text);
   abortMessage("as asked");
}

void UiEmitter::raw(std::vector<char> event)
{
   psibase::raw::emitEvent(static_cast<std::uint32_t>(EventKind::ui), event.data(), event.size());
}

void UiEmitter::hist(std::uint8_t bit, std::vector<AccountNumber> audience, std::string text)
{
   emitEvent(EventKind::history, std::uint64_t{1} << bit, audience, text);
}

void UiEmitter::mixed()
{
   using namespace std::string_view_literals;
   emitPublicEvent(EventKind::ui, 1, "a"sv);
   emitPublicEvent(EventKind::history, 1, "b"sv);
   emitPublicEvent(EventKind::ui, 2, "c"sv);
   emitPublicEvent(EventKind::history, 2, "d"sv);
}

PSIBASE_DISPATCH(UiEmitter)
