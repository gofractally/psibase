// The plan of a reply whose body is rows of the state
// (gofractally/psibase#2431, piece 2): the cases of
// rust/node/psinode-http/src/rows.rs, on the C++ node's twin.

#include "../rows_reply.hpp"

#include <psio/pssz.hpp>

#include <catch2/catch_all.hpp>

#include <tuple>

using namespace psibase;
using namespace psibase::http;

namespace
{
   constexpr std::uint64_t MiB = 1048576;

   // A file of 2 MiB + 10 bytes in three rows, the second in writeOnly.
   HttpRows fileRows()
   {
      return HttpRows{.size    = 2 * MiB + 10,
                      .rowSize = MiB,
                      .rows    = {{static_cast<std::uint32_t>(DbId::service), {1}},
                                  {static_cast<std::uint32_t>(DbId::writeOnly), {2}},
                                  {static_cast<std::uint32_t>(DbId::service), {3}}}};
   }
   HttpReply replyOf(const HttpRows& rows)
   {
      return HttpReply{.status      = HttpStatus::ok,
                       .contentType = "video/mp4",
                       .body        = psio::to_pssz(rows),
                       .headers     = {{"ETag", "\"abc\""}, {std::string(sendRowsHeader), "1"}}};
   }

   struct Asked
   {
      std::string_view                method = "GET";
      std::optional<std::string_view> range;
      std::optional<std::string_view> ifRange;
      std::optional<std::string_view> ifNoneMatch;
   };

   RowsPlan planned(const Asked& asked)
   {
      auto reply = replyOf(fileRows());
      auto plan  = planRows({asked.method, asked.range, asked.ifRange, asked.ifNoneMatch}, reply);
      REQUIRE(plan.has_value());
      CHECK(reply.body.empty());
      CHECK(std::ranges::none_of(reply.headers,
                                 [](const auto& h) { return h.name == sendRowsHeader; }));
      return *plan;
   }

   using Span = std::tuple<int, std::uint64_t, std::uint64_t, std::uint64_t>;
   std::vector<Span> spans(const RowsPlan& plan)
   {
      std::vector<Span> result;
      for (const auto& p : plan.parts)
         result.emplace_back(p.key.at(0), p.rowLen, p.from, p.to);
      return result;
   }
   std::optional<std::string> header(const RowsPlan& plan, std::string_view name)
   {
      for (const auto& [n, v] : plan.set)
         if (n == name)
            return v;
      return std::nullopt;
   }
}  // namespace

TEST_CASE("rows reply: an ordinary reply is left alone", "[rows]")
{
   HttpReply reply{.status = HttpStatus::ok, .body = {'x'}};
   CHECK(!planRows({.method = "GET"}, reply).has_value());
   CHECK(reply.body == std::vector<char>{'x'});
}

TEST_CASE("rows reply: the whole file", "[rows]")
{
   auto plan = planned({});
   CHECK(plan.status == 200);
   CHECK(plan.length == 2 * MiB + 10);
   CHECK(spans(plan) == std::vector<Span>{{1, MiB, 0, MiB}, {2, MiB, 0, MiB}, {3, 10, 0, 10}});
   CHECK(header(plan, "Accept-Ranges") == "bytes");
   CHECK(!header(plan, "Content-Range"));
   CHECK(plan.parts[0].db == DbId::service);
   CHECK(plan.parts[1].db == DbId::writeOnly);
}

TEST_CASE("rows reply: ranges", "[rows]")
{
   const auto size = 2 * MiB + 10;
   auto       text = [](auto... parts) { return (std::string{} + ... + parts); };
   auto       n    = [](std::uint64_t v) { return std::to_string(v); };
   // inside one row
   auto plan = planned({.range = "bytes=5-9"});
   CHECK(plan.status == 206);
   CHECK(plan.length == 5);
   CHECK(spans(plan) == std::vector<Span>{{1, MiB, 5, 10}});
   CHECK(header(plan, "Content-Range") == "bytes 5-9/" + n(size));
   // across a row's end
   auto across = text("bytes=", n(MiB - 1), "-", n(MiB));
   plan        = planned({.range = across});
   CHECK(plan.length == 2);
   CHECK(spans(plan) == std::vector<Span>{{1, MiB, MiB - 1, MiB}, {2, MiB, 0, 1}});
   // from a byte to the end
   auto toEnd = text("bytes=", n(2 * MiB), "-");
   plan       = planned({.range = toEnd});
   CHECK(plan.status == 206);
   CHECK(plan.length == 10);
   CHECK(spans(plan) == std::vector<Span>{{3, 10, 0, 10}});
   // the last n bytes, and more than there are
   plan = planned({.range = "bytes=-11"});
   CHECK(plan.length == 11);
   CHECK(spans(plan) == std::vector<Span>{{2, MiB, MiB - 1, MiB}, {3, 10, 0, 10}});
   auto more = text("bytes=-", n(size + 5));
   CHECK(planned({.range = more}).length == size);
   // an end past the file is the file's end
   auto past = text("bytes=", n(2 * MiB + 9), "-", n(size + 100));
   plan      = planned({.range = past});
   CHECK(plan.length == 1);
   CHECK(spans(plan) == std::vector<Span>{{3, 10, 9, 10}});
   CHECK(header(plan, "Content-Range") == "bytes " + n(size - 1) + "-" + n(size - 1) + "/" + n(size));
   // the first byte alone
   plan = planned({.range = "bytes=0-0"});
   CHECK(plan.status == 206);
   CHECK(spans(plan) == std::vector<Span>{{1, MiB, 0, 1}});
}

TEST_CASE("rows reply: a range that is not answered is the whole file", "[rows]")
{
   for (std::string_view range :
        {"bytes=0-1,5-6", "items=0-1", "bytes=9-5", "bytes=a-b", "bytes=", "bytes=-", "bytes=5"})
   {
      INFO(range);
      CHECK(planned({.range = range}).status == 200);
   }
   // not for a POST
   CHECK(planned({.method = "POST", .range = "bytes=0-1"}).status == 200);
}

TEST_CASE("rows reply: a range outside the file", "[rows]")
{
   const auto size = 2 * MiB + 10;
   for (std::string range :
        {"bytes=" + std::to_string(size) + "-",
         "bytes=" + std::to_string(size + 1) + "-" + std::to_string(size + 2),
         std::string("bytes=-0")})
   {
      INFO(range);
      auto plan = planned({.range = range});
      CHECK(plan.status == 416);
      CHECK(plan.parts.empty());
      CHECK(plan.length == 0);
      CHECK(header(plan, "Content-Range") == "bytes */" + std::to_string(size));
   }
}

TEST_CASE("rows reply: If-None-Match and If-Range", "[rows]")
{
   for (std::string_view asked : {"\"abc\"", "W/\"abc\"", "\"x\", \"abc\"", "*"})
   {
      INFO(asked);
      auto plan = planned({.ifNoneMatch = asked});
      CHECK(plan.status == 304);
      CHECK(plan.set.empty());
      CHECK(plan.parts.empty());
   }
   CHECK(planned({.ifNoneMatch = "\"other\""}).status == 200);
   // If-Range with this version: the range; with another: the file
   CHECK(planned({.range = "bytes=0-0", .ifRange = "\"abc\""}).status == 206);
   CHECK(planned({.range = "bytes=0-0", .ifRange = "\"old\""}).status == 200);
   CHECK(planned({.range = "bytes=0-0", .ifRange = "W/\"abc\""}).status == 200);
}

TEST_CASE("rows reply: HEAD has the length and no rows", "[rows]")
{
   auto plan = planned({.method = "HEAD"});
   CHECK(plan.status == 200);
   CHECK(plan.length == 2 * MiB + 10);
   CHECK(plan.parts.empty());
   // a range is not answered for a HEAD
   plan = planned({.method = "HEAD", .range = "bytes=0-0"});
   CHECK(plan.status == 200);
   CHECK(plan.length == 2 * MiB + 10);
   CHECK(plan.parts.empty());
}

TEST_CASE("rows reply: refusals", "[rows]")
{
   auto refuse = [](auto&& edit) -> std::string
   {
      auto rows  = fileRows();
      auto reply = replyOf(rows);
      bool keep  = edit(rows, reply);
      if (keep)
         reply.body = psio::to_pssz(rows);
      try
      {
         planRows({.method = "GET"}, reply);
      }
      catch (std::runtime_error& e)
      {
         return e.what();
      }
      return "not refused";
   };
   using Catch::Matchers::ContainsSubstring;
   CHECK_THAT(refuse([](auto&, auto& reply) { reply.status = HttpStatus::notFound; return true; }),
              ContainsSubstring("a reply that names rows has status 404, not 200"));
   CHECK_THAT(refuse([](auto&, auto& reply) { reply.body.clear(); return false; }),
              ContainsSubstring("not an HttpRows"));
   CHECK_THAT(refuse([](auto& rows, auto&) { rows.rowSize = 0; return true; }),
              ContainsSubstring("rowSize 0 is not in 1..=8388608"));
   CHECK_THAT(refuse([](auto& rows, auto&) { rows.rowSize = maxRowSize + 1; return true; }),
              ContainsSubstring("rowSize"));
   CHECK_THAT(refuse([](auto& rows, auto&) { rows.size = 0; return true; }),
              ContainsSubstring("3 rows for 0 bytes in rows of 1048576"));
   CHECK_THAT(refuse([](auto& rows, auto&) { rows.size = 2 * MiB; return true; }),
              ContainsSubstring("3 rows"));
   CHECK_THAT(refuse([](auto& rows, auto&) { rows.size = 3 * MiB + 1; return true; }),
              ContainsSubstring("3 rows"));
   CHECK_THAT(refuse([](auto& rows, auto&)
                     {
                        rows.rows[1].db = static_cast<std::uint32_t>(DbId::subjective);
                        return true;
                     }),
              ContainsSubstring("is not service or writeOnly"));
   CHECK_THAT(refuse([](auto& rows, auto&)
                     {
                        rows.rows[1].db = static_cast<std::uint32_t>(DbId::native);
                        return true;
                     }),
              ContainsSubstring("database 2 is not service or writeOnly"));
   CHECK_THAT(refuse([](auto& rows, auto&)
                     {
                        rows.rowSize = 1;
                        rows.size    = maxRows + 1;
                        rows.rows.assign(maxRows + 1, HttpRow{});
                        return true;
                     }),
              ContainsSubstring("65537 rows, more than 65536"));
}

TEST_CASE("rows reply: what the node sets is exposed where the reply exposes", "[rows]")
{
   std::vector<std::pair<std::string, std::string>> set = {{"Accept-Ranges", "bytes"},
                                                           {"Content-Range", "bytes 0-0/9"}};
   // the two are added once, whatever their case there
   CHECK(exposeRowsHeaders("ETag, content-range", set) == "ETag, content-range, Accept-Ranges");
   // everything is exposed already
   CHECK(exposeRowsHeaders("*", set) == "*");
   CHECK(exposeRowsHeaders("", set) == "Accept-Ranges, Content-Range");
}

TEST_CASE("rows reply: a part is read and checked", "[rows]")
{
   rows_body::value_type body;
   auto part = [](char key, std::uint64_t from, std::uint64_t to)
   { return RowPart{.db = DbId::service, .key = {key}, .rowLen = 100, .from = from, .to = to}; };
   std::vector<std::string> faults;
   body.fault = [&](const std::string& why) { faults.push_back(why); };
   body.read  = [](DbId db, std::span<const char> key) -> std::optional<std::vector<char>>
   {
      if (db == DbId::service && key.size() == 1 && key[0] == 1)
         return std::vector<char>(100, 7);
      if (db == DbId::service && key.size() == 1 && key[0] == 2)
         return std::vector<char>(99, 7);
      return std::nullopt;
   };
   boost::beast::http::response_header<> h;
   auto send = [&](std::vector<RowPart> parts)
   {
      body.parts = std::move(parts);
      rows_body::writer           writer(h, body);
      boost::beast::error_code    ec;
      std::vector<std::size_t>    sizes;
      while (auto next = writer.get(ec))
      {
         sizes.push_back(next->first.size());
         if (!next->second)
            break;
      }
      return std::pair{sizes, static_cast<bool>(ec)};
   };
   CHECK(send({part(1, 0, 100), part(1, 10, 15)}) ==
         std::pair{std::vector<std::size_t>{100, 5}, false});
   CHECK(faults.empty());
   CHECK(send({part(1, 0, 100), part(2, 0, 100)}) == std::pair{std::vector<std::size_t>{100}, true});
   REQUIRE(faults.size() == 1);
   CHECK(faults[0] == "row 02 of the reply has 99 bytes, not 100");
   CHECK(send({part(3, 0, 100)}) == std::pair{std::vector<std::size_t>{}, true});
   REQUIRE(faults.size() == 2);
   CHECK(faults[1] == "row 03 of the reply is not in the state");
}
