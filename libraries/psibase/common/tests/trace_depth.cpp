// The limit on call depth and the trace (gofractally/psibase#2409).
//
// A trace nests one ActionTrace for each call that was open: ActionTrace ->
// innerTraces (its elements) -> InnerTrace -> the variant's alternative ->
// ActionTrace, four levels of the encoding for each. The encoding has
// psio::kMaxValidationDepth = 64 levels. With the root at level 0, the
// first ActionTrace is at level 3 and the k-th at 3 + 4(k - 1); the deepest
// thing in it is the text of a console line (InnerTrace, alternative,
// ConsoleTrace, its characters), 4 levels below. A trace whose chain is K
// ActionTraces long therefore reaches level 4K + 3, and one more for every
// record or tuple it is a member of. The node packs it as a member of a
// tuple ((id, trace), (id, trace, token)) and services keep it as a member
// of a row: 4K + 4 <= 64, K <= 15. The first ActionTrace is the action the
// node started, so 14 calls may be open below it: ConfigRow::callDepthCeiling.
//
// These tests build that trace and prove both sides: 15 packs everywhere a
// trace is packed, and 16 does not. If the encoding or the trace types
// change, they say what the ceiling has to become.
//
// The twin is rust/psibase/tests/trace_depth.rs.
#include <psibase/crypto.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/trace.hpp>
#include <psio/to_hex.hpp>
#include <psio/json.hpp>

#include <catch2/catch_all.hpp>

using namespace psibase;

namespace
{
   // A chain of `k` ActionTraces with every optional part present at every
   // level, the deepest included: arguments, a return value, an error, a
   // console line before the call.
   ActionTrace chain(unsigned k)
   {
      ActionTrace a;
      a.action.sender  = AccountNumber{"alice"};
      a.action.service = AccountNumber{"bob"};
      a.action.method  = MethodNumber{"method"};
      a.action.rawData = {1, 2, 3};
      a.rawRetval      = {4};
      a.totalTime      = std::chrono::nanoseconds{5};
      a.error          = "error";
      a.innerTraces.emplace_back(ConsoleTrace{"console"});
      if (k > 1)
         a.innerTraces.emplace_back(chain(k - 1));
      return a;
   }
   TransactionTrace deepTrace(unsigned k)
   {
      TransactionTrace t;
      t.actionTraces.push_back(chain(k));
      t.error = "error";
      return t;
   }

   // A row that holds a trace, as the transaction service's rows do
   struct TraceRow
   {
      Checksum256      id;
      std::uint32_t    blockNum;
      TransactionTrace trace;
   };
   PSIO_REFLECT(TraceRow, id, blockNum, trace)

   template <typename T>
   bool packs(const T& value)
   {
      std::vector<char> out;
      if (!psio::encode_pssz_checked(psio::pssz{}, value, out).ok())
         return false;
      // What was written is read back by the checking reader.
      return psio::validate_pssz<T>(std::span<const char>(out)).ok();
   }

   // Every shape a trace is packed in: alone (the tester, a binary reply),
   // with its id (onTransaction callbacks), with its id and a token (the
   // continuation of a run), in a row.
   bool packsEverywhere(const TransactionTrace& t)
   {
      std::vector<char> token{1};
      return packs(t) && packs(std::tuple(Checksum256{}, t)) &&
             packs(std::tuple(Checksum256{}, t, std::optional{token})) &&
             packs(TraceRow{{}, 1, t});
   }

   bool jsonRoundTrips(const TransactionTrace& t)
   {
      std::string text;
      if (!psio::encode_json_checked(psio::ijson{}, t, text).ok())
         return false;
      try
      {
         return psio::to_pssz(psio::from_ijson<TransactionTrace>(text)) == psio::to_pssz(t);
      }
      catch (...)
      {
         return false;
      }
   }

   const unsigned deepest = ConfigRow::callDepthCeiling + 1;
}  // namespace

TEST_CASE("the deepest trace the call depth limit allows packs everywhere")
{
   // The derivation, checked against the library
   CHECK(4 * deepest + 3 + 1 == psio::kMaxValidationDepth);

   CHECK(ConfigRow{}.callDepthLimit() == ConfigRow::callDepthCeiling);
   CHECK(packsEverywhere(deepTrace(deepest)));
   CHECK(jsonRoundTrips(deepTrace(deepest)));
}

TEST_CASE("the call depth ceiling is the largest: one deeper has no encoding")
{
   auto over = deepTrace(deepest + 1);
   CHECK(!packs(over));
   CHECK(!packs(std::tuple(Checksum256{}, over)));
   CHECK(!packs(TraceRow{{}, 1, over}));
   CHECK(!packsEverywhere(over));
#ifndef __wasm32__
   // (In a service a reader's failure is the service's abort: there is
   // nothing to catch.)
   CHECK(!jsonRoundTrips(over));
#endif
   // (The deepest has one level to spare when it is not a member of
   // anything, and none as a member: a member of a member has no encoding.)
   CHECK(!packs(std::optional{TraceRow{{}, 1, deepTrace(deepest)}}));
}

TEST_CASE("packing a trace that has no encoding gives the cut trace")
{
   for (bool failed : {true, false})
   {
      auto deep = deepTrace(deepest + 5);
      if (!failed)
         deep.error.reset();
      REQUIRE(!packs(deep));

      auto bytes = packTrace(deep);
      auto cut   = psio::from_pssz<TransactionTrace>(bytes);
      CHECK(isCutTrace(cut));
      CHECK(cut.error == deep.error);
      auto& note = std::get<ConsoleTrace>(cut.actionTraces.at(0).innerTraces.at(0).inner).console;
      CHECK(note.find("max depth exceeded") != std::string::npos);
      CHECK(note.ends_with("its action traces are omitted."));

      Checksum256 id;
      id[0]       = 7;
      auto packed = packWithTrace(deep, [&](const TransactionTrace& t)
                                  { return std::tuple(id, std::cref(t)); });
      auto [gotId, gotTrace] = psio::from_pssz<std::tuple<Checksum256, TransactionTrace>>(packed);
      CHECK(gotId == id);
      CHECK(isCutTrace(gotTrace));
      CHECK(gotTrace.error == deep.error);
   }

   // A trace that has an encoding is packed as it is.
   auto fine = deepTrace(deepest);
   CHECK(!isCutTrace(fine));
   CHECK(packTrace(fine) == psio::to_pssz(fine));
   CHECK(packWithTrace(fine, [&](const TransactionTrace& t)
                       { return std::tuple(Checksum256{}, std::cref(t)); }) ==
         psio::to_pssz(std::tuple(Checksum256{}, fine)));
}

TEST_CASE("a ConfigRow stored before the call limits reads their defaults")
{
   // maxKeySize 1, maxValueSize 2, maxBlockSize 3, maxUiEvents 8192,
   // maxHistoryEvents 57344: the row as it was written before
   // maxCallDepth and maxServicesPerTransaction existed.
   std::vector<char> old;
   REQUIRE(psio::from_hex("140100000002000000030000000020000000e00000", old));
   REQUIRE(psio::validate_strict<ConfigRow>(psio::pssz{}, std::span<const char>(old)).ok());
   auto row = psio::from_pssz<ConfigRow>(psio::trusted{std::span<const char>(old)});
   CHECK(row.maxKeySize == 1);
   CHECK(row.maxHistoryEvents == 57344);
   CHECK(!row.maxCallDepth);
   CHECK(!row.maxServicesPerTransaction);
   CHECK(row.callDepthLimit() == ConfigRow::callDepthCeiling);
   CHECK(row.callDepthLimit() == 14);
   CHECK(row.servicesLimit() == 32);

   // A row that sets neither is written as it always was: genesis and a
   // chain that never changed them have the same bytes as before.
   CHECK(psio::to_pssz(row) == old);
   CHECK(psio::to_hex(psio::to_pssz(ConfigRow{})) ==
         "148000000000008000000040000020000000E00000");

   // And one that sets them
   row.maxCallDepth              = 9;
   row.maxServicesPerTransaction = 17;
   auto bytes                    = psio::to_pssz(row);
   REQUIRE(psio::validate_strict<ConfigRow>(psio::pssz{}, std::span<const char>(bytes)).ok());
   auto back = psio::from_pssz<ConfigRow>(psio::trusted{std::span<const char>(bytes)});
   CHECK(back.callDepthLimit() == 9);
   CHECK(back.servicesLimit() == 17);
}

TEST_CASE("the call limits have a range the node holds every writer to")
{
   auto with = [](std::optional<std::uint32_t> depth, std::optional<std::uint32_t> services)
   {
      ConfigRow row;
      row.maxCallDepth              = depth;
      row.maxServicesPerTransaction = services;
      return std::string_view{row.callLimitsError() ? row.callLimitsError() : ""};
   };
   auto d0 = ConfigRow::callDepthFloor, d1 = ConfigRow::callDepthCeiling;
   auto s0 = ConfigRow::servicesPerTransactionFloor, s1 = ConfigRow::servicesPerTransactionCeiling;
   CHECK(with({}, {}) == "");
   CHECK(with(d0, s0) == "");
   CHECK(with(d1, s1) == "");
   for (std::uint32_t depth : {0u, 1u, d0 - 1})
      CHECK(with(depth, {}) == "maxCallDepth too small for the transaction that sets it");
   CHECK(with(d1 + 1, {}) == "maxCallDepth too big for a trace to be encoded");
   for (std::uint32_t services : {0u, 1u, s0 - 1})
      CHECK(with({}, services) ==
            "maxServicesPerTransaction too small for the transaction that sets it");
   CHECK(with({}, s1 + 1) == "maxServicesPerTransaction too big");
   // The defaults are within the range.
   CHECK(d0 <= ConfigRow{}.callDepthLimit());
   CHECK(s0 <= ConfigRow{}.servicesLimit());
}

TEST_CASE("a ConfigRow has one encoding")
{
   auto strict = [](const std::vector<char>& bytes)
   { return psio::validate_strict<ConfigRow>(psio::pssz{}, std::span<const char>(bytes)).ok(); };
   auto canonical = psio::to_pssz(ConfigRow{});
   REQUIRE(canonical.at(0) == 0x14);
   CHECK(strict(canonical));
   // The two absent members spelled out
   auto spelled = canonical;
   spelled[0]   = 0x16;
   spelled.push_back(0x16);
   spelled.push_back(0x16);
   CHECK(!strict(spelled));
   // Bytes after the row
   auto longer = canonical;
   longer.push_back(0);
   CHECK(!strict(longer));
}
