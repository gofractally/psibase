#include <psibase/ActivityLog.hpp>

#include <psibase/log.hpp>

#include <pthread.h>
#include <cmath>
#include <cstdlib>

namespace psibase::health
{
   std::optional<std::string> activityLine(const ActivityTotals&     before,
                                           const ActivityTotals&     now,
                                           std::chrono::milliseconds elapsed)
   {
      auto blocks             = now.blocks - before.blocks;
      auto transactions       = now.transactions - before.transactions;
      auto transactionsFailed = now.transactionsFailed - before.transactionsFailed;
      auto requests           = now.requests - before.requests;
      auto requestsFailed     = now.requestsFailed - before.requestsFailed;
      if (!blocks && !transactions && !transactionsFailed && !requests && !requestsFailed)
         return std::nullopt;
      std::string line = "Chain activity: " + std::to_string(blocks) + " blocks, " +
                         std::to_string(transactions) + " transactions, " +
                         std::to_string(transactionsFailed) + " failed transactions, " +
                         std::to_string(requests) + " requests, " +
                         std::to_string(requestsFailed) + " failed requests";
      if (now.slowestBlockNumber != 0)
         line += ", slowest block " + std::to_string(now.slowestBlockUs) + " µs";
      // Whole seconds, rounded; never "in 0 s"
      auto seconds = std::max<std::int64_t>((elapsed.count() + 500) / 1000, 1);
      line += ", in " + std::to_string(seconds) + " s";
      return line;
   }

   std::chrono::milliseconds activityInterval(const char* value)
   {
      if (!value || !*value)
         return defaultActivityInterval;
      char*  end     = nullptr;
      double seconds = std::strtod(value, &end);
      if (end == value || *end != '\0' || !std::isfinite(seconds) || seconds < 0 ||
          seconds > 86400.0 * 365)
         return defaultActivityInterval;
      return std::chrono::milliseconds(static_cast<std::int64_t>(std::llround(seconds * 1000)));
   }

   ActivityLog::ActivityLog(Counters& counters, std::chrono::milliseconds interval)
   {
      if (interval.count() <= 0)
         return;
      thread_ = std::thread(
          [this, &counters, interval]
          {
#ifdef __APPLE__
             pthread_setname_np("activity");
#else
             pthread_setname_np(pthread_self(), "activity");
#endif
             using clock = std::chrono::steady_clock;
             auto before = counters.activity();
             auto read   = clock::now();
             while (true)
             {
                {
                   std::unique_lock l{mutex_};
                   if (wake_.wait_until(l, read + interval, [this] { return stop_; }))
                      return;
                }
                auto now  = counters.activity();
                auto time = clock::now();
                if (auto line = activityLine(
                        before, now,
                        std::chrono::duration_cast<std::chrono::milliseconds>(time - read)))
                   PSIBASE_LOG(psibase::loggers::generic::get(), info) << *line;
                before = now;
                read   = time;
             }
          });
   }

   ActivityLog::~ActivityLog()
   {
      stop();
   }

   void ActivityLog::stop()
   {
      {
         std::lock_guard l{mutex_};
         stop_ = true;
      }
      wake_.notify_one();
      if (thread_.joinable())
         thread_.join();
   }
}  // namespace psibase::health
