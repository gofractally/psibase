#pragma once

#include "http_session_base.hpp"
#include "server_state.hpp"

#include <boost/asio/post.hpp>
#include <boost/asio/socket_base.hpp>
#include <boost/beast/core.hpp>
#include <boost/beast/http.hpp>

namespace psibase::http
{

   // Handles an HTTP server connection
   template <typename SessionType>
   class http_session : public http_session_base
   {
     public:
      std::shared_ptr<SessionType> shared_from_this()
      {
         return std::static_pointer_cast<SessionType>(http_session_base::shared_from_this());
      }

      virtual void post(std::function<void()> f) override
      {
         boost::asio::post(derived_session().stream.get_executor(), std::move(f));
      }

      void write_response(message_type&& msg) override { write_in_parts(msg); }
      void write_response(file_message_type&& msg) override { write_in_parts(msg); }
      void write_response(rows_message_type&& msg) override { write_in_parts(msg); }

      // A reply is written a part at a time, each part what the connection
      // takes at once, and the idle timer starts again with every part: it
      // bounds how long the peer may take nothing, not how long a reply
      // may take. With one write for the whole reply and one timer for it,
      // a reply that took longer than the idle time to send was cut off
      // while the peer was reading it (gofractally/psibase#2440: 21 MB of
      // a boot's reply on a loaded machine, http-timeout 4).
      //
      // `msg` is the queue's (http_session_base::items) until on_write.
      template <typename Message>
      void write_in_parts(Message& msg)
      {
         using serializer_type = boost::beast::http::serializer<
             false, typename Message::body_type, typename Message::header_type::fields_type>;
         write_part(std::make_shared<serializer_type>(msg), msg.need_eof(), 0);
      }
      template <typename Serializer>
      void write_part(std::shared_ptr<Serializer> serializer, bool close, std::size_t written)
      {
         auto& stream = derived_session().stream;
         auto& sr     = *serializer;
         boost::beast::http::async_write_some(
             stream, sr,
             [self = derived_session().shared_from_this(), serializer = std::move(serializer),
              close, written](boost::beast::error_code ec, std::size_t bytes) mutable
             {
                written += bytes;
                if (ec || serializer->is_done())
                   return self->on_write(close, ec, written);
                if (self->_closed)
                   return;
                self->start_socket_timer();
                self->write_part(std::move(serializer), close, written);
             });
      }
      void accept_websocket(request_type&&                                    request,
                            accept_p2p_websocket_t&&                          next,
                            boost::beast::websocket::stream_base::decorator&& decorator) override
      {
         using ws_type = boost::beast::websocket::stream<decltype(derived_session().stream)>;
         struct op
         {
            request_type           request;
            ws_type                stream;
            accept_p2p_websocket_t next;
         };

         auto ptr = std::make_shared<op>(
             op{std::move(request),
                boost::beast::websocket::stream<decltype(move_stream())>{std::move(move_stream())},
                std::move(next)});

         auto p = ptr.get();
         ptr->stream.set_option(std::move(decorator));
         // Capture only the stream, not self, because after returning, there is
         // no longer anything keeping the session alive
         p->stream.async_accept(p->request, std::function<void(const std::error_code&)>(
                                                [ptr = std::move(ptr)](const std::error_code& ec)
                                                {
                                                   if (!ec)
                                                   {
                                                      ptr->next(std::move(ptr->stream));
                                                   }
                                                }));
      }

      http_session(server_state& server) : http_session_base(server)
      {
         logger.add_attribute("Channel", boost::log::attributes::constant(std::string("http")));
      }

      // Start the session
      void run()
      {
         PSIBASE_LOG(logger, debug) << "Accepted connection";
         _timer.reset(new boost::asio::steady_timer(derived_session().stream.get_executor()));
         start_socket_timer();
         do_read();
         // Closed when the server stops, unless it has a request to answer
         server.register_connection(
             std::static_pointer_cast<http_session_base>(derived_session().shared_from_this()));
      }

      SessionType& derived_session() { return static_cast<SessionType&>(*this); }

      auto move_stream()
      {
         auto result = std::move(derived_session().stream);
         _closed     = true;
         _moved      = true;
         _timer->cancel();
         return result;
      }

      void do_read() override
      {
         // Construct a new parser for each message
         parser.emplace();

         // Apply a reasonable limit to the allowed size
         // of the body in bytes to prevent abuse.
         parser->body_limit(server.http_config->max_request_size);
         // Read a request using the parser-oriented interface
         boost::beast::http::async_read(
             derived_session().stream, buffer, *parser,
             boost::beast::bind_front_handler(&http_session::on_read,
                                              derived_session().shared_from_this()));
      }

     protected:
      template <typename Dummy = void>
      void common_shutdown_impl()
      {
         boost::beast::error_code ec;
         derived_session().stream.socket().shutdown(boost::asio::socket_base::shutdown_both, ec);
         if (ec)
         {
            PSIBASE_LOG(logger, warning) << "shutdown: " << ec.message();
         }
         derived_session().stream.socket().close(ec);
         if (ec)
         {
            PSIBASE_LOG(logger, warning) << "close: " << ec.message();
         }
      }
   };  // http_session

}  // namespace psibase::http
