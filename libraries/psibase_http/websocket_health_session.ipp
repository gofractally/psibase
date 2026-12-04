#pragma once

#include "websocket_health_session.hpp"

#include <boost/asio/buffer.hpp>
#include <boost/asio/dispatch.hpp>
#include <boost/asio/post.hpp>
#include <boost/beast/core/stream_traits.hpp>
#include <chrono>
#include <cstddef>
#include <psibase/HealthCounters.hpp>
#include <system_error>

namespace psibase::http
{

   template <typename StreamType>
   websocket_health_session<StreamType>::websocket_health_session(StreamType&& stream)
       : stream(std::move(stream))
   {
      // Node-local statistics: still one of the node's open connections
      health::connectionOpened();
   }

   template <typename StreamType>
   websocket_health_session<StreamType>::~websocket_health_session()
   {
      health::connectionClosed();
   }

   template <typename StreamType>
   std::uint64_t websocket_health_session<StreamType>::nowMs() const
   {
      return static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
                                            std::chrono::steady_clock::now().time_since_epoch())
                                            .count());
   }

   template <typename StreamType>
   void websocket_health_session<StreamType>::run(std::shared_ptr<websocket_health_session>&& self,
                                                  health::Service& service)
   {
      self->stream.binary(true);
      read(std::shared_ptr(self));
      // Frames wait in the queue until the strand writes them
      service.subscribe(std::move(self));
   }

   template <typename StreamType>
   bool websocket_health_session<StreamType>::frame(const health::Frame& data)
   {
      bool start = false;
      {
         std::lock_guard l{mutex};
         if (state.load(std::memory_order_relaxed) != State::open)
            return false;
         if (!queue.offer(data, nowMs()))
            return false;
         if (!writing)
         {
            writing = true;
            start   = true;
         }
      }
      if (start)
         boost::asio::post(stream.get_executor(),
                           [self = this->shared_from_this()]() mutable { write(std::move(self)); });
      return true;
   }

   template <typename StreamType>
   void websocket_health_session<StreamType>::write(std::shared_ptr<websocket_health_session>&& self)
   {
      health::Frame front;
      {
         std::lock_guard l{self->mutex};
         if (self->state.load(std::memory_order_relaxed) == State::open)
            front = self->queue.front();
         if (!front)
         {
            self->writing = false;
            return;
         }
      }
      auto p = self.get();
      p->stream.async_write(
          boost::asio::buffer(front->data(), front->size()),
          [self = std::move(self), front](const std::error_code& ec, std::size_t) mutable
          {
             {
                std::lock_guard l{self->mutex};
                if (ec)
                {
                   // The connection has ended, or the node ended it
                   if (self->state.load(std::memory_order_relaxed) == State::open)
                      self->state.store(State::gone, std::memory_order_relaxed);
                   self->queue.clear();
                   self->writing = false;
                   return;
                }
                // (a close in the meantime has emptied the queue)
                if (self->state.load(std::memory_order_relaxed) == State::open)
                   self->queue.written(self->nowMs());
             }
             write(std::move(self));
          });
   }

   template <typename StreamType>
   void websocket_health_session<StreamType>::read(std::shared_ptr<websocket_health_session>&& self)
   {
      auto p = self.get();
      p->buffer.clear();
      p->stream.async_read(p->buffer,
                           [self = std::move(self)](const std::error_code& ec, std::size_t) mutable
                           {
                              if (ec)
                              {
                                 // Closed by the client, by the node, or cut
                                 std::lock_guard l{self->mutex};
                                 self->state.store(State::gone, std::memory_order_relaxed);
                                 self->queue.clear();
                                 if (self->closeTimer)
                                    self->closeTimer->cancel();
                                 return;
                              }
                              // Messages a client sends are ignored
                              read(std::move(self));
                           });
   }

   template <typename StreamType>
   bool websocket_health_session<StreamType>::alive() const
   {
      return state.load(std::memory_order_relaxed) == State::open;
   }

   template <typename StreamType>
   void websocket_health_session<StreamType>::endTransport()
   {
      auto&                     lowest = boost::beast::get_lowest_layer(stream);
      boost::system::error_code ignored;
      if constexpr (requires { lowest.socket().close(ignored); })
         lowest.socket().close(ignored);
      else
         lowest.close(ignored);
   }

   // On the strand
   template <typename StreamType>
   void websocket_health_session<StreamType>::startClose(
       boost::beast::websocket::close_reason reason)
   {
      auto self = this->shared_from_this();
      // A close waits for the write in flight and then for the peer to
      // answer the close frame. A peer that does not read does neither: so
      // the connection is ended on a deadline whatever the peer does.
      closeTimer.emplace(stream.get_executor());
      closeTimer->expires_after(closeDeadline);
      closeTimer->async_wait(
          [self](const std::error_code& ec)
          {
             if (ec)
                return;
             if (self->state.load(std::memory_order_relaxed) != State::gone)
                self->endTransport();
          });
      stream.async_close(reason, [self](const std::error_code&) {});
   }

   template <typename StreamType>
   void websocket_health_session<StreamType>::close(const char* reason)
   {
      {
         std::lock_guard l{mutex};
         if (state.load(std::memory_order_relaxed) != State::open)
            return;
         state.store(State::closing, std::memory_order_relaxed);
         // What the connection has not taken yet goes at once
         queue.clear();
      }
      boost::asio::post(stream.get_executor(),
                        [self = this->shared_from_this(), reason]
                        {
                           self->startClose(boost::beast::websocket::close_reason{
                               boost::beast::websocket::close_code::policy_error, reason});
                        });
   }

   template <typename StreamType>
   void websocket_health_session<StreamType>::close(std::shared_ptr<websocket_health_session>&& self,
                                                    bool restart)
   {
      if (!self)
         return;
      auto p = self.get();
      boost::asio::dispatch(
          p->stream.get_executor(),
          [restart, self = std::move(self)]() mutable
          {
             {
                std::lock_guard l{self->mutex};
                if (self->state.load(std::memory_order_relaxed) != State::open)
                   return;
                self->state.store(State::closing, std::memory_order_relaxed);
                self->queue.clear();
             }
             self->startClose(boost::beast::websocket::close_reason{
                 restart ? boost::beast::websocket::close_code::service_restart
                         : boost::beast::websocket::close_code::going_away});
          });
   }
}  // namespace psibase::http
