#pragma once

#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <string_view>
#include <vector>

namespace psibase
{
   bool isWebSocketHandshake(const HttpRequest& request);
   bool isWebSocketHandshake(const HttpReply& reply);
   bool isWebSocketHandshake(const HttpRequest& request, const HttpReply& reply);
   std::optional<HttpReply> webSocketHandshake(const HttpRequest& request);
   std::string              randomWebSocketKey();

   struct WebSocketFlags
   {
      static constexpr std::uint32_t continuation = 0;
      static constexpr std::uint32_t text         = 1;
      static constexpr std::uint32_t binary       = 2;
      /// THE PAYLOAD OF THE SOCKET'S CLOSE FRAME. `socketSend(fd, payload,
      /// close)` on a WebSocket sends nothing: it says what the frame that
      /// closes this socket is to carry. The payload is the frame's own
      /// (RFC 6455, 5.5.1): the code in 2 bytes, the high byte first, then
      /// the reason, at most 123 bytes of UTF-8 (`closePayload`). The node
      /// keeps it and does nothing else; the socket is closed as it ever
      /// is (x-http: `send` with this flag does both).
      ///
      /// The node refuses, and the call aborts, in these words. The checks
      /// are made in this order and the first that fails is the one said:
      /// - a payload of fewer than 2 bytes: `closePayloadHasNoCode`;
      /// - a code outside 4000 to 4999, the range a protocol leaves to
      ///   those who use it: `closeCodeIsNotAServices`;
      /// - a reason of more than 123 bytes, or one that is not UTF-8:
      ///   `closeReasonIsNotText`.
      ///
      /// What the client is sent:
      /// - the node's own code and reason where the node has set them by
      ///   the time the frame is written (a subscriber that is too slow,
      ///   1008; one too many, 1013), whether before the service gave its
      ///   payload or after;
      /// - else what the service gave, also when it is the node that asks
      ///   for the close and has no code of its own;
      /// - else 1000 and no reason.
      /// - A second payload replaces the first.
      /// - A payload given after the socket's close was asked (the node
      ///   has told the socket to close: the run that closed it has ended,
      ///   or the node closes it for its own reasons) is checked like any
      ///   other and NOT KEPT. A service's own close is asked when its run
      ///   ends, so within the run that closes a socket the last payload
      ///   is the one written.
      /// - Every message the socket had accepted is written before the
      ///   close frame, as for any close.
      static constexpr std::uint32_t close = 8;
      static constexpr std::uint32_t ping  = 9;
      static constexpr std::uint32_t pong  = 10;
   };

   /// The codes a service may close a socket with
   inline constexpr std::uint16_t minServiceCloseCode = 4000;
   inline constexpr std::uint16_t maxServiceCloseCode = 4999;
   /// The most bytes of reason a close frame holds
   inline constexpr std::size_t maxCloseReason = 123;

   /// What the node says of a close frame's payload it does not take. The
   /// same words in both node programs.
   inline constexpr std::string_view closePayloadHasNoCode =
       "a close frame's payload starts with its 2-byte code";
   inline constexpr std::string_view closeCodeIsNotAServices =
       "a service's close code is 4000 to 4999";
   inline constexpr std::string_view closeReasonIsNotText =
       "a close frame's reason is at most 123 bytes of UTF-8";

   /// The payload of a close frame with this code and reason, for a send
   /// with `WebSocketFlags::close`. No caller writes the two bytes itself.
   inline std::vector<char> closePayload(std::uint16_t code, std::string_view reason)
   {
      std::vector<char> result;
      result.reserve(2 + reason.size());
      result.push_back(static_cast<char>(code >> 8));
      result.push_back(static_cast<char>(code & 0xff));
      result.insert(result.end(), reason.begin(), reason.end());
      return result;
   }
}  // namespace psibase
