#include <psibase/api.hpp>

#include <psibase/Rpc.hpp>
#include <psibase/SocketInfo.hpp>
#include <psibase/UiEvent.hpp>

using namespace psibase;

namespace
{
   template <typename... T>
   std::int32_t socketOpenImpl(T&&... t)
   {
      auto args = psio::to_pssz(std::tie(t...));
      if (auto res = raw::socketOpen(args.data(), args.size()); res >= 0)
      {
         return res;
      }
      else
      {
         errno = -res;
         return -1;
      }
   }
}  // namespace

std::int32_t psibase::socketOpen(const HttpRequest& request)
{
   return socketOpenImpl(request);
}

std::int32_t psibase::socketOpen(const HttpRequest& request, const std::optional<TLSInfo>& tls)
{
   return socketOpenImpl(request, tls);
}

std::int32_t psibase::socketOpen(const HttpRequest&                   request,
                                 const std::optional<TLSInfo>&        tls,
                                 const std::optional<SocketEndpoint>& endpoint)
{
   return socketOpenImpl(request, tls, endpoint);
}

namespace
{
   void emit(EventKind kind, std::uint64_t type, EventAudience audience, std::span<const char> data)
   {
      // TODO (gofractally/psibase#2311): zero-copy emit. This builds the
      // body, copies it into the event, and packs the event: two encodes
      // and several allocations per emit, in the service. The event is
      // bounded (maxUiEventSize), so it can be written once into a buffer
      // on the stack: the fixed parts in place, the arguments packed
      // straight after them (psio::nested_of, "Packing in place" in
      // pssz.hpp), then one emitEvent. The typed front end
      // (`emit().ui(audience).someEvent(args...)`, the event bit taken from
      // the event's position in the service's event list) belongs with it,
      // and so does the Rust equivalent, which does not exist yet.
      //
      // The node writes the service and the kind bits; what is put there
      // is not used.
      UiEvent event{
          .audience = std::move(audience),
          .body     = psio::nested<UiEventBody>::from(
              UiEventBody{AccountNumber{}, type, {data.begin(), data.end()}}),
      };
      auto packed = psio::to_pssz(event);
      raw::emitEvent(static_cast<std::uint32_t>(kind), packed.data(), packed.size());
   }
}  // namespace

void psibase::emitEvent(EventKind                      kind,
                        std::uint64_t                  type,
                        std::span<const AccountNumber> readers,
                        std::span<const char>          data)
{
   emit(kind, type, EventReaders{{readers.begin(), readers.end()}}, data);
}

void psibase::emitPublicEvent(EventKind kind, std::uint64_t type, std::span<const char> data)
{
   emit(kind, type, EventKey{}, data);
}

void psibase::emitUiEvent(std::uint64_t                  type,
                          std::span<const AccountNumber> audience,
                          std::span<const char>          data)
{
   emitEvent(EventKind::ui, type, audience, data);
}

void psibase::emitUiEventNotify(std::uint64_t                  type,
                                std::span<const AccountNumber> audience,
                                std::span<const char>          data,
                                unsigned                       soon)
{
   // What the Rust SDK's emit_ui_event_notify refuses, in its order and
   // its words (rust/psibase/src/history_event.rs). The type first: one
   // that already has a bit of the top byte would be ORed with the mark
   // into another step.
   check(type != 0 && (type & (type - 1)) == 0 && (type & eventKindBits) == 0,
         "a UI event's type is one bit of the low 56: which of the service's events it is");
   check(audience.size() <= maxUiEventAudience,
         "a UI event names at most 64 accounts: emit it once for each 64 of its readers");
   check(data.size() <= maxUiEventData, "event too large: a UI event carries at most 2048 bytes");
   check(soon <= 15, "a UI event's how-soon step is 0 to 15");
   emitEvent(EventKind::ui, type | eventMark(soon), audience, data);
}

void psibase::emitPublicUiEvent(std::uint64_t type, std::span<const char> data)
{
   emitPublicEvent(EventKind::ui, type, data);
}
