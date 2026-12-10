#pragma once

#include <boost/asio/steady_timer.hpp>
#include <boost/beast/core/flat_buffer.hpp>
#include <boost/beast/websocket/rfc6455.hpp>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <memory>
#include <mutex>
#include <optional>
#include <psibase/http.hpp>
#include <string>
#include <vector>

namespace psibase::http
{

   // A joiner's connection to the stream of state deltas
   // (/native/admin/rs/state-delta-stream; doc/consensus/state-deltas.md,
   // "The stream"). The connection is the node's own: no service holds it
   // and it is not in the socket set.
   //
   // The joiner sends one text message, its request. A message that is
   // not a request, or a second one, closes the connection with 1008 and
   // the reason (120 bytes of it at most); binary messages are dropped.
   // The node then sends binary messages, each one frame, and nothing
   // after the stream's last: the joiner closes.
   //
   // Who waits for whom. The stream has a thread of its own, which reads
   // the block log and the delta files (delta_stream_config::open) and
   // hands each message to this connection. It waits while the connection
   // holds `outbox` messages that are not written yet, the one being
   // written among them. A joiner that does not read holds at most that
   // many messages of the node's memory, one more in the hands of its
   // thread, and a thread that sleeps; nothing else of the node waits for
   // it. The thread ends when the stream has ended or the connection has.
   template <typename StreamType>
   class websocket_delta_stream_session
       : public std::enable_shared_from_this<websocket_delta_stream_session<StreamType>>
   {
     public:
      websocket_delta_stream_session(StreamType&&                               stream,
                                     std::shared_ptr<const delta_stream_config> config);
      ~websocket_delta_stream_session();
      // Starts reading: the request comes first
      static void run(std::shared_ptr<websocket_delta_stream_session>&& self);

      // The server is shutting down
      static void close(std::shared_ptr<websocket_delta_stream_session>&& self, bool restart);

      // How long a connection the node has ended may take to close before
      // its transport is ended
      static constexpr std::chrono::milliseconds closeDeadline{1000};

     private:
      enum class State : int
      {
         open,
         // The node is closing it
         closing,
         // The connection has ended
         gone,
      };
      static void read(std::shared_ptr<websocket_delta_stream_session>&& self);
      static void write(std::shared_ptr<websocket_delta_stream_session>&& self);
      // On the connection's strand: the joiner's text message
      void request(std::string text);
      // On the stream's thread
      bool put(std::vector<unsigned char> frame);
      bool alive();
      // On the strand
      void refuse(std::string reason);
      void startClose(boost::beast::websocket::close_reason reason);
      void endTransport();

      // The connection's strand runs everything that touches the stream
      StreamType                                 stream;
      boost::beast::flat_buffer                  buffer;
      std::shared_ptr<const delta_stream_config> config;
      std::optional<boost::asio::steady_timer>   closeTimer;
      // Only the strand: a request has come
      bool begun = false;
      // Under the mutex: the stream's thread queues, the strand writes
      std::mutex                             mutex;
      std::condition_variable                room;
      std::deque<std::vector<unsigned char>> queue;
      // The message being written; the strand's alone while `writing`
      std::vector<unsigned char> current;
      bool                       writing = false;
      State                      state   = State::open;
   };
}  // namespace psibase::http
