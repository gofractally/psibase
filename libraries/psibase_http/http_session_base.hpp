#pragma once

#include <boost/asio/steady_timer.hpp>
#include <boost/beast/core/flat_buffer.hpp>
#include <boost/beast/http/message.hpp>
#include <boost/beast/http/parser.hpp>
#include <boost/beast/http/vector_body.hpp>
#include "range_file_body.hpp"
#include "rows_reply.hpp"
#include <boost/beast/websocket/stream_base.hpp>
#include <chrono>
#include <functional>
#include <memory>
#include <optional>
#include <psibase/http.hpp>
#include <psibase/UsageMeter.hpp>
#include <psibase/log.hpp>
#include <tuple>
#include <vector>

#include "server_state.hpp"


namespace psibase::http
{

   struct websocket_upgrade
   {
   };

   class http_session_base : public std::enable_shared_from_this<http_session_base>
   {
     public:
      using message_type = boost::beast::http::response<boost::beast::http::vector_body<char>>;
      using request_type = boost::beast::http::request<boost::beast::http::vector_body<char>>;
      // A response whose body is part of a file
      using file_message_type = boost::beast::http::response<range_file_body>;
      using rows_message_type = boost::beast::http::response<rows_body>;

     protected:
      ~http_session_base();
      http_session_base(server_state& server);

      enum
      {
         // Maximum number of responses we will queue
         limit = 8
      };

      // The type-erased, saved work item
      struct work
      {
         virtual ~work()           = default;
         virtual void operator()() = 0;
         // Usage metering: who the bytes of this response are charged to
         std::shared_ptr<UsageRecord> usage;
      };
      // This queue is used for HTTP pipelining.
      std::vector<std::unique_ptr<work>> items;

      void start_socket_timer();
      void stop_socket_timer();

      void on_read(boost::beast::error_code ec, std::size_t bytes_transferred);
      // Hands a request that has been read to its handler
      void serve(request_type&& request);
      // A query that waits for a block (gofractally/psibase#2425): whether
      // the request was taken to be served later, and for how long the
      // request being served was held.
      bool                                     park(request_type& request);
      std::optional<std::chrono::milliseconds> waited;
      template <typename Message>
      void stamp_waited(Message& msg);

      void do_close();
      void close_on_error();
      // The server is stopping (gofractally/psibase#2280)
      void close_if_idle();

      boost::beast::flat_buffer                  buffer;
      std::unique_ptr<boost::asio::steady_timer> _timer;
      bool                                       _closed = false;
      bool                                       _moved  = false;
      // The server is stopping: the connection is closed as soon as it has
      // no request to answer.
      bool                                       _stopping = false;
      std::chrono::steady_clock::time_point      _expiration;

      // The parser is stored in an optional container so we can
      // construct it from scratch it at the beginning of each new message.
      boost::optional<boost::beast::http::request_parser<boost::beast::http::vector_body<char>>>
          parser;

     public:
      server_state& server;

      psibase::loggers::common_logger logger;
      using scoped_attribute = decltype(boost::log::add_scoped_logger_attribute(
          logger,
          std::string(),
          boost::log::attributes::constant{std::string()}));
      std::optional<std::tuple<scoped_attribute, scoped_attribute, scoped_attribute>> request_attrs;

     public:
      // The server is stopping (server_state::shutdown_connections). A
      // connection that is waiting for a request is closed now, as its idle
      // timer would close it later; one that has a request to answer is
      // closed when the reply has been written. Without this the server's
      // threads run until the idle timer of every open connection has
      // fired, and the node's exit waits for them.
      static void close(std::shared_ptr<http_session_base>&& self, bool restart);
      // A request that a service holds (its call returned without an
      // answer, and it has not been answered since): gives it the node's
      // answer, `wait_ended`. Called when the server stops, so that the
      // request is answered and not cut (gofractally/psibase#2419,
      // packages/system/Transact/PUSH-LEVELS.md, N5). Belongs to the
      // session's strand, like the rest of its state.
      std::function<void()> end_held_request;
      bool                  stopping() const { return _stopping; }

      bool pause_read = false;

      // Node-local statistics (gofractally/psibase#2396): when the request
      // being handled had been read whole. Its reply (or its hand-over to
      // a WebSocket) is counted, with the time since, on the thread that
      // makes it, in that thread's own block of counters.
      std::chrono::steady_clock::time_point request_read;
      void                                  count_reply(unsigned status);

      // Usage metering (gofractally/psibase#2270).
      //
      // The meter (kept so that a request does not copy a shared pointer
      // every thread shares), the identity of this connection, resolved
      // once (UsageConnection), the record of the request being handled,
      // which handle_request sets, and the record a response is charged to
      // if it is not that one (a request whose identity changed while it
      // was served).
      std::shared_ptr<UsageMeter>  usage_meter;
      UsageConnection              usage_connection;
      std::shared_ptr<UsageRecord> usage;
      std::shared_ptr<UsageRecord> reply_usage;

      // Returns `true` if we have reached the queue limit
      bool is_full() const { return items.size() >= limit; }
      bool can_read() const { return !is_full() && !pause_read; }
      bool is_empty() const { return items.empty(); }

      // Called when a message finishes sending
      // Returns `true` if the caller should initiate a read
      bool pop_queue();

      void on_write(bool close, boost::beast::error_code ec, std::size_t bytes_transferred);

      // Called by the HTTP handler to send a response.
      void operator()(message_type&& msg);
      void operator()(file_message_type&& msg);
      void operator()(rows_message_type&& msg);
      void operator()(websocket_upgrade,
                      request_type&&                                    msg,
                      accept_p2p_websocket_t                            f,
                      boost::beast::websocket::stream_base::decorator&& decorator =
                          boost::beast::websocket::stream_base::decorator([](auto&) {}));

      virtual void write_response(message_type&& msg) = 0;
      virtual void write_response(file_message_type&& msg) = 0;
      virtual void write_response(rows_message_type&& msg) = 0;
      virtual void accept_websocket(
          request_type&&                                    request,
          accept_p2p_websocket_t&&                          next,
          boost::beast::websocket::stream_base::decorator&& decorator) = 0;
      virtual void do_read()                                           = 0;
      virtual void post(std::function<void()>)                         = 0;
      virtual void close_impl(boost::beast::error_code& ec)            = 0;
      virtual void shutdown_impl()                                     = 0;

      virtual SocketEndpoint remote_endpoint() const = 0;
      virtual bool           is_secure() const { return false; }
   };

}  // namespace psibase::http
