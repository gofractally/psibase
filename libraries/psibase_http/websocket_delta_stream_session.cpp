#include "websocket_delta_stream_session.ipp"

#include <boost/beast/websocket.hpp>
#include <psibase/http_types.hpp>

namespace psibase::http
{

   namespace ws = boost::beast::websocket;

   delta_stream_config::stream_threads::~stream_threads()
   {
      stop();
   }

   bool delta_stream_config::stream_threads::run(std::function<void()> stream)
   {
      std::lock_guard l{mutex};
      if (stopping)
         return false;
      waiting.push_back(std::move(stream));
      ++running;
      // (a thread that waits is counted out here, when it is given the
      // stream, so that two streams at once are never given to one)
      if (idle > 0)
      {
         --idle;
         wake.notify_one();
      }
      else
         workers.emplace_back([this] { work(); });
      return true;
   }

   void delta_stream_config::stream_threads::work()
   {
      std::unique_lock l{mutex};
      for (;;)
      {
         wake.wait(l, [&] { return stopping || !waiting.empty(); });
         if (waiting.empty())
            return;
         auto stream = std::move(waiting.front());
         waiting.pop_front();
         l.unlock();
         try
         {
            stream();
         }
         catch (...)
         {
            // (a stream says what failed in its own last message)
         }
         stream = {};
         l.lock();
         --running;
         ++idle;
      }
   }

   std::uint64_t delta_stream_config::stream_threads::now() const
   {
      std::lock_guard l{mutex};
      return running;
   }

   void delta_stream_config::stream_threads::stop()
   {
      std::vector<std::thread> ending;
      {
         std::lock_guard l{mutex};
         stopping = true;
         ending.swap(workers);
      }
      wake.notify_all();
      for (auto& worker : ending)
      {
         // (never the case as the server is built: a stream does not let
         // go of the last hold on this set)
         if (worker.get_id() == std::this_thread::get_id())
            worker.detach();
         else
            worker.join();
      }
   }

   bool delta_stream_config::stream_threads::stopped() const
   {
      std::lock_guard l{mutex};
      return stopping;
   }

   template class websocket_delta_stream_session<ws::stream<tcp_stream>>;
#ifdef PSIBASE_ENABLE_SSL
   template class websocket_delta_stream_session<ws::stream<ssl_stream>>;
#endif
   template class websocket_delta_stream_session<ws::stream<local_stream>>;

}  // namespace psibase::http
