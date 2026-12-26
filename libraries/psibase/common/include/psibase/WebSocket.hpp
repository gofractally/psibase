#pragma once

#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <psio/annotate.hpp>
#include <span>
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
      /// The node refuses, and the call aborts, in these words
      /// (`closePayloadRefusal`). The checks are made in this order and
      /// the first that fails is the one said:
      /// - a payload of fewer than 2 bytes: `closePayloadHasNoCode`;
      /// - a code outside 4000 to 4999, the range a protocol leaves to
      ///   those who use it: `closeCodeIsNotAServices`;
      /// - a reason of more than 123 bytes, or one that is not UTF-8:
      ///   `closeReasonIsNotText`.
      ///
      /// THE PAYLOAD'S FORM IS CHECKED AT THE CALL: in `socketSend` itself,
      /// once the caller is known to be one that may send, and before the
      /// socket is looked at. So the caller is told whatever the socket is
      /// and whichever thread has it, and also when the send is one the
      /// node holds until its block is the head. (For any OTHER flag a
      /// socket does not take, a send that was held is refused only when
      /// it is let go, and that refusal reaches no service.)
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
      ///
      /// The two node programs do the same in this: a payload of the wrong
      /// form fails the call, with the cause `argument`, in the same three
      /// sentences checked in the same order; a payload given after the
      /// close was asked is checked and not kept; a close the node forces
      /// without a code of its own, and the node's stop, carry what the
      /// service gave, else 1000; and a close of the node's own carries
      /// the node's code and reason.
      ///
      /// THEY DIFFER IN THREE NARROW ORDERS OF EVENTS. The list above is
      /// what the node program written in C++ does in each of them; the
      /// one written in Rust does this:
      /// (a) The node sets a code of its own AFTER the service's close
      ///     was asked and before the frame is written. C++ writes the
      ///     node's code. The Rust connection takes no further command
      ///     once it is closing: it writes what the service gave, else
      ///     1000, and sets the close no limit of time, which a close of
      ///     the node's own has.
      /// (b) The node stops after it has set a code of its own for a
      ///     socket and before that socket's connection has taken it.
      ///     C++ writes the node's code. Rust writes what the service
      ///     gave, else 1000.
      /// (c) The node stops while messages the socket had accepted wait
      ///     to be written. C++ writes them and then the close frame.
      ///     Rust writes the close frame at once, and they are not sent.
      ///     (This was so before a service could give a payload.)
      /// A fourth difference, what becomes of a socket whose service
      /// failed on a message, is gofractally/psibase#3392.
      ///
      /// A SOCKET THAT IS NO WEBSOCKET, sent this flag and a payload of
      /// the right form: what becomes of the send is that kind of
      /// socket's to say, as for every flag, and the kinds do not say
      /// the same. In both node programs:
      /// - the socket of an HTTP request refuses the flag in its own
      ///   words, and the socket of a request the node made itself
      ///   refuses every send;
      /// - two kinds take no notice of a send's flags at all, so nothing
      ///   is refused there: the log's socket reads the bytes as a log
      ///   message, and the producers' socket (0) sends them to the
      ///   producers.
      /// Where a socket refuses, the node program written in C++ fails
      /// the call (but for a send it holds for a block, above). The one
      /// written in Rust fails the call for a socket of the calling
      /// thread; for a socket of another thread the call answers 0 and
      /// the refusal is a line in that thread's log
      /// (rust/node/psinode-native/src/socket.rs, `Sockets::send`).
      /// x-http lets no service get that far: its `send` takes a
      /// WebSocket only.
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

   /// The code in a close frame's payload of at least 2 bytes
   inline std::uint16_t closeCodeOf(std::span<const char> payload)
   {
      return static_cast<std::uint16_t>((static_cast<unsigned char>(payload[0]) << 8) |
                                        static_cast<unsigned char>(payload[1]));
   }

   /// The words the node refuses `payload` in, as the payload a service
   /// gives its socket's close frame; no words when the node takes it. The
   /// three checks in their order: length, code, reason. It reads nothing
   /// but the payload: the node calls it where `socketSend` is entered and
   /// again where a socket keeps a payload, and a service's test can ask
   /// it what the node will say.
   inline std::string_view closePayloadRefusal(std::span<const char> payload)
   {
      if (payload.size() < 2)
         return closePayloadHasNoCode;
      const auto code = closeCodeOf(payload);
      if (code < minServiceCloseCode || code > maxServiceCloseCode)
         return closeCodeIsNotAServices;
      const auto reason = payload.subspan(2);
      if (reason.size() > maxCloseReason || !psio::utf8_spec::validate(reason).ok())
         return closeReasonIsNotText;
      return {};
   }
}  // namespace psibase
