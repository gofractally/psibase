#pragma once

#include <boost/asio/steady_timer.hpp>
#include <boost/beast/core/flat_buffer.hpp>
#include <boost/beast/websocket/rfc6455.hpp>
#include <atomic>
#include <memory>
#include <mutex>
#include <optional>
#include <psibase/HealthSampler.hpp>

namespace psibase::http
{

   // A subscriber of the health stream (`/native/admin/health/stream`,
   // gofractally/psibase#2396; doc/node-files/health-ring.md, "The
   // stream"). The connection is the node's own: no service holds it and it
   // is not in the socket set.
   //
   // The sampler thread hands it frames (health::Sink). Nobody waits for
   // the client: a frame is put in this connection's queue at once, or
   // refused because the client is too far behind (frames already wait and
   // either they and this one are more than 4 MiB, or nothing has been
   // written for 5 seconds). The sampler then closes it: what waits is
   // dropped and the connection is closed with 1008 "too slow"; if the peer
   // does not take the close within a second its transport is ended.
   //
   // Messages the client sends are read and dropped.
   template <typename StreamType>
   class websocket_health_session : public health::Sink,
                                    public std::enable_shared_from_this<
                                        websocket_health_session<StreamType>>
   {
     public:
      explicit websocket_health_session(StreamType&& stream);
      ~websocket_health_session();
      // Starts reading and gives the session to the sampler, which sends
      // the backfill and what follows
      static void run(std::shared_ptr<websocket_health_session>&& self, health::Service& service);

      // health::Sink, called on the sampler thread
      bool frame(const health::Frame& data) override;
      void close(const char* reason) override;
      bool alive() const override;

      // The server is shutting down
      static void close(std::shared_ptr<websocket_health_session>&& self, bool restart);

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
      static void   read(std::shared_ptr<websocket_health_session>&& self);
      static void   write(std::shared_ptr<websocket_health_session>&& self);
      void          startClose(boost::beast::websocket::close_reason reason);
      void          endTransport();
      std::uint64_t nowMs() const;

      // The connection's strand runs everything that touches the stream
      StreamType                stream;
      boost::beast::flat_buffer buffer;
      std::optional<boost::asio::steady_timer> closeTimer;
      // Under the mutex: the sampler thread queues, the strand writes
      std::mutex          mutex;
      health::StreamQueue queue;
      bool                writing = false;
      std::atomic<State>  state{State::open};
   };
}  // namespace psibase::http
