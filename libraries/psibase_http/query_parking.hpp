#pragma once

#include <boost/asio/io_context.hpp>
#include <boost/asio/steady_timer.hpp>
#include <boost/beast/http/message.hpp>
#include <boost/beast/http/vector_body.hpp>
#include <psibase/block.hpp>

#include <chrono>
#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <string_view>
#include <unordered_map>

// A query that names a block (gofractally/psibase#2425; the Rust node's
// rules: rust/node/psinode-http/src/parking.rs, NOTES.md "A query that
// names a block"; the test both nodes run:
// programs/psinode/tests/test_at_least_block.py).
//
// A query may carry `Psibase-At-Least-Block: N`. It is a request to wait,
// never a condition for answering: a request whose block has not been
// published is held (parked) until it is, or until a block interval and
// half a second after the request arrived, and then runs against the head
// as it is. A parked request holds no thread.
namespace psibase
{
   struct SharedState;
}
namespace psibase::http
{
   using parked_request = boost::beast::http::request<boost::beast::http::vector_body<char>>;

   inline constexpr std::string_view atLeastBlockHeader = "Psibase-At-Least-Block";
   inline constexpr std::string_view waitedHeader       = "Psibase-Waited";

   // The block the request names: its header is there once and is one
   // decimal number that is a block number. Anything else is as if the
   // header were absent.
   std::optional<BlockNum> atLeastBlock(const parked_request& req);
   // A GET, or a POST whose path ends in /graphql, that is not the node's
   // own (a native endpoint, an upgrade, a target that is not a path).
   // `target` is the request's target without scheme and host.
   bool isQuery(const parked_request& req, std::string_view target);
   // Whom a parked request is counted against: the credential the request
   // presents, unchecked (only a service can check it): the Authorization
   // field, else the cookie __Host-SESSION, else the cookie __Secure-ANON.
   // Kept as a hash under a key of this process. Nothing: it presents none.
   std::optional<std::uint64_t> sessionOf(const parked_request& req);

   class QueryParking : public std::enable_shared_from_this<QueryParking>
   {
     public:
      using clock = std::chrono::steady_clock;
      // The wait ends this long after a block interval from the arrival
      static constexpr std::chrono::milliseconds blockInterval{1000};
      static constexpr std::chrono::milliseconds waitMargin{500};
      // A block further ahead than this is not waited for
      static constexpr BlockNum maxAhead = 3;
      // What one session, and all of them, may have parked at a time
      static constexpr std::uint32_t maxPerSession = 8;
      static constexpr std::uint32_t maxParked     = 4096;
      // How often the published head is looked at while anything is parked
      static constexpr std::chrono::milliseconds tick{1};

      // Called once, when the wait is over, on a thread of the server: it
      // gives the request back to its connection.
      using Resume = std::function<void()>;

      QueryParking(boost::asio::io_context& ioc, std::function<BlockNum()> head);

      // What becomes of a request that names `block`, the published head
      // being `head`. True: it is parked, and `resume` is called when its
      // block is published or its wait has ended. False: it runs now
      // (counted as too far, without a session or over the limit, or not
      // counted at all when the head is there already).
      bool park(BlockNum                     block,
                BlockNum                     head,
                std::optional<std::uint64_t> session,
                clock::time_point            arrival,
                Resume                       resume);
      // Every parked request is given back now (the server is stopping)
      void stop();

     private:
      struct Record
      {
         BlockNum          block;
         clock::time_point deadline;
         std::uint64_t     session;
         Resume            resume;
      };
      void arm();
      void look();

      std::function<BlockNum()> head;
      std::mutex                mutex;
      boost::asio::steady_timer timer;
      bool                      armed   = false;
      bool                      stopped = false;
      std::uint64_t             next    = 0;
      // By the order of arrival; the list is short (maxParked at most, and
      // every record leaves within a second and a half)
      std::map<std::uint64_t, Record>                  records;
      std::unordered_map<std::uint64_t, std::uint32_t> perSession;
   };
}  // namespace psibase::http
