#pragma once

#include "http_session.hpp"

#ifdef PSIBASE_ENABLE_SSL

#include <boost/beast/ssl.hpp>

namespace psibase::http
{

   struct tls_http_session : public http_session<tls_http_session>
   {
      tls_http_session(server_state& server, boost::asio::ip::tcp::socket&& socket);

      virtual bool is_secure() const override { return true; }

      void shutdown_impl() override;
      void close_impl(boost::beast::error_code& ec) override;

      SocketEndpoint remote_endpoint() const override;

      void run();

      tls_context_ptr                                    context;
      boost::beast::ssl_stream<boost::beast::tcp_stream> stream;
      // Where the peer is, as it was when the connection was accepted
      // (see tcp_http_session::peer)
      boost::asio::ip::tcp::endpoint peer;
   };

   extern template class http_session<tls_http_session>;

}  // namespace psibase::http

#endif
