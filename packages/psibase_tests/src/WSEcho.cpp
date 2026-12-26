#include <psibase/Service.hpp>
#include <psibase/WebSocket.hpp>
#include <psibase/dispatch.hpp>
#include <services/local/XHttp.hpp>

// `/echo`: a socket that is sent back every message it sends.
//
// `/closing`: a socket that is closed by what it sends, for the tests of
// the payload a service gives its socket's close frame
// (psibase/WebSocket.hpp, WebSocketFlags::close). Each message is answered
// with the text "closing", and then:
// - a binary message is given to the node, as it came, as the payload of
//   the socket's close frame: the node takes it or refuses it;
// - a text message has two payloads given in turn, (4000, "first") and
//   (4999, the text): the second is what the frame carries.
struct WSEcho : psibase::Service
{
   static constexpr auto service = psibase::AccountNumber{"x-echo"};
   void recv(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags);
   void closing(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags);
   void close(std::int32_t socket);
   std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest        request,
                                              std::optional<std::int32_t> socket);
};
PSIO_REFLECT(WSEcho,
             method(recv, socket, data, flags),
             method(closing, socket, data, flags),
             method(close, socket),
             method(serveSys, request, socket))

using namespace psibase;
using namespace LocalService;

std::optional<HttpReply> WSEcho::serveSys(HttpRequest request, std::optional<std::int32_t> socket)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto target = request.path();
   if (target == "/echo" || target == "/closing")
   {
      if (auto reply = webSocketHandshake(request))
      {
         to<XHttp>().accept(*socket, *reply);
         to<XHttp>().setCallback(*socket, MethodNumber{target == "/echo" ? "recv" : "closing"},
                                 MethodNumber{"close"});
      }
      else
      {
         std::string msg = std::string{target} + " is a websocket endpoint";
         return HttpReply{
             .status      = HttpStatus::upgradeRequired,
             .contentType = "application/html",
             .body{msg.begin(), msg.end()},
             .headers = {{"Upgrade", "websocket"}},
         };
      }
   }
   return {};
}

void WSEcho::close(std::int32_t socket) {}

void WSEcho::recv(std::int32_t                        socket,
                  psio::pssz_view<std::vector<char>> data,
                  std::uint32_t                       flags)
{
   check(getSender() == XHttp::service, "Wrong sender");
   to<XHttp>().send(socket, data, flags);
}

void WSEcho::closing(std::int32_t                       socket,
                     psio::pssz_view<std::vector<char>> data,
                     std::uint32_t                      flags)
{
   check(getSender() == XHttp::service, "Wrong sender");
   // A message the socket accepts before it is closed: the client is sent
   // it ahead of the close frame
   std::string_view said = "closing";
   to<XHttp>().send(socket, std::vector<char>(said.begin(), said.end()), WebSocketFlags::text);
   if (flags == WebSocketFlags::text)
   {
      std::span<const char> text = data;
      to<XHttp>().send(socket, closePayload(4000, "first"), WebSocketFlags::close);
      to<XHttp>().send(socket, closePayload(4999, std::string_view{text.data(), text.size()}),
                       WebSocketFlags::close);
   }
   else
      to<XHttp>().send(socket, data, WebSocketFlags::close);
}

PSIBASE_DISPATCH(WSEcho)
