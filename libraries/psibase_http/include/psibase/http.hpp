#pragma once

#include <psibase/http_types.hpp>

#include <boost/asio/local/stream_protocol.hpp>
#include <boost/asio/ssl/context.hpp>
#include <boost/beast/websocket/stream_fwd.hpp>
#include <boost/type_erasure/any.hpp>
#include <boost/type_erasure/callable.hpp>
#include <chrono>
#include <filesystem>
#include <optional>
#include <psibase/SystemContext.hpp>
#include <psibase/trace.hpp>
#include <shared_mutex>

namespace psibase::health
{
   class Service;
}

namespace psibase::http
{
   using push_transaction_result   = std::variant<TransactionTrace, std::string>;
   using push_transaction_callback = std::function<void(push_transaction_result)>;

   using push_boot_t =
       std::function<void(std::vector<char> packed_signed_transactions, push_transaction_callback)>;

   using accept_p2p_websocket1 = boost::beast::websocket::stream<tcp_stream>;
#ifdef PSIBASE_ENABLE_SSL
   using accept_p2p_websocket2 = boost::beast::websocket::stream<ssl_stream>;
#endif
   using accept_p2p_websocket3 = boost::beast::websocket::stream<local_stream>;

   using accept_p2p_websocket_t = boost::type_erasure::any<boost::mpl::vector<
       boost::type_erasure::relaxed,
       boost::type_erasure::copy_constructible<>,
       boost::type_erasure::constructible<boost::type_erasure::_self(boost::type_erasure::_self&&)>,
       boost::type_erasure::callable<void(accept_p2p_websocket1&&)>,
#ifdef PSIBASE_ENABLE_SSL
       boost::type_erasure::callable<void(accept_p2p_websocket2&&)>,
#endif
       boost::type_erasure::callable<void(accept_p2p_websocket3&&)>>>;

   using connect_result   = std::optional<std::string>;
   using connect_callback = std::function<void(connect_result)>;
   using connect_t        = std::function<void(std::vector<char>, connect_callback)>;

   using get_config_result   = std::function<std::vector<char>()>;
   using get_config_callback = std::function<void(get_config_result)>;
   using get_config_t        = std::function<void(get_config_callback)>;

   using generic_json_result   = std::variant<std::string, std::function<std::vector<char>()>>;
   using generic_json_callback = std::function<void(generic_json_result)>;
   using generic_json_t        = std::function<void(std::vector<char>, generic_json_callback)>;

   using unlock_keyring_t = connect_t;
   using lock_keyring_t   = connect_t;

   using get_pkcs11_tokens_t = std::function<void(generic_json_callback)>;

   struct http_status
   {
      std::optional<bool> slow;
      unsigned    startup : 1;
      unsigned    shutdown : 1;
      unsigned    needgenesis : 1;
      // The node's producer has no consensus record on its chain and
      // signs nothing until its wait is over (libraries/net: blocknet.hpp,
      // "the wait"). How long is in the node's log, once a minute.
      unsigned    recordwait : 1;
      friend bool operator==(const http_status&, const http_status&) = default;
   };
   /// The JSON of an `http_status` is the list of the names of the states
   /// that are set: `["startup","needgenesis"]`.
   inline std::vector<std::string_view> statusNames(http_status obj)
   {
      std::vector<std::string_view> result;
      if (!obj.slow.has_value())
         result.push_back("storage-pressure-unavailable");
      else if (*obj.slow)
         result.push_back("slow");
      if (obj.startup)
         result.push_back("startup");
      if (obj.shutdown)
         result.push_back("shutdown");
      if (obj.needgenesis)
         result.push_back("needgenesis");
      if (obj.recordwait)
         result.push_back("consensus-record-wait");
      return result;
   }
   inline http_status atomic_set_field(std::atomic<http_status>& status, auto&& f)
   {
      auto current = status.load();
      while (true)
      {
         auto next = current;
         f(next);
         if (next == current)
            return next;
         if (status.compare_exchange_weak(current, next))
            return next;
      }
   }

   template <bool Secure>
   struct tcp_listen_spec
   {
      boost::asio::ip::tcp::endpoint endpoint;
   };
   using local_listen_spec = boost::asio::local::stream_protocol::endpoint;
   using listen_spec =
       std::variant<tcp_listen_spec<false>, tcp_listen_spec<true>, local_listen_spec>;
   listen_spec parse_listen(const std::string& s);
   template <bool Secure>
   tcp_listen_spec<Secure> parse_listen_tcp(const std::string&);
   local_listen_spec       parse_listen_local(const std::string&);

   struct any_listen_spec
   {
      std::string                   protocol;
      std::optional<std::string>    path;
      std::optional<std::string>    address;
      std::optional<unsigned short> port;
   };
   PSIO_REFLECT(any_listen_spec, protocol, path, address, port)

   /// The JSON of a `listen_spec` is that of an `any_listen_spec`:
   /// `{"protocol":"http"|"https","address":…,"port":…}` or
   /// `{"protocol":"local","path":…}`.
   any_listen_spec to_any_listen_spec(const listen_spec&);
   /// Throws `std::runtime_error` when the protocol is unknown, a member the
   /// protocol needs is missing, or the address does not parse.
   listen_spec from_any_listen_spec(const any_listen_spec&);

   std::string to_string(const listen_spec&);

#ifdef PSIBASE_ENABLE_SSL
   using tls_context_ptr = std::shared_ptr<boost::asio::ssl::context>;
#endif

   // What became of the queries that named a block
   // (`Psibase-At-Least-Block`, gofractally/psibase#2425) since the process
   // started: parked, and of those answered at their block or when their
   // wait ended; and not parked because the session had its limit parked,
   // the request presented no session, or the block was too far ahead. A
   // query whose block was the head already is counted in none.
   struct QueryWaits
   {
      std::uint64_t parked       = 0;
      std::uint64_t atBlock      = 0;
      std::uint64_t waitEnded    = 0;
      std::uint64_t sessionLimit = 0;
      std::uint64_t noSession    = 0;
      std::uint64_t tooFar       = 0;
      PSIO_REFLECT(QueryWaits, parked, atBlock, waitEnded, sessionLimit, noSession, tooFar)
   };
   QueryWaits queryWaits();

   struct http_config
   {
      uint32_t                 num_threads      = {};
      uint32_t                 max_request_size = {};
      std::atomic<int64_t>     idle_timeout_us  = {};
      std::vector<listen_spec> listen           = {};
      // UI events (gofractally/psibase#2311): whether this node keeps them
      // and delivers them to WebSockets that subscribe. Off, an emit costs
      // the node nothing but the call.
      bool ui_events = true;
#ifdef PSIBASE_ENABLE_SSL
      tls_context_ptr tls_context = {};
#endif
      // Database health (gofractally/psibase#2396): the sampler's service,
      // for the routes under /native/admin/health/. Null: not recording,
      // and the routes are not there.
      std::shared_ptr<psibase::health::Service> health = {};
      push_boot_t         push_boot_async   = {};
      get_config_t        get_perf          = {};
      get_config_t        get_metrics       = {};
      get_config_t        get_keys          = {};
      generic_json_t      new_key           = {};
      unlock_keyring_t    unlock_keyring    = {};
      lock_keyring_t      lock_keyring      = {};
      get_pkcs11_tokens_t get_pkcs11_tokens = {};
      // This contains some cached state that the reader thread might modify
      mutable std::atomic<http_status> status;

      mutable std::shared_mutex mutex;
   };

   struct server_impl;

   class HttpConnector
   {
     public:
      explicit HttpConnector(server_impl* state);
      using AddSocketFn = std::function<void(const std::shared_ptr<Socket>&)>;
      void operator()(std::span<const char> data, const AddSocketFn& add);

     private:
      server_impl* state;
   };

   class server_service : public boost::asio::execution_context::service
   {
     public:
      using key_type = server_service;
      explicit server_service(boost::asio::execution_context& ctx);
      server_service(boost::asio::execution_context&           ctx,
                     const std::shared_ptr<const http_config>& http_config,
                     const std::shared_ptr<SharedState>&       sharedState);
      void start();
      void stop() noexcept;
      void async_close(bool restart, std::function<void()>);

      // The result must not be used after the server_service is
      // destroyed
      HttpConnector get_connector();

     private:
      void                         shutdown() noexcept override;
      std::shared_ptr<server_impl> impl;
   };

}  // namespace psibase::http
