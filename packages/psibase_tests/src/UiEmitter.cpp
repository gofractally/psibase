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

void UiEmitter::typed(std::vector<AccountNumber> audience, std::string text)
{
   if (audience.empty())
      emitPublicUi(Note{std::move(text)});
   else
      emitUi(Note{std::move(text)}, audience);
}

PSIBASE_DISPATCH(UiEmitter)
