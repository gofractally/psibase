#include "http_session_base.hpp"
#include "query_parking.hpp"

#include <algorithm>
#include <cassert>
#include <psibase/HealthCounters.hpp>
#include <psibase/UsageMeter.hpp>

namespace beast = boost::beast;
namespace bhttp = beast::http;
using std::chrono::steady_clock;

namespace psibase::http
{
   // A request target as it is written to the log: the path, and the names
   // of the query parameters without their values. Query values carry
   // one-time secrets (an OAuth callback's `code` and `state`, tokens in
   // links), and a log is read by more people than a request is.
   static std::string loggable_target(std::string_view target)
   {
      auto        query = target.find('?');
      std::string result{target.substr(0, query)};
      if (query == std::string_view::npos)
         return result;
      result += '?';
      auto rest  = target.substr(query + 1);
      bool first = true;
      while (!rest.empty())
      {
         auto end  = rest.find('&');
         auto pair = rest.substr(0, end);
         auto eq   = pair.find('=');
         if (!first)
            result += '&';
         first = false;
         result += pair.substr(0, eq);
         if (eq != std::string_view::npos)
            result += "=*";
         rest = end == std::string_view::npos ? std::string_view{} : rest.substr(end + 1);
      }
      return result;
   }

   std::pair<beast::string_view, beast::string_view> parse_request_target(
       const http_session_base::request_type& request);

   void handle_request(server_state&                     server,
                       http_session_base::request_type&& req,
                       http_session_base&                send);

   http_session_base::~http_session_base()
   {
      // (A connection that became a WebSocket is counted again by what
      // holds it from then on.)
      health::connectionClosed();
      if (!_moved)
      {
         PSIBASE_LOG(logger, debug) << "Connection closed";
      }
   }
   http_session_base::http_session_base(server_state& server) : server(server)
   {
      // Node-local statistics (gofractally/psibase#2396): this thread's
      // own block of counters. One load and one store, no lock.
      health::connectionOpened();
      static_assert(limit > 0, "queue limit must be positive");
      items.reserve(limit);
   }

   void http_session_base::start_socket_timer()
   {
      auto self = shared_from_this();
      auto usec = server.http_config->idle_timeout_us.load();
      if (usec < 0)
         return;
      _expiration = steady_clock::now() + std::chrono::microseconds{usec};
      _timer->expires_at(_expiration);
      _timer->async_wait(
          [this, self = std::move(self)](beast::error_code ec) mutable
          {
             if (ec || _closed)
             {
                return;
             }
             if (steady_clock::now() >= _expiration)
             {
                beast::error_code ec;
                close_impl(ec);
                if (ec)
                {
                   PSIBASE_LOG(logger, warning) << "close: " << ec.message();
                }
                else
                {
                   PSIBASE_LOG(logger, debug) << "Idle connection closed";
                }
                _closed = true;
             }
          });
   }

   void http_session_base::stop_socket_timer()
   {
      _expiration = steady_clock::time_point::max();
      _timer->cancel();
   }

   void http_session_base::on_read(beast::error_code ec, std::size_t /*bytes_transferred*/)
   {
      if (_closed)
         return;

      // This means they closed the connection
      if (ec == bhttp::error::end_of_stream)
         return do_close();

      if (ec)
      {
         PSIBASE_LOG(logger, warning) << "read: " << ec.message();
         return close_on_error();
      }

      {
         const auto& req             = parser->get();
         auto [req_host, req_target] = parse_request_target(req);
         request_attrs.emplace(std::tuple{
             boost::log::add_scoped_logger_attribute(
                 logger, "RequestMethod",
                 boost::log::attributes::constant{std::string(req.method_string())}),
             boost::log::add_scoped_logger_attribute(
                 logger, "RequestTarget",
                 boost::log::attributes::constant{loggable_target(req_target)}),
             boost::log::add_scoped_logger_attribute(
                 logger, "RequestHost", boost::log::attributes::constant{std::string(req_host)})});
         PSIBASE_LOG(logger, debug) << "Received HTTP request";
      }

      // Send the response
      request_read = steady_clock::now();
      auto request = parser->release();
      if (park(request))
      {
         // Nothing is read and no timer runs until the wait is over: the
         // wait has its own end
         stop_socket_timer();
         return;
      }
      serve(std::move(request));
   }

   void http_session_base::serve(request_type&& request)
   {
      handle_request(server, std::move(request), *this);

      // The queue being empty means that we're waiting for the
      // request to be processed asynchronously, and there are
      // no pending writes.
      if (is_empty())
      {
         assert(!can_read());
         stop_socket_timer();
      }

      // If we aren't at the queue limit, try to pipeline another request
      if (can_read())
         do_read();
   }

   // A query that names a block the node has not published
   // (gofractally/psibase#2425, query_parking.hpp) is kept here, in its
   // connection, until the block is there or the wait has ended; then it is
   // served as if it had just arrived. The connection reads nothing in
   // between: it has one request at a time, as while a service answers one.
   bool http_session_base::park(request_type& request)
   {
      if (!server.parking)
         return false;
      auto block = atLeastBlock(request);
      if (!block)
         return false;
      {
         auto [host, target] = parse_request_target(request);
         if (!isQuery(request, target))
            return false;
      }
      auto head = server.sharedState->headBlockNum();
      if (head >= *block)
         return false;
      auto held = std::make_shared<request_type>();
      // Only what decides is looked at before the request is known to be
      // parked; it is moved only then
      auto resume = [self = shared_from_this(), held, arrival = request_read]() mutable
      {
         auto* session = self.get();
         session->post(
             [self = std::move(self), held = std::move(held), arrival]
             {
                if (self->_closed)
                   return;
                const auto now = steady_clock::now();
                self->waited =
                    std::chrono::duration_cast<std::chrono::milliseconds>(now - arrival);
                // The time a client asked to wait is not time the node
                // took to answer
                self->request_read = now;
                self->pause_read   = false;
                self->serve(std::move(*held));
             });
      };
      // The request is parked from this call on: `resume` may run before
      // it returns, on another thread, and only posts to this connection
      pause_read = true;
      *held      = std::move(request);
      if (server.parking->park(*block, head, sessionOf(*held), request_read, std::move(resume)))
         return true;
      request    = std::move(*held);
      pause_read = false;
      return false;
   }

   // The reply of a request that was parked says for how long, whichever
   // way its wait ended, and a page on another origin may read that. No
   // other reply has the header: a service cannot set it.
   template <typename Message>
   void http_session_base::stamp_waited(Message& msg)
   {
      msg.erase(waitedHeader);
      if (!waited)
         return;
      msg.set(waitedHeader, std::to_string(waited->count()));
      waited.reset();
      std::string expose;
      bool        named = false;
      for (auto [iter, end] = msg.equal_range(bhttp::field::access_control_expose_headers);
           iter != end; ++iter)
      {
         std::string_view value = iter->value();
         for (auto rest = value; !rest.empty();)
         {
            auto comma = rest.find(',');
            auto name  = rest.substr(0, comma);
            rest = comma == std::string_view::npos ? std::string_view{} : rest.substr(comma + 1);
            while (!name.empty() && (name.front() == ' ' || name.front() == '\t'))
               name.remove_prefix(1);
            while (!name.empty() && (name.back() == ' ' || name.back() == '\t'))
               name.remove_suffix(1);
            named = named || beast::iequals(name, waitedHeader);
         }
         if (!value.empty())
         {
            if (!expose.empty())
               expose += ", ";
            expose += value;
         }
      }
      if (!named)
      {
         if (!expose.empty())
            expose += ", ";
         expose += waitedHeader;
      }
      msg.set(bhttp::field::access_control_expose_headers, expose);
   }

   void http_session_base::do_close()
   {
      // Send a TCP shutdown
      if (!_closed)
      {
         shutdown_impl();
         _timer->cancel();  // cancel connection timer.
         _closed = true;
      }
      // At this point the connection is closed gracefully
   }
   void http_session_base::close_on_error()
   {
      if (!_closed)
      {
         _timer->cancel();
         beast::error_code ec;
         close_impl(ec);
         if (ec)
         {
            PSIBASE_LOG(logger, warning) << "close: " << ec.message();
         }
         _closed = true;
      }
   }

   void http_session_base::close(std::shared_ptr<http_session_base>&& self, bool)
   {
      if (!self)
         return;
      auto* p = self.get();
      // The session's state belongs to its strand
      p->post(
          [self = std::move(self)]
          {
             self->_stopping = true;
             // (the connection closes when that answer has been written)
             if (auto end = std::move(self->end_held_request))
             {
                self->end_held_request = nullptr;
                end();
             }
             self->close_if_idle();
          });
   }

   // Idle: no reply is queued or being written (items), no request is being
   // handled (pause_read is set from the time a request is handed to a
   // service or a native handler until its reply is queued, and for good
   // when the connection is becoming a WebSocket), and no part of a next
   // request has arrived. A request that has started to arrive is read,
   // answered, and the connection closed after its reply (on_write); the
   // idle timer still bounds how long its sender may take.
   void http_session_base::close_if_idle()
   {
      if (_closed || !_timer || !items.empty() || pause_read)
         return;
      if (parser && parser->got_some())
         return;
      // What the idle timer does when it fires
      _timer->cancel();
      beast::error_code ec;
      close_impl(ec);
      if (ec)
      {
         PSIBASE_LOG(logger, warning) << "close: " << ec.message();
      }
      else
      {
         PSIBASE_LOG(logger, debug) << "Idle connection closed: the server is stopping";
      }
      _closed = true;
   }

   // Called when a message finishes sending
   // Returns `true` if the caller should initiate a read
   bool http_session_base::pop_queue()
   {
      assert(!items.empty());
      const auto was_full = is_full();
      items.erase(items.begin());
      if (items.empty() && pause_read)
         stop_socket_timer();
      else
         start_socket_timer();
      if (!items.empty())
         (*items.front())();
      return was_full && !pause_read;
   }

   void http_session_base::on_write(bool              close,
                                    beast::error_code ec,
                                    std::size_t       bytes_transferred)
   {
      if (_closed)
         return;

      // Usage metering: the bytes of the response that was just written
      // (head and body), charged to whoever it answered.
      if (!items.empty() && items.front()->usage)
         items.front()->usage->add(UsageField::bytesOut, bytes_transferred);

      if (ec)
      {
         PSIBASE_LOG(logger, warning) << "write: " << ec.message();
         return close_on_error();
      }

      if (close)
      {
         // This means we should close the connection, usually because
         // the response indicated the "Connection: close" semantic.
         return do_close();
      }

      // Inform the queue that a write completed
      if (pop_queue())
      {
         // Read another request
         do_read();
      }

      // The server is stopping and that was the last reply this connection
      // owed
      if (_stopping)
         close_if_idle();
   }

   // Node-local statistics (gofractally/psibase#2396): a request answered
   // and how long that took, from the request being read whole to its
   // reply being ready, wherever it ran. Written to the block of counters
   // of the thread this runs on: two loads and two stores, no lock, no
   // allocation.
   void http_session_base::count_reply(unsigned status)
   {
      auto elapsed = steady_clock::now() - request_read;
      health::requestAnswered(
          static_cast<std::uint64_t>(std::max<std::int64_t>(
              std::chrono::duration_cast<std::chrono::microseconds>(elapsed).count(), 0)),
          status >= 500);
   }

   // The severity of "Handled HTTP request" (gofractally/psibase#2401): a
   // request that was answered is counted, not told; one that the node
   // failed (5xx) is told.
   static psibase::loggers::level reply_level(unsigned status)
   {
      return status >= 500 ? psibase::loggers::level::info : psibase::loggers::level::debug;
   }

   // Called by the HTTP handler to send a response.
   void http_session_base::operator()(message_type&& msg)
   {
      stamp_waited(msg);
      count_reply(msg.result_int());
      // This holds a work item
      struct work_impl : work
      {
         http_session_base& self;
         message_type       msg;

         work_impl(http_session_base& self, message_type&& msg) : self(self), msg(std::move(msg)) {}

         void operator()() { self.write_response(std::move(msg)); }
      };

      {
         BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ResponseStatus",
                                     static_cast<unsigned>(msg.result_int()));
         BOOST_LOG_SCOPED_LOGGER_ATTR(logger, "ResponseBytes",
                                      boost::log::attributes::constant<std::uint64_t>(
                                          msg.payload_size() ? *msg.payload_size() : 0));
         BOOST_LOG_SEV(logger, reply_level(msg.result_int())) << "Handled HTTP request";
         request_attrs.reset();
      }

      // Allocate and store the work
      items.push_back(boost::make_unique<work_impl>(*this, std::move(msg)));
      items.back()->usage = reply_usage ? std::move(reply_usage) : usage;
      reply_usage.reset();

      // If there was no previous work, start this one
      if (items.size() == 1)
      {
         start_socket_timer();
         (*items.front())();
      }
   }

   void http_session_base::operator()(file_message_type&& msg)
   {
      stamp_waited(msg);
      count_reply(msg.result_int());
      // This holds a work item
      struct work_impl : work
      {
         http_session_base& self;
         file_message_type  msg;

         work_impl(http_session_base& self, file_message_type&& msg) : self(self), msg(std::move(msg)) {}

         void operator()() { self.write_response(std::move(msg)); }
      };

      {
         BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ResponseStatus",
                                     static_cast<unsigned>(msg.result_int()));
         BOOST_LOG_SCOPED_LOGGER_ATTR(logger, "ResponseBytes",
                                      boost::log::attributes::constant<std::uint64_t>(
                                          msg.payload_size() ? *msg.payload_size() : 0));
         BOOST_LOG_SEV(logger, reply_level(msg.result_int())) << "Handled HTTP request";
         request_attrs.reset();
      }

      // Allocate and store the work
      items.push_back(boost::make_unique<work_impl>(*this, std::move(msg)));
      items.back()->usage = reply_usage ? std::move(reply_usage) : usage;
      reply_usage.reset();

      // If there was no previous work, start this one
      if (items.size() == 1)
      {
         start_socket_timer();
         (*items.front())();
      }
   }

   void http_session_base::operator()(rows_message_type&& msg)
   {
      stamp_waited(msg);
      count_reply(msg.result_int());
      // This holds a work item
      struct work_impl : work
      {
         http_session_base& self;
         rows_message_type  msg;

         work_impl(http_session_base& self, rows_message_type&& msg) : self(self), msg(std::move(msg)) {}

         void operator()() { self.write_response(std::move(msg)); }
      };

      {
         BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ResponseStatus",
                                     static_cast<unsigned>(msg.result_int()));
         BOOST_LOG_SCOPED_LOGGER_ATTR(logger, "ResponseBytes",
                                      boost::log::attributes::constant<std::uint64_t>(
                                          msg.payload_size() ? *msg.payload_size() : 0));
         BOOST_LOG_SEV(logger, reply_level(msg.result_int())) << "Handled HTTP request";
         request_attrs.reset();
      }

      // Allocate and store the work
      items.push_back(boost::make_unique<work_impl>(*this, std::move(msg)));
      items.back()->usage = reply_usage ? std::move(reply_usage) : usage;
      reply_usage.reset();

      // If there was no previous work, start this one
      if (items.size() == 1)
      {
         start_socket_timer();
         (*items.front())();
      }
   }

   void http_session_base::operator()(websocket_upgrade,
                                      request_type&&                                    msg,
                                      accept_p2p_websocket_t                            f,
                                      boost::beast::websocket::stream_base::decorator&& decorator)
   {
      count_reply(static_cast<unsigned>(bhttp::status::switching_protocols));
      struct work_impl : work
      {
         http_session_base&                              self;
         request_type                                    request;
         boost::beast::websocket::stream_base::decorator decorator;
         accept_p2p_websocket_t                          next;

         work_impl(http_session_base&                                self,
                   request_type&&                                    msg,
                   boost::beast::websocket::stream_base::decorator&& decorator,
                   accept_p2p_websocket_t&&                          f)
             : self(self),
               request(std::move(msg)),
               decorator(std::move(decorator)),
               next(std::move(f))
         {
         }
         void operator()()
         {
            self.accept_websocket(std::move(request), std::move(next), std::move(decorator));
         }
      };

      {
         BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ResponseStatus",
                                     static_cast<unsigned>(bhttp::status::switching_protocols));
         PSIBASE_LOG(logger, debug) << "Handled HTTP request";
         request_attrs.reset();
      }

      // Allocate and store the work
      items.push_back(
          boost::make_unique<work_impl>(*this, std::move(msg), std::move(decorator), std::move(f)));

      // If there was no previous work, start this one
      if (items.size() == 1)
         (*items.front())();
   }

}  // namespace psibase::http
