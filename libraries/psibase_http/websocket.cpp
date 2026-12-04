#include "websocket.hpp"

#include <psibase/HealthCounters.hpp>
#include <psibase/TransactionContext.hpp>

using namespace psibase;
using namespace psibase::http;

namespace
{
   WebSocketInfo toWebSocketInfo(auto&& info)
   {
      abortMessage("Socket cannot be upgraded to a websocket");
   }
   WebSocketInfo toWebSocketInfo(HttpClientSocketInfo&& info)
   {
      return WebSocketInfo{std::move(info.endpoint), std::move(info.tls)};
   }
   WebSocketInfo toWebSocketInfo(HttpSocketInfo&& info)
   {
      return WebSocketInfo{std::move(info.endpoint), std::move(info.tls)};
   }
   WebSocketInfo toWebSocketInfo(SocketInfo&& info)
   {
      return std::visit([](auto&& info) { return toWebSocketInfo(std::move(info)); },
                        std::move(info));
   }
}  // namespace

WebSocket::WebSocket(server_state& server, SocketInfo&& info)
    : channel("http"),
      server(server),
      // (`accepted` is declared before savedInfo and is set here, before
      // `info` is moved from)
      savedInfo((accepted = std::holds_alternative<HttpSocketInfo>(info),
                 toWebSocketInfo(std::move(info))))
{
   // Node-local statistics (gofractally/psibase#2396): this thread's own
   // block of counters. A WebSocket that came from an accepted connection
   // is still one of the node's open connections.
   health::websocketOpened();
   if (accepted)
      health::connectionOpened();
   logger.add_attribute("Channel", channel);
   if (savedInfo.endpoint)
   {
      logger.add_attribute("RemoteEndpoint", boost::log::attributes::constant<std::string>(
                                                 to_string(*savedInfo.endpoint)));
   }
}

WebSocket::~WebSocket()
{
   health::websocketClosed();
   if (accepted)
      health::connectionClosed();
}

void WebSocket::handleMessage(CloseLock&& l, bool binary)
{
   auto inbuffer    = input.cdata();
   auto data        = std::span{static_cast<const char*>(inbuffer.data()), inbuffer.size()};
   auto clearBuffer = psibase::finally{[this] { input.consume(input.size()); }};
   auto flags       = binary ? WebSocketFlags::binary : WebSocketFlags::text;
   // (An answer-only socket is closed when it has asked nothing for a while)
   uiLastRequestMs.store(eventClockMs(), std::memory_order_relaxed);

   // Usage metering: the wall clock of handling this message
   auto             usageRecord = this->usage();
   auto             usageStart  = std::chrono::steady_clock::now();
   psibase::finally chargeUsage{
       [&]
       {
          if (usageRecord)
             usageRecord->add(UsageField::requestNs,
                              std::chrono::steady_clock::now() - usageStart);
       }};

   auto system = server.sharedState->getSystemContext();

   psibase::finally f{[&]() { server.sharedState->addSystemContext(std::move(system)); }};
   BlockContext bc{*system, system->sharedDatabase.getHead(), system->sharedDatabase.createWriter(),
                   true};
   bc.start();
   bc.usage = usageRecord;

   SignedTransaction trx;
   TransactionTrace  trace;

   TransactionContext tc{bc, trx, trace, DbMode::rpc()};

   system->sockets->setOwner(std::move(l), &tc.ownedSockets);

   Action action{
       .sender  = AccountNumber(),
       .service = proxyServiceNum,
       .rawData = psio::to_pssz(std::tuple(this->Socket::id, data, flags)),
   };

   try
   {
      auto& atrace = trace.actionTraces.emplace_back();
      tc.execExport("recv", std::move(action), atrace);
      BOOST_LOG_SCOPED_LOGGER_TAG(logger, "Trace", std::move(trace));
      PSIBASE_LOG(logger, debug) << proxyServiceNum.str() << "::recv succeeded";
   }
   catch (std::exception& e)
   {
      BOOST_LOG_SCOPED_LOGGER_TAG(logger, "Trace", std::move(trace));
      PSIBASE_LOG(logger, warning) << proxyServiceNum.str() << "::recv failed: " << e.what();
   }
}

bool WebSocket::handleP2P()
{
   auto inbuffer = input.cdata();
   auto msg      = std::span{static_cast<const char*>(inbuffer.data()), inbuffer.size()};
   if (!msg.empty() && static_cast<unsigned char>(msg[0]) < 64)
   {
      std::unique_lock l{mutex};
      using P2PState = WebSocket::P2PState;
      if (readCallback)
      {
         l.unlock();
         auto readCallback  = std::move(this->readCallback);
         this->readCallback = nullptr;
         p2pState           = P2PState::running;
         auto data          = std::vector(msg.begin(), msg.end());
         input.consume(input.size());
         readCallback(std::error_code{}, std::move(data));
         return true;
      }
      else if (p2pState == P2PState::reading)
      {
         p2pState = P2PState::messageReady;
         return true;
      }
   }
   return false;
}
