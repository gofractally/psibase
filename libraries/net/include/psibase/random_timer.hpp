#pragma once

#include <functional>
#include <random>
#include <system_error>

namespace psibase::net
{
   template <typename T>
   struct random_source
   {
      using type = std::random_device;
   };

   /**
    * This timer triggers a callback when a randomly chosen duration within
    * a range passes without the timer having been restarted.
    */
   template <typename Timer>
   class basic_random_timer
   {
     public:
      using duration   = typename Timer::duration;
      using time_point = typename Timer::time_point;
      using clock_type = typename Timer::clock_type;
      template <typename ExecutionContext>
      explicit basic_random_timer(ExecutionContext& ctx) : _timer(ctx)
      {
      }
      // Chooses a duration uniformly distributed in [lower_bound, upper_bound]
      void expires_after(duration lower_bound, duration upper_bound)
      {
         std::uniform_int_distribution<typename duration::rep> dist{lower_bound.count(),
                                                                    upper_bound.count()};
         _duration = duration{dist(_rng)};
         restart();
      }
      template <typename F>
      void async_wait(F&& f)
      {
         _callback = std::move(f);
         _waiting  = true;
         do_wait();
      }
      // Updates existing waiters
      void restart()
      {
         _expiration      = clock_type::now() + _duration;
         _brought_forward = false;
      }
      void cancel()
      {
         _brought_forward = false;
         _rearm           = 0;
         // The wait is over from here, not from when its handler has run:
         // a bring_forward in between would otherwise start it again.
         _waiting = false;
         _timer.cancel();
      }
      // If a wait is in progress, it ends at a time uniformly distributed
      // in [now, now + upper_bound], unless it ends sooner anyway. The
      // duration is not changed: restart() goes back to it. Returns
      // whether the wait was shortened.
      bool bring_forward(duration upper_bound)
      {
         if (!_waiting)
            return false;
         std::uniform_int_distribution<typename duration::rep> dist{0, upper_bound.count()};
         auto at = clock_type::now() + duration{dist(_rng)};
         if (at >= _expiration)
            return false;
         _expiration      = at;
         _brought_forward = true;
         // The wait that is in progress is for the old time: it is ended
         // and started again for this one, without telling the waiter
         ++_rearm;
         _timer.cancel();
         return true;
      }
      // Whether the wait that has just ended (asked from its callback) was
      // one that bring_forward shortened
      bool was_brought_forward() const { return _ended_brought_forward; }

     private:
      void do_wait()
      {
         _timer.expires_at(_expiration);
         _timer.async_wait(
             [this](const std::error_code& ec)
             {
                if (ec && _rearm)
                {
                   --_rearm;
                   do_wait();
                }
                else if (ec || clock_type::now() >= _expiration)
                {
                   _ended_brought_forward = !ec && _brought_forward;
                   _brought_forward       = false;
                   _waiting               = false;
                   _callback(ec);
                }
                else
                {
                   do_wait();
                }
             });
      }
      Timer                                       _timer;
      duration                                    _duration;
      time_point                                  _expiration;
      bool                                        _waiting               = false;
      bool                                        _brought_forward       = false;
      bool                                        _ended_brought_forward = false;
      unsigned                                    _rearm                 = 0;
      std::function<void(const std::error_code&)> _callback;
      typename random_source<Timer>::type         _rng;
   };
}  // namespace psibase::net
