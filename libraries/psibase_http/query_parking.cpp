#include "query_parking.hpp"

#include <psibase/http.hpp>

#include <atomic>
#include <random>
#include <vector>

namespace psibase::http
{
   namespace
   {
      struct Counters
      {
         std::atomic<std::uint64_t> parked{0};
         std::atomic<std::uint64_t> atBlock{0};
         std::atomic<std::uint64_t> waitEnded{0};
         std::atomic<std::uint64_t> sessionLimit{0};
         std::atomic<std::uint64_t> noSession{0};
         std::atomic<std::uint64_t> tooFar{0};
      };
      Counters counters;
      void     count(std::atomic<std::uint64_t>& counter)
      {
         counter.fetch_add(1, std::memory_order_relaxed);
      }

      std::string_view trim(std::string_view text)
      {
         auto blank = [](char c) { return c == ' ' || c == '\t'; };
         while (!text.empty() && blank(text.front()))
            text.remove_prefix(1);
         while (!text.empty() && blank(text.back()))
            text.remove_suffix(1);
         return text;
      }

      // The value of the cookie `name`, if the request has one that is not
      // empty. Names are case-sensitive; blanks around a name are not part
      // of it, as the services read it.
      std::optional<std::string_view> cookie(const parked_request& req, std::string_view name)
      {
         for (auto [iter, end] = req.equal_range(boost::beast::http::field::cookie); iter != end;
              ++iter)
         {
            std::string_view rest = iter->value();
            while (true)
            {
               auto semicolon = rest.find(';');
               auto pair      = rest.substr(0, semicolon);
               if (auto at = pair.find('='); at != std::string_view::npos)
               {
                  auto value = trim(pair.substr(at + 1));
                  if (trim(pair.substr(0, at)) == name && !value.empty())
                     return value;
               }
               if (semicolon == std::string_view::npos)
                  break;
               rest.remove_prefix(semicolon + 1);
            }
         }
         return std::nullopt;
      }

      // FNV-1a over a key of this process, the kind and the credential:
      // the table of sessions holds no secret, and two sessions that share
      // a hash share a limit.
      std::uint64_t hashSession(unsigned char kind, std::string_view value)
      {
         static const std::uint64_t key = []
         {
            std::random_device rd;
            return (std::uint64_t{rd()} << 32) ^ rd();
         }();
         std::uint64_t hash = 0xcbf29ce484222325ull ^ key;
         auto          mix  = [&](unsigned char byte)
         {
            hash ^= byte;
            hash *= 0x100000001b3ull;
         };
         mix(kind);
         for (unsigned char byte : value)
            mix(byte);
         // A last round, so that the key reaches every bit of a short value
         hash ^= hash >> 32;
         hash *= 0x9e3779b97f4a7c15ull;
         hash ^= hash >> 29;
         return hash;
      }
   }  // namespace

   QueryWaits queryWaits()
   {
      auto read = [](const std::atomic<std::uint64_t>& v)
      { return v.load(std::memory_order_relaxed); };
      return {.parked       = read(counters.parked),
              .atBlock      = read(counters.atBlock),
              .waitEnded    = read(counters.waitEnded),
              .sessionLimit = read(counters.sessionLimit),
              .noSession    = read(counters.noSession),
              .tooFar       = read(counters.tooFar)};
   }

   std::optional<BlockNum> atLeastBlock(const parked_request& req)
   {
      auto [iter, end] = req.equal_range(atLeastBlockHeader);
      if (iter == end)
         return std::nullopt;
      auto digits = trim(iter->value());
      if (++iter != end)
         return std::nullopt;
      if (digits.empty())
         return std::nullopt;
      std::uint64_t value = 0;
      for (char c : digits)
      {
         if (c < '0' || c > '9')
            return std::nullopt;
         value = value * 10 + static_cast<unsigned>(c - '0');
         // A number that is no block number
         if (value > 0xffffffffull)
            return std::nullopt;
      }
      return static_cast<BlockNum>(value);
   }

   bool isQuery(const parked_request& req, std::string_view target)
   {
      namespace bhttp = boost::beast::http;
      if (!target.starts_with('/') || target.starts_with("/native/") ||
          req.find(bhttp::field::upgrade) != req.end())
         return false;
      auto path = target.substr(0, target.find('?'));
      if (req.method() == bhttp::verb::get)
         return true;
      if (req.method() == bhttp::verb::post)
         return path.ends_with("/graphql");
      return false;
   }

   std::optional<std::uint64_t> sessionOf(const parked_request& req)
   {
      if (auto iter = req.find(boost::beast::http::field::authorization); iter != req.end())
         if (auto value = trim(iter->value()); !value.empty())
            return hashSession(0, value);
      if (auto value = cookie(req, "__Host-SESSION"))
         return hashSession(1, *value);
      if (auto value = cookie(req, "__Secure-ANON"))
         return hashSession(2, *value);
      return std::nullopt;
   }

   QueryParking::QueryParking(boost::asio::io_context& ioc, std::function<BlockNum()> head)
       : head(std::move(head)), timer(ioc)
   {
   }

   bool QueryParking::park(BlockNum                     block,
                           BlockNum                     headNow,
                           std::optional<std::uint64_t> session,
                           clock::time_point            arrival,
                           Resume                       resume)
   {
      if (headNow >= block)
         return false;
      if (block - headNow > maxAhead)
      {
         count(counters.tooFar);
         return false;
      }
      if (!session)
      {
         count(counters.noSession);
         return false;
      }
      {
         std::lock_guard lock{mutex};
         auto&           mine = perSession[*session];
         if (stopped || records.size() >= maxParked || mine >= maxPerSession)
         {
            if (mine == 0)
               perSession.erase(*session);
            count(counters.sessionLimit);
            return false;
         }
         ++mine;
         records.emplace(next++, Record{block, arrival + blockInterval + waitMargin, *session,
                                        std::move(resume)});
         count(counters.parked);
         if (!armed)
            arm();
      }
      return true;
   }

   // Caller holds the mutex
   void QueryParking::arm()
   {
      armed = true;
      timer.expires_after(tick);
      timer.async_wait(
          [self = shared_from_this()](const boost::system::error_code& ec)
          {
             if (!ec)
                self->look();
          });
   }

   // The published head is read here and nowhere on the thread that
   // executes blocks: that thread does nothing for a parked request and is
   // told nothing. A request read the head before it was parked and every
   // look reads it again, so a block published in between is not missed.
   void QueryParking::look()
   {
      std::vector<Resume> released;
      {
         std::lock_guard lock{mutex};
         armed = false;
         if (stopped)
            return;
         const auto headNow = head();
         const auto now     = clock::now();
         for (auto iter = records.begin(); iter != records.end();)
         {
            auto& record  = iter->second;
            bool  reached = headNow >= record.block;
            if (reached || now >= record.deadline)
            {
               count(reached ? counters.atBlock : counters.waitEnded);
               if (auto pos = perSession.find(record.session);
                   pos != perSession.end() && --pos->second == 0)
                  perSession.erase(pos);
               released.push_back(std::move(record.resume));
               iter = records.erase(iter);
            }
            else
               ++iter;
         }
         if (!records.empty())
            arm();
      }
      for (auto& resume : released)
         resume();
   }

   void QueryParking::stop()
   {
      std::vector<Resume> released;
      {
         std::lock_guard lock{mutex};
         stopped = true;
         timer.cancel();
         for (auto& [_, record] : records)
            released.push_back(std::move(record.resume));
         records.clear();
         perSession.clear();
      }
      for (auto& resume : released)
         resume();
   }
}  // namespace psibase::http
