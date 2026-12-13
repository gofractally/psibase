#pragma once

#include <psibase/http_types.hpp>

#include <boost/asio/local/stream_protocol.hpp>
#include <boost/asio/ssl/context.hpp>
#include <boost/beast/websocket/stream_fwd.hpp>
#include <boost/type_erasure/any.hpp>
#include <boost/type_erasure/callable.hpp>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <filesystem>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <string_view>
#include <thread>
#include <vector>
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

   // The answer of a call that chooses its status: the JSON body of a 200,
   // or another status with the reason as text
   struct status_json_result
   {
      unsigned          status = 200;
      std::vector<char> body;
   };
   using status_json_callback = std::function<void(status_json_result)>;
   using status_json_t        = std::function<void(std::vector<char>, status_json_callback)>;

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

   // What a node gives a node that joins by state deltas
   // (doc/consensus/state-deltas.md, "The stream"): the WebSocket at
   // /native/admin/rs/state-delta-stream and the reads beside it. The
   // targets have the names the Rust node gives them, so that a joiner
   // of either node can take from either. Every member is called on a
   // thread that is not the chain's.
   struct delta_stream_config
   {
      using put_type   = std::function<bool(std::vector<unsigned char>)>;
      using alive_type = std::function<bool()>;
      using run_type   = std::function<void(const put_type&, const alive_type&)>;
      // A joiner's one text message, on its connection's thread. Throws
      // if it is not a request (the connection is closed with the
      // reason). The stream it asks for is the function this gives: it
      // is run on a thread of the stream's own and hands each binary
      // message to `put`, which waits while the connection holds its
      // fill and is false when the joiner is gone; `alive` says whether
      // the joiner is still there.
      std::function<run_type(std::string_view)> open;
      // GET /native/admin/rs/state-delta/<rest>: the body, or nothing (404)
      std::function<std::optional<std::vector<char>>(std::string_view)> get;
      // GET /native/admin/rs/delta-set-proof/<rest>: the body, or nothing
      // (404)
      std::function<std::optional<std::vector<char>>(std::string_view)> proof;
      // Delta messages read from the files for all joiners so far
      std::function<std::uint64_t()> read;
      // GET /native/admin/rs/state-delta-set: the body, JSON
      // (state_delta::setStatus)
      std::function<std::string()> set;
      // GET /native/admin/rs/delta-set-attested: the body, JSON
      // (deltaAttest::status)
      std::function<std::string()> attested;
      // Messages a connection holds that are not written yet, the one
      // being written among them: what a joiner that does not read can
      // make the node keep, with the one its thread waits to hand over
      std::size_t outbox = 8;

      // The threads the streams run on. A stream takes a thread that has
      // finished its last stream, or a new one: a thread that has read
      // the database keeps one of its readers for as long as the
      // database is open (psitriStorage.cpp, threadReader), so the
      // readers taken are as many as streams ever ran at once, not as
      // many as streams ever ran.
      //
      // Each stream holds its connection and a handle of the database:
      // the server stops the set before it lets go of either
      // (server_impl::stop). A stream that is told to stop ends at its
      // next message, or within a tenth of a second if it waits.
      struct stream_threads
      {
         stream_threads() = default;
         ~stream_threads();
         stream_threads(const stream_threads&)            = delete;
         stream_threads& operator=(const stream_threads&) = delete;
         // Runs `stream` on a thread of the set. False: the set is
         // stopping, and nothing is run.
         bool run(std::function<void()> stream);
         // Streams that have not ended
         std::uint64_t now() const;
         // No stream is taken after this, the streams that run are told
         // (`stopped`), and all of them have ended when it returns.
         void stop();
         bool stopped() const;

        private:
         void                              work();
         mutable std::mutex                mutex;
         std::condition_variable           wake;
         std::vector<std::thread>          workers;
         std::deque<std::function<void()>> waiting;
         std::size_t                       idle     = 0;
         std::uint64_t                     running  = 0;
         bool                              stopping = false;
      };
      std::shared_ptr<stream_threads> threads = std::make_shared<stream_threads>();
   };

   // How the reason starts when a service's write of the host
   // configuration is refused by a rule of the node (not because the
   // document cannot be read): the request that made the write is answered
   // 403 with the reason, where any other failure of a run of `serve` is a
   // 500. (The Rust node's HOST_CONFIG_REFUSED.)
   inline constexpr std::string_view hostConfigRefused = "host config refused: ";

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
      // The listeners' context: it has the node's certificate and key
      // (tls-cert, tls-key).
      tls_context_ptr tls_context = {};
      // The context of the connections the node makes: the same trust,
      // and neither certificate nor key. A server the node connects to,
      // at an address a service chose, may ask for a client certificate;
      // it is given none. (The Rust node: with_no_client_auth.)
      tls_context_ptr tls_client_context = {};
#endif
      // Database health (gofractally/psibase#2396): the sampler's service,
      // for the routes under /native/admin/health/. Null: not recording,
      // and the routes are not there.
      std::shared_ptr<psibase::health::Service> health = {};
      // State deltas for a node that joins. Null: the targets are not
      // there.
      std::shared_ptr<const delta_stream_config> delta_stream = {};
      push_boot_t         push_boot_async   = {};
      get_config_t        get_perf          = {};
      // GET /native/admin/rs/status: what the node says about itself,
      // with the Rust node's names (psibase/node_status.hpp). Null: the
      // target is not there.
      get_config_t        get_rs_status     = {};
      get_config_t        get_metrics       = {};
      get_config_t        get_keys          = {};
      generic_json_t      new_key           = {};
      // POST /native/admin/keys/prove: the proof that this node holds the
      // key of a claim (psibase/proveKey.hpp). Null: the target is not
      // found.
      status_json_t       prove_key         = {};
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
