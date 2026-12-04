#pragma once

// The activity line of the node's log (gofractally/psibase#2401).
//
// What happens every second or once per request (a block produced, a
// transaction applied, a request answered) is written at `debug` and
// counted. In its place the log has one line at `info`, at most once an
// interval, that says what the node did in that interval:
//
//   Chain activity: 60 blocks, 60 transactions, 0 failed transactions,
//   12 requests, 0 failed requests, slowest block 1234 µs, in 60 s
//
// (one line; "slowest block" only when a block was applied). An interval in
// which nothing was counted has no line. The Rust node writes the same
// text: rust/node/psinode-native/src/health/activity.rs.
//
// The figures are the health record's counters (HealthCounters.hpp): each
// thread counts in a block of its own, and the one thread here sums them
// once an interval. Nothing is added to the path of a block or a request
// but a load and a store on the thread's own line.
//
// The interval is 60 seconds. PSIBASE_ACTIVITY_LOG_INTERVAL in the node's
// environment sets another, in seconds (a decimal fraction is allowed; 0
// turns the line off): a test that waits for the line sets a short one.

#include <psibase/HealthCounters.hpp>

#include <chrono>
#include <condition_variable>
#include <mutex>
#include <optional>
#include <string>
#include <thread>

namespace psibase::health
{
   // The line for what happened between two reads of the counters that are
   // `elapsed` apart, or nothing when nothing happened. `now` has the
   // slowest block of that time.
   std::optional<std::string> activityLine(const ActivityTotals&     before,
                                           const ActivityTotals&     now,
                                           std::chrono::milliseconds elapsed);

   // The interval for a value of PSIBASE_ACTIVITY_LOG_INTERVAL (null: not
   // set). Zero: no line. A value that is not a number is the default.
   inline constexpr std::chrono::milliseconds defaultActivityInterval{60'000};
   std::chrono::milliseconds                  activityInterval(const char* value);

   // The thread that writes the line. One per process: Counters::activity
   // has one caller.
   class ActivityLog
   {
     public:
      // Starts the thread unless `interval` is zero
      explicit ActivityLog(Counters& counters, std::chrono::milliseconds interval);
      ActivityLog(const ActivityLog&)            = delete;
      ActivityLog& operator=(const ActivityLog&) = delete;
      ~ActivityLog();
      // Stops the thread. What was counted since the last line is not
      // written.
      void stop();

     private:
      std::mutex              mutex_;
      std::condition_variable wake_;
      bool                    stop_ = false;
      std::thread             thread_;
   };
}  // namespace psibase::health
