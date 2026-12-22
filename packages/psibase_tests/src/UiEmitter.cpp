#include <services/test/UiEmitter.hpp>

#include <psibase/dispatch.hpp>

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

void UiEmitter::notify(std::uint8_t bit, std::vector<AccountNumber> audience, std::uint8_t soon)
{
   using namespace std::string_view_literals;
   const auto type = std::uint64_t{1} << bit;
   // (The SDK's emit goes first: what it refuses, it refuses in its own
   // words, before eventMark is asked for a step there is not.)
   emitUiEventNotify(type, audience, "named"sv, soon);
   const auto mark = eventMark(soon);
   emitPublicEvent(EventKind::ui, type | mark, "public"sv);
   emitEvent(EventKind::ui, type | (mark & eventSoonBits), audience, "soon only"sv);
   emitEvent(EventKind::ui, type | eventSpareBit, audience, "spare"sv);
   emitEvent(EventKind::history, type | mark, audience, "history"sv);
}

PSIBASE_DISPATCH(UiEmitter)
