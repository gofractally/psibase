#pragma once

#include "websocket_delta_stream_session.hpp"

#include <boost/asio/buffer.hpp>
#include <boost/asio/dispatch.hpp>
#include <boost/asio/post.hpp>
#include <boost/beast/core/buffers_to_string.hpp>
#include <boost/beast/core/stream_traits.hpp>
#include <cstddef>
#include <exception>
#include <psibase/HealthCounters.hpp>
#include <system_error>
#include <thread>

namespace psibase::http
{

   template <typename StreamType>
   websocket_delta_stream_session<StreamType>::websocket_delta_stream_session(
       StreamType&&                               stream,
       std::shared_ptr<const delta_stream_config> config)
       : stream(std::move(stream)), config(std::move(config))
   {
      // Node-local statistics: still one of the node's open connections
      health::connectionOpened();
   }

   template <typename StreamType>
   websocket_delta_stream_session<StreamType>::~websocket_delta_stream_session()
   {
      health::connectionClosed();
   }

   template <typename StreamType>
   void websocket_delta_stream_session<StreamType>::run(
       std::shared_ptr<websocket_delta_stream_session>&& self)
   {
      self->stream.binary(true);
      // (a delta is one message and one frame, as the Rust node sends it)
      self->stream.auto_fragment(false);
      // (what a joiner sends is one short text)
      self->stream.read_message_max(64 * 1024);
      read(std::move(self));
   }

   template <typename StreamType>
   void websocket_delta_stream_session<StreamType>::read(
       std::shared_ptr<websocket_delta_stream_session>&& self)
   {
      auto p = self.get();
      p->buffer.clear();
      p->stream.async_read(
          p->buffer,
          [self = std::move(self)](const std::error_code& ec, std::size_t) mutable
          {
             if (ec)
             {
                // Closed by the joiner, by the node, or cut
                {
                   std::lock_guard l{self->mutex};
                   self->state = State::gone;
                   self->queue.clear();
                }
                self->room.notify_all();
                if (self->closeTimer)
                   self->closeTimer->cancel();
                return;
             }
             if (self->stream.got_text())
                self->request(boost::beast::buffers_to_string(self->buffer.data()));
             // (a binary message of a joiner is dropped)
             read(std::move(self));
          });
   }

   template <typename StreamType>
   void websocket_delta_stream_session<StreamType>::request(std::string text)
   {
      {
         std::lock_guard l{mutex};
         if (state != State::open)
            return;
      }
      if (begun)
         return refuse("the stream has begun");
      delta_stream_config::run_type source;
      try
      {
         source = config->open(text);
      }
      catch (std::exception& e)
      {
         return refuse(e.what());
      }
      begun = true;
      bool taken = false;
      try
      {
         taken = config->threads->run(
             [self = this->shared_from_this(), source = std::move(source)]() mutable
             {
                try
                {
                   source([&](std::vector<unsigned char> frame)
                          { return self->put(std::move(frame)); },
                          [&] { return self->alive(); });
                }
                catch (...)
                {
                   // (a stream says what failed in its own last message;
                   // nothing more can be said here)
                }
                // (the stream's handle of the database goes on its thread)
                source = {};
                // The connection is let go of on its strand, where
                // everything else of it happens.
                auto p = self.get();
                boost::asio::post(p->stream.get_executor(), [self = std::move(self)] {});
             });
      }
      catch (std::exception& e)
      {
         return refuse(e.what());
      }
      if (!taken)
         refuse("the node is stopping");
   }

   template <typename StreamType>
   bool websocket_delta_stream_session<StreamType>::alive()
   {
      if (config->threads->stopped())
         return false;
      std::lock_guard l{mutex};
      return state == State::open;
   }

   template <typename StreamType>
   bool websocket_delta_stream_session<StreamType>::put(std::vector<unsigned char> frame)
   {
      bool start = false;
      {
         std::unique_lock l{mutex};
         // (the server that stops does not rely on this connection's
         // strand still running: the thread looks for itself)
         while (!room.wait_for(l, std::chrono::milliseconds(100), [&]
                               {
                                  return state != State::open ||
                                         queue.size() + (writing ? 1 : 0) < config->outbox;
                               }))
            if (config->threads->stopped())
               return false;
         if (state != State::open || config->threads->stopped())
            return false;
         queue.push_back(std::move(frame));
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

   // On the strand
   template <typename StreamType>
   void websocket_delta_stream_session<StreamType>::write(
       std::shared_ptr<websocket_delta_stream_session>&& self)
   {
      {
         std::lock_guard l{self->mutex};
         if (self->state != State::open || self->queue.empty())
         {
            self->writing = false;
            self->current = {};
            self->room.notify_all();
            return;
         }
         self->current = std::move(self->queue.front());
         self->queue.pop_front();
      }
      auto p = self.get();
      p->stream.async_write(
          boost::asio::buffer(p->current.data(), p->current.size()),
          [self = std::move(self)](const std::error_code& ec, std::size_t) mutable
          {
             if (ec)
             {
                // The connection has ended, or the node ended it
                {
                   std::lock_guard l{self->mutex};
                   if (self->state == State::open)
                      self->state = State::gone;
                   self->queue.clear();
                   self->writing = false;
                   self->current = {};
                }
                self->room.notify_all();
                return;
             }
             self->room.notify_all();
             write(std::move(self));
          });
   }

   template <typename StreamType>
   void websocket_delta_stream_session<StreamType>::endTransport()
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
   void websocket_delta_stream_session<StreamType>::startClose(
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
             bool gone;
             {
                std::lock_guard l{self->mutex};
                gone = self->state == State::gone;
             }
             if (!gone)
                self->endTransport();
          });
      stream.async_close(reason, [self](const std::error_code&) {});
   }

   // On the strand
   template <typename StreamType>
   void websocket_delta_stream_session<StreamType>::refuse(std::string reason)
   {
      {
         std::lock_guard l{mutex};
         if (state != State::open)
            return;
         state = State::closing;
         // What the connection has not taken yet goes at once
         queue.clear();
      }
      room.notify_all();
      // (a close frame's reason is 123 bytes at most; text is cut at a
      // character)
      std::size_t end = std::min<std::size_t>(reason.size(), 120);
      while (end > 0 && end < reason.size() && (static_cast<unsigned char>(reason[end]) & 0xC0) == 0x80)
         --end;
      reason.resize(end);
      startClose(boost::beast::websocket::close_reason{
          boost::beast::websocket::close_code::policy_error, reason});
   }

   template <typename StreamType>
   void websocket_delta_stream_session<StreamType>::close(
       std::shared_ptr<websocket_delta_stream_session>&& self,
       bool                                              restart)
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
                if (self->state != State::open)
                   return;
                self->state = State::closing;
                self->queue.clear();
             }
             self->room.notify_all();
             self->startClose(boost::beast::websocket::close_reason{
                 restart ? boost::beast::websocket::close_code::service_restart
                         : boost::beast::websocket::close_code::going_away});
          });
   }
}  // namespace psibase::http
