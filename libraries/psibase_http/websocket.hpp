#pragma once

#include <boost/asio/buffer.hpp>
#include <boost/asio/dispatch.hpp>
#include <boost/asio/post.hpp>
#include <boost/asio/steady_timer.hpp>
#include <boost/beast/core/flat_buffer.hpp>
#include <boost/beast/core/stream_traits.hpp>
#include <boost/beast/websocket/error.hpp>
#include <boost/beast/websocket/rfc6455.hpp>
#include <deque>
#include <memory>
#include <mutex>
#include <optional>
#include <psibase/BlockContext.hpp>
#include <psibase/Socket.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/UiEvents.hpp>
#include <array>
#include <optional>
#include <psibase/UsageMeter.hpp>
#include <psibase/WebSocket.hpp>
#include <psibase/db.hpp>
#include <psibase/peer_manager.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/finally.hpp>
#include <psio/annotate.hpp>
#include <span>
#include <string>
#include "close.hpp"
#include "server_state.hpp"

namespace psibase::http
{

   struct WebSocket;

   struct WebSocketImplBase
   {
      virtual ~WebSocketImplBase()                                          = default;
      virtual void startWrite(std::shared_ptr<WebSocket>&&)                 = 0;
      virtual void startRead(std::shared_ptr<WebSocket>&&)                  = 0;
      virtual void close(std::shared_ptr<WebSocket>&&        self,
                         boost::beast::websocket::close_code code =
                             boost::beast::websocket::close_code::normal)   = 0;
      virtual void onLock(CloseLock&& l, std::shared_ptr<WebSocket>&& self) = 0;
      // The socket only answers queries from now on: it is closed when it
      // has asked nothing for a while, or has been so for long enough
      virtual void startAnswerOnly(std::shared_ptr<WebSocket>&& self) = 0;
      // The node has decided to end the connection, whatever its peer
      // does: if it is not closed within the deadline, its transport is
      // ended
      virtual void startCloseDeadline(std::shared_ptr<WebSocket>&& self) = 0;
   };

   struct WebSocket : AutoCloseSocket,
                      net::connection_base,
                      UiEventSink,
                      std::enable_shared_from_this<WebSocket>
   {
      enum class P2PState : std::uint8_t
      {
         off,
         reading,
         messageReady,
         running,
      };

      enum class StateType : std::uint8_t
      {
         normal,
         // Close requested while messages were still queued: no new messages
         // are accepted, the queued ones are written, then the close starts.
         draining,
         closing,
         error,
      };
      struct QueueItem
      {
         std::vector<char>                           data;
         std::function<void(const std::error_code&)> callback;
         bool                                        binary = true;
         // Events (gofractally/psibase#2311): instead of `data`, one entry
         // of the socket's own queue: a run of this socket's events in
         // stream memory, for one block and one subscription, and until
         // when it can be copied out. The socket holds nothing of the
         // node's: when it comes to send, it copies the run into its own
         // buffer if it is still there, and is too slow if it is not.
         bool          ui = false;
         UiStreamRun   uiRun;
         BlockNum      uiBlock   = 0;
         std::uint32_t uiSub     = 0;
         std::uint64_t uiExpires = 0;
      };

      // How many such entries a socket may have waiting. An entry is 32
      // bytes and they are allocated as they are queued, so this bounds
      // what a socket that has stopped reading can cost: about half a
      // megabyte. It has to be above what one busy block can bring a
      // socket that reads many services (an entry per run of adjacent
      // events), which is why it is not smaller.
      // TODO: node configuration
      static constexpr std::size_t maxUiPendingEntries = 16384;

      explicit WebSocket(server_state& server, SocketInfo&& info);
      ~WebSocket();
      template <typename I>
      static void setImpl(CloseLock&                   cl,
                          std::shared_ptr<WebSocket>&& self,
                          std::unique_ptr<I>&&         impl)
      {
         I*   ptr = impl.get();
         bool hasMessages;
         {
            std::lock_guard l{self->mutex};
            assert(!self->impl);
            self->impl  = std::move(impl);
            hasMessages = !self->outbox.empty();
         }
         self->server.register_connection(self);
         if (hasMessages)
            ptr->writeLoop(std::shared_ptr{self});
         ptr->readLoop(std::move(self));
      }

      void onClose(const std::optional<std::string>& message) noexcept override
      {
         {
            // The socket's close is asked here, once, however it comes
            // about. What a service gives for the close frame from now on
            // is not kept (keepClosePayload). The state does not say this:
            // it stays normal until the job posted below has run.
            std::lock_guard l{mutex};
            closeAsked = true;
         }
         impl->close(shared_from_this());
      }
      void onLock(CloseLock&& l) override { impl->onLock(std::move(l), shared_from_this()); }
      // THE PAYLOAD OF THIS SOCKET'S CLOSE FRAME, given by the service
      // that owns the socket (a send with WebSocketFlags::close; the
      // contract is beside the flag, in psibase/WebSocket.hpp). It is
      // checked and kept, and nothing else happens: no message is queued
      // and the socket is not closed here. The frame is written when the
      // socket is closed (startClose), after every message the socket has
      // accepted. A second payload replaces the first. The node's own code
      // and reason (uiTooSlow) are written in place of the service's
      // whenever the node has set them by then.
      //
      // The three checks are made in this order, length, code, reason, and
      // the first that fails is the one said. They are made for every
      // payload, also for one that is not kept.
      //
      // A payload given after the socket's close was asked (onClose), or
      // when the socket has failed, is checked and NOT KEPT: what the
      // frame carries is settled when the close is asked, and does not
      // depend on how far the close has come when a late payload arrives.
      void keepClosePayload(std::span<const char> payload)
      {
         if (payload.size() < 2)
            abortMessage(closePayloadHasNoCode);
         const auto code =
             static_cast<std::uint16_t>((static_cast<unsigned char>(payload[0]) << 8) |
                                        static_cast<unsigned char>(payload[1]));
         if (code < minServiceCloseCode || code > maxServiceCloseCode)
            abortMessage(closeCodeIsNotAServices);
         const auto reason = payload.subspan(2);
         if (reason.size() > maxCloseReason || !psio::utf8_spec::validate(reason).ok())
            abortMessage(closeReasonIsNotText);
         std::lock_guard l{mutex};
         if (closeAsked || state != StateType::normal)
            return;
         serviceClose = ServiceClose{code, std::string{reason.begin(), reason.end()}};
      }
      void send(Writer&, std::span<const char> data, std::uint32_t flags) override
      {
         if (flags == WebSocketFlags::close)
         {
            keepClosePayload(data);
            return;
         }
         if (flags != WebSocketFlags::binary && flags != WebSocketFlags::text)
            abortMessage("Invalid websocket flags: " + std::to_string(flags));
         std::vector<char> copy(data.begin(), data.end());
         bool              first;
         {
            std::lock_guard l{mutex};
            if (state != StateType::normal)
               return;
            first = impl && outbox.empty();
            outbox.push_back({.data = std::move(copy), .binary = flags == WebSocketFlags::binary});
         }
         PSIBASE_LOG(logger, debug) << "Sending message: " << data.size() << " bytes";
         if (first)
         {
            impl->startWrite(shared_from_this());
         }
      }
      // ---- UI events: UiEventSink, called on the hub's dispatch thread ----

      // Whoever takes the sink may subscribe it: from here on the hub is
      // told when the socket ends, however it ends and whether or not it
      // was ever sent anything (a subscription made by a query is sent
      // nothing until an event comes)
      std::shared_ptr<UiEventSink> uiEventSink() override
      {
         uiSubscribedOnce.store(true, std::memory_order_relaxed);
         return shared_from_this();
      }
      void                         enqueue(QueueItem&& item)
      {
         bool first;
         {
            std::lock_guard l{mutex};
            if (state != StateType::normal)
               return;
            first = impl && outbox.empty();
            outbox.push_back(std::move(item));
         }
         if (first)
            impl->startWrite(shared_from_this());
      }
      void uiSubscribed(BlockNum after) override
      {
         uiSubscribedOnce.store(true, std::memory_order_relaxed);
         enqueue({.data = psio::to_pssz(EventSocketMessage{EventsSubscribed{after}})});
      }
      bool uiEvents(const UiStreamEvents& events) override
      {
         uiSubscribedOnce.store(true, std::memory_order_relaxed);
         if (events.runs.empty())
            return true;
         if (uiPendingEntries.load(std::memory_order_relaxed) + events.runs.size() >
             maxUiPendingEntries)
            return false;
         uiPendingEntries.fetch_add(events.runs.size(), std::memory_order_relaxed);
         uiStream.store(events.stream, std::memory_order_relaxed);
         bool first;
         {
            std::lock_guard l{mutex};
            if (state != StateType::normal)
               return true;
            first = impl && outbox.empty();
            for (const auto& run : events.runs)
               outbox.push_back({.ui        = true,
                                 .uiRun     = run,
                                 .uiBlock   = events.block,
                                 .uiSub     = events.sub,
                                 .uiExpires = events.expires});
         }
         if (first)
            impl->startWrite(shared_from_this());
         return true;
      }
      void uiGap(std::uint32_t sub, BlockNum oldest) override
      {
         enqueue({.data = psio::to_pssz(EventSocketMessage{EventsGap{sub, oldest}})});
      }
      void uiReset(BlockNum after, bool unsubscribed) override
      {
         if (!unsubscribed)
         {
            enqueue({.data = psio::to_pssz(EventSocketMessage{EventsReset{after}})});
            return;
         }
         uiTooSlow(true, "too slow", "behind");
      }
      std::size_t uiBacklog() const override
      {
         return uiPendingEntries.load(std::memory_order_relaxed);
      }
      // The node has all the subscribers it takes: the connection is
      // closed and told why. The client tries another node, or later.
      // (Every answer that is waiting is still sent before the close.)
      void uiRefusedNow() { uiTooSlow(true, "too many subscribers", "", true); }
      // One subscriber too many. A page's first view comes over this
      // socket, as the answers to its queries: so it is not closed at
      // once but only answers queries (it is not subscribed, and nothing
      // is written for it), and is closed, 1013, when it has asked
      // nothing for a while or has been answer-only for long enough
      // (EventLimits). Unless there are too many of those as well.
      void uiRefused() override
      {
         auto&      limits = eventLimits();
         const auto cap    = limits.maxAnswerOnly.load() ? limits.maxAnswerOnly.load()
                                                         : limits.maxSubscribers.load();
         if (limits.answerOnly.fetch_add(1) >= cap)
         {
            limits.answerOnly.fetch_sub(1);
            uiRefusedNow();
            return;
         }
         uiAnswerOnlyCounted.store(true);
         const auto now = eventClockMs();
         uiAnswerOnlySince.store(now);
         uiLastRequestMs.store(now);
         uiAnswerOnlyFlag.store(true);
         PSIBASE_LOG(logger, info)
             << "One subscriber too many: the connection only answers queries, then closes";
         bool ready;
         {
            std::lock_guard l{mutex};
            ready = impl && state == StateType::normal;
         }
         if (ready)
            impl->startAnswerOnly(shared_from_this());
         else
            uiNoLongerAnswerOnly();
      }
      bool uiAnswerOnly() const override { return uiAnswerOnlyFlag.load(); }
      // The socket has ended, or is ending: it is not counted any more.
      // Exactly once, however it ends.
      void uiNoLongerAnswerOnly()
      {
         if (uiAnswerOnlyCounted.exchange(false))
            eventLimits().answerOnly.fetch_sub(1);
      }
      void uiEnded(BlockNum, const char* why) override { uiTooSlow(true, "too slow", why); }
      // Too far behind: the connection is closed, and what was waiting for
      // it is dropped (all but the message being written, if one is). The
      // client connects again, queries and subscribes again.
      // `writing`: the message at the front is being written and stays;
      // otherwise nothing is in flight and everything goes.
      // `refused`: the connection was not behind, it was one too many:
      // what is waiting for it (the answer to its query, its first view)
      // is still sent, and then it is closed.
      void uiTooSlow(bool        writing = true,
                     const char* reason  = "too slow",
                     const char* why     = "expired",
                     bool        refused = false)
      {
         std::deque<QueueItem> dropped;
         {
            std::lock_guard l{mutex};
            closeReason = reason;
            // The client is told which it was by the code as well: one
            // that is too slow is at fault (1008), one that is refused is
            // to try again later (1013)
            uiCloseCode = refused ? boost::beast::websocket::close_code::try_again_later
                                  : boost::beast::websocket::close_code::policy_error;
            const auto keep = refused ? outbox.size() : writing ? std::size_t{1} : std::size_t{0};
            if (outbox.size() > keep)
            {
               dropped.assign(std::make_move_iterator(outbox.begin() + keep),
                              std::make_move_iterator(outbox.end()));
               outbox.erase(outbox.begin() + keep, outbox.end());
            }
         }
         clearOutbox(std::move(dropped), make_error_code(boost::asio::error::operation_aborted));
         // The log says which it was; the client is told the reason only
         PSIBASE_LOG(logger, info) << "Closing a connection: " << reason
                                   << (why[0] ? " (" : "") << why << (why[0] ? ")" : "");
         uiClosed();
         close(close_code::error);
         // A close waits for the write in flight and then for the peer to
         // answer the close frame. A peer that does not read (which is
         // why it is too slow) does neither: so the connection is ended
         // on a deadline, and what it holds is given back whatever the
         // peer does.
         bool armed;
         {
            std::lock_guard l{mutex};
            armed = !!impl;
         }
         if (armed)
            impl->startCloseDeadline(shared_from_this());
      }
      // For how long a connection the node has ended for being too slow,
      // or one too many, may take to close before its transport is ended
      static constexpr std::chrono::milliseconds uiCloseDeadline{1000};
      // The packed EventsOfBlock for the entries at the front of the queue
      // that are of one block and one subscription: each run is copied out
      // of stream memory into this socket's own buffer, between two looks
      // at the clock (copyRun), and the message is written from there. How
      // many entries went into it is left in `uiWriting`. Nothing: a run
      // was no longer there; the socket is too slow. Only the socket's own
      // executor calls this, for one write at a time.
      std::optional<std::array<boost::asio::const_buffer, 2>> uiMessage()
      {
         std::vector<QueueItem> mine;
         {
            std::lock_guard l{mutex};
            for (const auto& item : outbox)
            {
               if (!item.ui || (!mine.empty() && (item.uiBlock != mine.front().uiBlock ||
                                                  item.uiSub != mine.front().uiSub)))
                  break;
               mine.push_back(item);
            }
         }
         uiWriting = mine.size();
         uiSizes.clear();
         uiBodies.clear();
         auto stream = uiStream.load(std::memory_order_relaxed);
         for (const auto& item : mine)
            if (!stream ||
                !copyRun(*stream, item.uiRun, item.uiExpires, uiScratch, uiSizes, uiBodies))
               return std::nullopt;
         eventsOfBlockHeader(uiPrefix, mine.front().uiBlock, mine.front().uiSub, uiSizes);
         return std::array<boost::asio::const_buffer, 2>{
             boost::asio::const_buffer{uiPrefix.data(), uiPrefix.size()},
             boost::asio::const_buffer{uiBodies.data(), uiBodies.size()}};
      }
      void uiClosed()
      {
         if (uiSubscribedOnce.exchange(false, std::memory_order_relaxed))
            if (auto hub = server.sharedState->uiEvents())
               hub->unsubscribe(this);
         uiNoLongerAnswerOnly();
      }

      void handleMessage(CloseLock&& l, bool binary);
      bool handleP2P();
      void error(const std::error_code& ec)
      {
         StateType oldState;
         {
            std::unique_lock l{mutex};
            oldState = state;
            state    = StateType::error;
            if (readCallback)
            {
               l.unlock();
               auto readCallback  = std::move(this->readCallback);
               this->readCallback = nullptr;
               readCallback(ec, std::vector<char>());
            }
         }
         if (oldState != StateType::error)
         {
            if (ec == make_error_code(boost::beast::websocket::error::closed) ||
                ec == make_error_code(boost::asio::error::eof))
            {
               PSIBASE_LOG(logger, info) << ec.message();
            }
            else
            {
               PSIBASE_LOG(logger, warning) << ec.message();
            }
         }
         uiClosed();
         if (oldState == StateType::normal)
            server.sharedState->sockets()->asyncClose(*this);
      }
      void clearOutbox(std::deque<QueueItem>&& outbox, const std::error_code& ec)
      {
         for (auto& item : outbox)
         {
            if (item.callback)
               item.callback(ec);
         }
      }
      SocketInfo info() const override { return savedInfo; }

      bool supportsP2P() const override { return true; }

      void enableP2P(
          std::function<void(const std::shared_ptr<net::connection_base>&)> callback) override
      {
         {
            std::lock_guard l{mutex};
            if (p2pState != P2PState::off)
            {
               return;
            }
            p2pState = P2PState::reading;
         }
         channel.set("p2p");
         // Usage metering: from here on this is a peer connection, and
         // everything it carries is charged to the peer, by the address of
         // the connection, for as long as the connection lives. That holds
         // even if the peer logged in with an account: in this phase usage
         // is tracked by peer and by account, and a peer is a peer. What the
         // connection cost before this point (the HTTP request that asked
         // for the upgrade) stays where it was charged: the account of the
         // login token, or the address. Connections this node opened get
         // their record here too; they have none until now.
         if (auto meter = server.sharedState->usage(); meter->enabled())
            setUsage(meter->find(UsageIdentity::peer(savedInfo.endpoint)));
         callback(shared_from_this());
      }
      std::shared_ptr<UsageRecord> usageRecord() const override { return usage(); }

      void async_write(std::vector<char>&&                         data,
                       std::function<void(const std::error_code&)> callback) override
      {
         bool        first;
         std::size_t size;
         {
            std::lock_guard l{mutex};
            first = impl && outbox.empty();
            size  = data.size();
            outbox.push_back({std::move(data), std::move(callback)});
         }
         if (first)
         {
            impl->startWrite(shared_from_this());
         }
      }

      void async_read(
          std::function<void(const std::error_code&, std::vector<char>&&)> callback) override
      {
         bool messageReady = false;
         {
            std::lock_guard l{mutex};
            assert(p2pState != P2PState::off);
            if (p2pState == P2PState::messageReady)
            {
               messageReady = true;
               p2pState     = P2PState::running;
            }
            else if (p2pState == P2PState::reading)
            {
               readCallback = std::move(callback);
               return;
            }
         }
         if (messageReady)
         {
            auto      inbuffer = input.cdata();
            std::span msg{static_cast<const char*>(inbuffer.data()), inbuffer.size()};
            auto      data = std::vector(msg.begin(), msg.end());
            input.consume(input.size());
            callback(std::error_code{}, std::move(data));
         }
         else
         {
            readCallback = std::move(callback);
            impl->startRead(shared_from_this());
         }
      }

      using close_code = net::connection_base::close_code;
      static auto translate_close_code(close_code code)
      {
         namespace websocket = boost::beast::websocket;
         switch (code)
         {
            case close_code::normal:
               return websocket::close_code::normal;
            case close_code::duplicate:
               return websocket::close_code::policy_error;
            case close_code::error:
               return websocket::close_code::policy_error;
            case close_code::shutdown:
               return websocket::close_code::going_away;
            case close_code::restart:
               return websocket::close_code::service_restart;
         }
         __builtin_unreachable();
      }

      void close(close_code code) override
      {
         bool needClose = false;
         {
            std::lock_guard l{mutex};
            if (state == StateType::normal)
            {
               needClose = true;
            }
         }
         if (needClose)
         {
            // TODO: propagate code
            server.sharedState->sockets()->asyncClose(*this);
         }
      }

      static void close(std::shared_ptr<WebSocket>&& self, bool restart)
      {
         self->close(restart ? close_code::restart : close_code::shutdown);
      }

      void abandon() noexcept override
      {
         outbox.clear();
         readCallback = nullptr;
      }

      using ChannelAttr = boost::log::attributes::mutable_constant<std::string>;

      ChannelAttr                        channel;
      server_state&                      server;
      // Whether this came from a connection the node accepted (not one it
      // made): counted among the node's open connections
      bool          accepted = false;
      WebSocketInfo savedInfo;
      std::mutex                         mutex;
      std::unique_ptr<WebSocketImplBase> impl;
      std::deque<QueueItem>              outbox;
      boost::beast::flat_buffer          input;
      StateType                          state    = StateType::normal;
      P2PState                           p2pState = P2PState::off;
      // UI events
      std::atomic<bool>                      uiSubscribedOnce{false};
      std::atomic<std::size_t>        uiPendingEntries{0};
      std::atomic<const EventStream*> uiStream{nullptr};
      // The socket's own buffers for the message it is writing; capacity
      // is kept from write to write. Its executor's only.
      std::vector<char>          uiPrefix;
      std::vector<char>          uiScratch;
      std::vector<char>          uiBodies;
      std::vector<std::uint32_t> uiSizes;
      std::size_t                uiWriting = 0;
      // Why the socket is closing, if it has something to say
      // Answer-only (see uiRefused): since when, and when it last asked
      // anything
      std::atomic<bool>          uiAnswerOnlyFlag{false};
      std::atomic<bool>          uiAnswerOnlyCounted{false};
      std::atomic<std::uint64_t> uiAnswerOnlySince{0};
      std::atomic<std::uint64_t> uiLastRequestMs{0};
      std::string closeReason;
      // And the code that goes with it, if the socket has one of its own
      std::optional<boost::beast::websocket::close_code> uiCloseCode;
      // What the service that owns the socket gave for its close frame
      // (keepClosePayload). Guarded by the mutex.
      struct ServiceClose
      {
         std::uint16_t code;
         std::string   reason;
      };
      std::optional<ServiceClose> serviceClose;
      // The socket's close has been asked (onClose): nothing is kept for
      // the close frame any more. Guarded by the mutex.
      bool closeAsked = false;
      //
      std::function<void(const std::error_code&, std::vector<char>&&)> readCallback;
   };

   template <typename Stream>
   struct WebSocketImpl final : WebSocketImplBase
   {
      explicit WebSocketImpl(Stream&& stream) : stream(std::move(stream)) {}
      ~WebSocketImpl() {}
      void startWrite(std::shared_ptr<WebSocket>&& self) override
      {
         boost::asio::dispatch(
             stream.get_executor(), [self = std::move(self)]() mutable
             { static_cast<WebSocketImpl*>(self->impl.get())->writeLoop(std::move(self)); });
      }
      // The close deadline: the connection's own timer, on its own
      // executor like everything else of it
      std::optional<boost::asio::steady_timer> closeDeadlineTimer;
      void startCloseDeadline(std::shared_ptr<WebSocket>&& self) override
      {
         boost::asio::post(
             stream.get_executor(),
             [self = std::move(self)]() mutable
             {
                auto ptr = static_cast<WebSocketImpl*>(self->impl.get());
                // Armed once, at the first decision
                if (ptr->closeDeadlineTimer)
                   return;
                ptr->closeDeadlineTimer.emplace(ptr->stream.get_executor());
                ptr->closeDeadlineTimer->expires_after(WebSocket::uiCloseDeadline);
                ptr->closeDeadlineTimer->async_wait(
                    [self = std::move(self)](const std::error_code& ec) mutable
                    {
                       if (ec)
                          return;
                       {
                          std::lock_guard l{self->mutex};
                          // It closed in time
                          if (self->state == WebSocket::StateType::error)
                             return;
                       }
                       // The peer has not let it close: the transport is
                       // ended. What is in flight on it (a write, the
                       // close, the read) ends with an error, and the
                       // socket's ordinary end follows, once.
                       auto ptr = static_cast<WebSocketImpl*>(self->impl.get());
                       PSIBASE_LOG(self->logger, info)
                           << "The peer did not take the close: ending the connection";
                       ptr->endTransport();
                       self->error(make_error_code(boost::asio::error::timed_out));
                    });
             });
      }
      void endTransport()
      {
         auto&                     lowest = boost::beast::get_lowest_layer(stream);
         boost::system::error_code ignored;
         if constexpr (requires { lowest.socket().close(ignored); })
            lowest.socket().close(ignored);
         else
            lowest.close(ignored);
      }
      // The connection's own timer, on its own executor
      std::optional<boost::asio::steady_timer> answerOnlyTimer;
      void startAnswerOnly(std::shared_ptr<WebSocket>&& self) override
      {
         boost::asio::post(stream.get_executor(),
                           [self = std::move(self)]() mutable
                           {
                              auto ptr = static_cast<WebSocketImpl*>(self->impl.get());
                              ptr->answerOnlyTimer.emplace(ptr->stream.get_executor());
                              ptr->answerOnlyWait(std::move(self));
                           });
      }
      void answerOnlyWait(std::shared_ptr<WebSocket>&& self)
      {
         {
            std::lock_guard l{self->mutex};
            if (self->state != WebSocket::StateType::normal)
               return;
         }
         const auto now = eventClockMs();
         const auto end = std::min(self->uiLastRequestMs.load() + EventLimits::answerOnlyIdleMs,
                                   self->uiAnswerOnlySince.load() + EventLimits::answerOnlyMaxMs);
         if (now >= end)
         {
            self->uiRefusedNow();
            return;
         }
         answerOnlyTimer->expires_after(std::chrono::milliseconds{end - now});
         answerOnlyTimer->async_wait(
             [self = std::move(self)](const std::error_code& ec) mutable
             {
                if (!ec)
                   static_cast<WebSocketImpl*>(self->impl.get())->answerOnlyWait(std::move(self));
             });
      }
      void startRead(std::shared_ptr<WebSocket>&& self) override
      {
         boost::asio::dispatch(
             stream.get_executor(), [self = std::move(self)]() mutable
             { static_cast<WebSocketImpl*>(self->impl.get())->readLoop(std::move(self)); });
      }
      void close(std::shared_ptr<WebSocket>&&        self,
                 boost::beast::websocket::close_code code) override
      {
         PSIBASE_LOG(self->logger, debug) << "closing websocket";
         boost::asio::post(
             stream.get_executor(),
             [self = std::move(self), code]() mutable
             {
                callClose(self->server, self->logger, *self);
                auto ptr = static_cast<WebSocketImpl*>(self->impl.get());
                {
                   std::lock_guard l{self->mutex};
                   if (self->state != WebSocket::StateType::normal)
                      return;
                   // Messages already accepted for this socket are delivered
                   // before the close frame. Closing at once discarded them
                   // (a proxied client lost the last messages of an origin
                   // that sent and closed), and started a close while a
                   // write was in flight, which the stream does not allow.
                   if (!self->outbox.empty())
                   {
                      self->state    = WebSocket::StateType::draining;
                      ptr->closeCode = code;
                      return;
                   }
                   self->state = WebSocket::StateType::closing;
                }
                ptr->startClose(std::move(self), code);
             });
      }
      void startClose(std::shared_ptr<WebSocket>&& self, boost::beast::websocket::close_code code)
      {
         boost::beast::websocket::close_reason reason{code};
         {
            std::lock_guard l{self->mutex};
            // What the frame carries: the node's own code and reason where
            // the node has set them; else what the socket's service gave
            // for this frame; else `code` (1000) and no reason. A close
            // the node asks for itself without a code of its own carries
            // what the service gave.
            if (self->serviceClose)
            {
               reason.code   = self->serviceClose->code;
               reason.reason = self->serviceClose->reason;
            }
            // The node's own. uiTooSlow is the one place that sets them,
            // and it sets the two together (1008 "too slow", 1013 "too
            // many subscribers"): the frame never carries the node's code
            // with the service's reason, or the other way about.
            if (!self->closeReason.empty())
               reason.reason = self->closeReason;
            if (self->uiCloseCode)
               reason.code = *self->uiCloseCode;
         }
         stream.async_close(
             reason,
             [self = std::move(self)](const std::error_code& ec)
             {
                if (ec)
                   self->error(ec);
                else
                   self->error(make_error_code(boost::beast::websocket::error::closed));
             });
      }
      void writeLoop(std::shared_ptr<WebSocket>&& self)
      {
         const WebSocket::QueueItem* item;
         {
            std::unique_lock l{self->mutex};
            if (self->state != WebSocket::StateType::normal &&
                self->state != WebSocket::StateType::draining)
            {
               auto outbox = std::move(self->outbox);
               l.unlock();
               self->clearOutbox(std::move(outbox),
                                 make_error_code(boost::beast::websocket::error::closed));
               return;
            }
            else
            {
               item = &self->outbox.front();
            }
         }
         stream.binary(item->binary);
         auto& socket = *self;
         auto completion =
             [self = std::move(self)](const std::error_code& ec,
                                      std::size_t            bytes_transferred) mutable
             {
                bool                                        last;
                bool                                        closeNow = false;
                boost::beast::websocket::close_code         closeCode{};
                std::function<void(const std::error_code&)> callback;
                {
                   std::unique_lock l{self->mutex};
                   if (ec)
                   {
                      auto outbox = std::move(self->outbox);
                      l.unlock();  // `error()` locks the mutex
                      if (ec != make_error_code(boost::asio::error::operation_aborted))
                      {
                         self->error(ec);
                      }
                      self->clearOutbox(std::move(outbox), ec);
                      return;
                   }
                   else
                   {
                      // Usage metering: payload bytes sent, per message
                      if (auto usage = self->usage())
                      {
                         usage->add(UsageField::bytesOut, bytes_transferred);
                         usage->add(UsageField::messagesOut, 1);
                      }
                      callback = std::move(self->outbox.front().callback);
                      if (self->outbox.front().ui)
                      {
                         // The entries that went into the message; fewer
                         // are left if the socket was found too slow
                         // meanwhile and its queue dropped
                         auto n = std::min(self->uiWriting, self->outbox.size());
                         self->uiPendingEntries.fetch_sub(self->uiWriting,
                                                          std::memory_order_relaxed);
                         self->outbox.erase(self->outbox.begin(), self->outbox.begin() + n);
                      }
                      else
                         self->outbox.pop_front();
                   }
                   last = self->outbox.empty();
                   if (last && self->state == WebSocket::StateType::draining)
                   {
                      self->state = WebSocket::StateType::closing;
                      closeNow    = true;
                      closeCode   = static_cast<WebSocketImpl*>(self->impl.get())->closeCode;
                   }
                }
                if (callback)
                {
                   callback(ec);
                }
                if (closeNow)
                {
                   static_cast<WebSocketImpl*>(self->impl.get())
                       ->startClose(std::move(self), closeCode);
                }
                else if (!last)
                {
                   static_cast<WebSocketImpl*>(self->impl.get())->writeLoop(std::move(self));
                }
             };
         if (item->ui)
         {
            if (auto message = socket.uiMessage())
               stream.async_write(*message, std::move(completion));
            else
               // What it was to send is gone: nothing is written, and the
               // close that follows ends this loop
               socket.uiTooSlow(false);
         }
         else
         {
            stream.async_write(boost::asio::buffer(item->data), std::move(completion));
         }
      }
      void readLoop(std::shared_ptr<WebSocket>&& self)
      {
         auto& input = self->input;
         assert(input.size() == 0);
         stream.async_read(
             input,
             [self = std::move(self)](const std::error_code& ec, std::size_t bytes_read) mutable
             {
                if (ec)
                {
                   self->error(ec);
                }
                else
                {
                   // Usage metering: payload bytes received, per message
                   if (auto usage = self->usage())
                   {
                      usage->add(UsageField::bytesIn, bytes_read);
                      usage->add(UsageField::messagesIn, 1);
                   }
                   if (self->handleP2P())
                      return;
                   if (auto l = self->server.sharedState->sockets()->lockRecv(self))
                   {
                      auto derived = static_cast<WebSocketImpl*>(self->impl.get());
                      self->handleMessage(std::move(l), derived->stream.got_binary());
                      derived->readLoop(std::move(self));
                   }
                }
             });
      }
      void onLock(CloseLock&& l, std::shared_ptr<WebSocket>&& self) override
      {
         boost::asio::post(stream.get_executor(),
                           [l = std::move(l), self = std::move(self)]() mutable
                           {
                              if (self->handleP2P())
                                 return;
                              auto derived = static_cast<WebSocketImpl*>(self->impl.get());
                              self->handleMessage(std::move(l), derived->stream.got_binary());
                              derived->readLoop(std::move(self));
                           });
      }
      Stream stream;
      // The code to close with once the outbox drains. Guarded by the
      // socket's mutex; meaningful only in the draining state.
      boost::beast::websocket::close_code closeCode{};
   };

}  // namespace psibase::http
