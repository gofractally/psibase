// The answer to a refused push (doc/consensus/host-api.md, section 16) as its
// one maker makes it: services/system/PushRefusal.hpp, which RTransact
// answers with. Native: the maker calls no host function, so the objects
// here are the ones the service writes for the same trace.

#include <services/system/Accounts.hpp>
#include <services/system/PushRefusal.hpp>
#include <services/system/RTransact.hpp>

#include <psio/json_value.hpp>

#include <catch2/catch_all.hpp>

#include <cstdio>
#include <fstream>
#include <iterator>

using namespace psibase;
using namespace SystemService;

namespace
{
   constexpr AccountNumber transact{"transact"};

   Checksum256 someId()
   {
      Checksum256 id{};
      for (std::size_t i = 0; i < id.size(); ++i)
         id[i] = static_cast<std::uint8_t>(0xa0 + i);
      return id;
   }
   const std::string idHex = "a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf";

   Action act(std::string_view sender, std::string_view service, std::string_view method, char arg)
   {
      return Action{AccountNumber{sender}, AccountNumber{service}, MethodNumber{method}, {arg}};
   }

   ActionTrace called(const Action& action, std::optional<std::string> error = {})
   {
      ActionTrace result;
      result.action    = action;
      result.totalTime = std::chrono::nanoseconds{0};
      result.error     = std::move(error);
      return result;
   }

   // A transaction of three actions, and what a node that keeps the calls
   // shows of running it: Transact's own action, which calls the
   // authorization of each action before the action itself. `failAt` is the
   // action that fails with `error`; `authFails` fails the authorization of
   // that action instead.
   struct Run
   {
      Transaction      trx;
      TransactionTrace trace;
   };
   Run run(std::size_t                 failAt,
           std::string                 error,
           std::optional<std::uint8_t> cause,
           bool                        authFails = false)
   {
      Run result;
      result.trx.actions = {act("alice", "tokens", "credit", 1), act("alice", "tokens", "transfer", 2),
                            act("alice", "nft", "debit", 3)};
      ActionTrace top = called(act("", "transact", "execTrx", 0));
      for (std::size_t i = 0; i < result.trx.actions.size(); ++i)
      {
         const auto& action = result.trx.actions[i];
         top.innerTraces.emplace_back(ConsoleTrace{"checking"});
         top.innerTraces.emplace_back(
             called(act("transact", "auth-sig", "checkAuthSys", static_cast<char>(i)),
                    i == failAt && authFails ? std::optional{error} : std::nullopt));
         if (i == failAt && authFails)
            break;
         top.innerTraces.emplace_back(
             called(action, i == failAt ? std::optional{error} : std::nullopt));
         if (i == failAt)
            break;
      }
      top.error = error;
      result.trace.actionTraces.push_back(std::move(top));
      result.trace.error = error;
      result.trace.cause = cause;
      return result;
   }

   PushRefusal refusal(const Run& r, bool withTrx = true)
   {
      const auto                              trace = psio::to_pssz(r.trace);
      const auto                              trx   = psio::to_pssz(r.trx);
      const psio::pssz_view<TransactionTrace> ran{std::span<const char>(trace)};
      std::optional<PushRefusalAction>        action;
      if (withTrx)
         action = failedPushAction(ran, psio::pssz_view<Transaction>{std::span<const char>(trx)},
                                   transact);
      return makePushRefusal(someId(), ran, "unused", action);
   }

   const std::string noAction = "\"actionIndex\":null,\"service\":null,\"method\":null,";
}  // namespace

TEST_CASE("push refusal: a service's abort in an action", "[push_refusal]")
{
   const auto r = refusal(run(1, "insufficient balance", 0));
   CHECK(r.cause == "service");
   CHECK(r.error.trxId == idHex);
   CHECK(r.error.actionIndex == std::optional<std::uint32_t>{1});
   CHECK(r.error.service == std::optional<std::string>{"tokens"});
   CHECK(r.error.method == std::optional<std::string>{"transfer"});
   CHECK(r.error.bytes == "696e73756666696369656e742062616c616e6365");
   CHECK(r.text == "insufficient balance");
   const auto body = psio::to_ijson(r);
   std::printf("(1) service abort:   %s\n", body.c_str());
   CHECK(body == "{\"cause\":\"service\",\"error\":{\"trxId\":\"" + idHex +
                     "\",\"actionIndex\":1,\"service\":\"tokens\",\"method\":\"transfer\","
                     "\"bytes\":\"696e73756666696369656e742062616c616e6365\"},"
                     "\"text\":\"insufficient balance\"}");
   // The text reads back as the same object
   CHECK(psio::from_json<PushRefusal>(body) == r);
}

TEST_CASE("push refusal: the node's cause", "[push_refusal]")
{
   // (the abort rule's: a service went on after it was told of an abort)
   const std::string text = "a service went on after it was told of an abort";
   const auto        r    = refusal(run(0, text, 7));
   CHECK(r.cause == "node");
   CHECK(r.error.actionIndex == std::optional<std::uint32_t>{0});
   CHECK(r.error.service == std::optional<std::string>{"tokens"});
   CHECK(r.error.method == std::optional<std::string>{"credit"});
   // The code as a u32, low byte first: the number is nowhere else
   CHECK(r.error.bytes == "07000000");
   CHECK(r.text == text);
   const auto body = psio::to_ijson(r);
   std::printf("(2) node cause:      %s\n", body.c_str());
   CHECK(body == "{\"cause\":\"node\",\"error\":{\"trxId\":\"" + idHex +
                     "\",\"actionIndex\":0,\"service\":\"tokens\",\"method\":\"credit\","
                     "\"bytes\":\"07000000\"},\"text\":\"" +
                     text + "\"}");

   // Where the node hands out no text the cause's name stands for it
   const auto bare = refusal(run(2, "", 2));
   CHECK(bare.error.bytes == "02000000");
   CHECK(bare.text == "stack");
   CHECK(bare.error.actionIndex == std::optional<std::uint32_t>{2});
   CHECK(bare.error.service == std::optional<std::string>{"nft"});
   // A code that is none of the table's still has words
   CHECK(refusal(run(0, "", 200)).text == "cause 200");
   CHECK(refusal(run(0, "", 200)).error.bytes == "c8000000");
}

TEST_CASE("push refusal: a failure outside an action names none", "[push_refusal]")
{
   // The authorization of action 1 failed: what Transact called then is
   // not an action of the transaction
   const auto r = refusal(run(1, "transaction does not include a claim for the key", 0, true));
   CHECK(r.cause == "service");
   CHECK(!r.error.actionIndex.has_value());
   CHECK(!r.error.service.has_value());
   CHECK(!r.error.method.has_value());
   const auto body = psio::to_ijson(r);
   std::printf("    outside action:  %s\n", body.c_str());
   // (no value: written as the reply's other optional members are)
   CHECK(body.starts_with("{\"cause\":\"service\",\"error\":{\"trxId\":\"" + idHex + "\"," +
                          noAction + "\"bytes\":\""));
   CHECK(psio::from_json<PushRefusal>(body) == r);
}

TEST_CASE("push refusal: what the trace does not show is not said", "[push_refusal]")
{
   // The transaction is not at hand (it came in a block from another
   // producer): the calls cannot be told from Transact's own
   CHECK(!refusal(run(1, "no", 0), false).error.actionIndex.has_value());
   // A node that keeps no trace of calls: the outcome and nothing else
   Run bare = run(1, "no", 0);
   bare.trace.actionTraces.clear();
   CHECK(!refusal(bare).error.actionIndex.has_value());
   bare.trace.actionTraces.push_back(called(act("", "transact", "execTrx", 0), "no"));
   CHECK(!refusal(bare).error.actionIndex.has_value());
   // A trace that was cut is nobody's action
   Run cut   = run(1, "no", 0);
   cut.trace = cutTrace(cut.trace, "was too large");
   CHECK(cut.trace.cause == std::optional<std::uint8_t>{0});
   const auto r = refusal(cut);
   CHECK(!r.error.actionIndex.has_value());
   CHECK(r.text == "no");
   // A trace with an error and no cause is from a node that does not say
   // who failed it: nothing is claimed for the node
   const auto silent = refusal(run(1, "no", std::nullopt));
   CHECK(silent.cause == "service");
   CHECK(silent.error.bytes == "6e6f");
   CHECK(silent.text == "no");
   // The same action twice: the second is the one that failed
   Run twice            = run(1, "no", 0);
   twice.trx.actions[1] = twice.trx.actions[0];
   auto& inner          = twice.trace.actionTraces[0].innerTraces;
   std::get<ActionTrace>(inner.back().inner).action = twice.trx.actions[0];
   const auto second = refusal(twice);
   CHECK(second.error.actionIndex == std::optional<std::uint32_t>{1});
   CHECK(second.error.method == std::optional<std::string>{"credit"});
}

TEST_CASE("push refusal: this service's own words, status 500", "[push_refusal]")
{
   // The used-sequence refusal: nothing is kept, there is no trace
   const auto words = txSequenceUsed(AccountNumber{"alice"}, 5, 9);
   const auto r     = makePushRefusal(someId(), std::nullopt, words);
   CHECK(r.cause == "service");
   CHECK(!r.error.actionIndex.has_value());
   CHECK(r.text == words);
   CHECK(r.error.bytes == push_refusal_detail::hex(words));
   const auto body = psio::to_ijson(r);
   std::printf("(3) own, status 500: %s\n", body.c_str());
   CHECK(body == "{\"cause\":\"service\",\"error\":{\"trxId\":\"" + idHex + "\"," + noAction +
                     "\"bytes\":\"" + push_refusal_detail::hex(words) + "\"},\"text\":\"" + words +
                     "\"}");
   // A trace that passed gives the refusal nothing: the words are this
   // service's
   Run ok = run(9, "", std::nullopt);
   ok.trace.error.reset();
   ok.trace.actionTraces[0].error.reset();
   const auto trace = psio::to_pssz(ok.trace);
   // (and an action has nothing to say of it)
   const auto own = makePushRefusal(
       someId(), psio::pssz_view<TransactionTrace>{std::span<const char>(trace)}, "words",
       PushRefusalAction{1, AccountNumber{"tokens"}, MethodNumber{"transfer"}});
   CHECK(own.cause == "service");
   CHECK(own.text == "words");
   CHECK(own.error.bytes == "776f726473");
   CHECK(!own.error.actionIndex.has_value());
   CHECK(!own.error.service.has_value());
}

TEST_CASE("push refusal: bytes that are not text have no text", "[push_refusal]")
{
   using SystemService::push_refusal_detail::isText;
   CHECK(isText(""));
   CHECK(isText("plain"));
   CHECK(isText("gr\xc3\xbc\xc3\x9f \xe2\x82\xac \xf0\x9f\x98\x80"));
   CHECK(!isText("\xff"));
   CHECK(!isText("cut \xe2\x82"));
   CHECK(!isText("\xc0\xaf"));          // overlong
   CHECK(!isText("\xed\xa0\x80"));      // a surrogate
   CHECK(!isText("\xef\xbf\xbe"));      // a noncharacter: psio::ijson writes none
   CHECK(!isText("\xf4\x90\x80\x80"));  // past U+10FFFF
   const std::string raw{"\x01\xff\x00typed", 8};
   const auto        r = refusal(run(0, raw, 0));
   CHECK(r.error.bytes == "01ff007479706564");
   CHECK(r.text.empty());
   const auto body = psio::to_ijson(r);
   CHECK(body.ends_with("\"bytes\":\"01ff007479706564\"},\"text\":\"\"}"));
}

namespace
{
   // PushReply as it was before `refusal`
   struct OldReply
   {
      std::string                     level;
      std::string                     outcome;
      std::string                     id;
      std::optional<PushBlock>        head;
      std::optional<PushBlock>        block;
      std::optional<TransactionTrace> trace;
      std::optional<std::string>      error;
   };
   PSIO_REFLECT(OldReply,
                attr(level, utf8),
                attr(outcome, utf8),
                attr(id, utf8),
                head,
                block,
                trace,
                error)
}  // namespace

TEST_CASE("push refusal: the reply of a failed trial, a duplicate", "[push_refusal]")
{
   // What everyone who waits for a transaction that is in the chain
   // already is told (RTransact's sendDuplicate): no trial was made, so
   // no head and no trace; the refusal has the id and no action.
   const std::string words = "duplicate transaction";
   PushReply         reply{.level   = "speculative",
                           .outcome = "trial_failed",
                           .id      = idHex,
                           .error   = words,
                           .refusal = makePushRefusal(someId(), std::nullopt, words)};
   const auto        body = psio::to_ijson(reply);
   std::printf("(4) duplicate, 200:  %s\n", body.c_str());
   CHECK(body == "{\"level\":\"speculative\",\"outcome\":\"trial_failed\",\"id\":\"" + idHex +
                     "\",\"head\":null,\"block\":null,\"trace\":null,"
                     "\"error\":\"duplicate transaction\","
                     "\"refusal\":{\"cause\":\"service\",\"error\":{\"trxId\":\"" +
                     idHex + "\"," + noAction +
                     "\"bytes\":\"6475706c6963617465207472616e73616374696f6e\"},"
                     "\"text\":\"duplicate transaction\"},\"proof\":null}");
   const auto packed = psio::to_pssz(reply);
   std::printf("    the same, packed (%zu bytes): %s\n", packed.size(),
               push_refusal_detail::hex(packed).c_str());
   const auto back = psio::from_pssz<PushReply>(packed);
   REQUIRE(back.refusal.has_value());
   CHECK(*back.refusal == *reply.refusal);
   CHECK(back.error == reply.error);

   // The member is a trailing optional: a reader of the reply as it was
   // takes these bytes, and a reply without a refusal is the old bytes.
   CHECK(psio::validate<OldReply>(psio::pssz{}, std::span<const char>(packed)).ok());
   CHECK(psio::from_pssz<OldReply>(packed).error == std::optional<std::string>{words});
   reply.refusal.reset();
   const OldReply old{"speculative", "trial_failed", idHex, {}, {}, {}, words};
   CHECK(psio::to_pssz(reply) == psio::to_pssz(old));
}

TEST_CASE("push refusal: the reply of a failed trial, with its trace", "[push_refusal]")
{
   const Run       failed = run(1, "insufficient balance", 0);
   const PushReply reply{.level   = "speculative",
                         .outcome = "trial_failed",
                         .id      = idHex,
                         .head    = PushBlock{7, idHex},
                         .trace   = failed.trace,
                         .error   = "insufficient balance",
                         .refusal = refusal(failed)};
   const auto      body = psio::to_ijson(reply);
   std::printf("(4) failed trial:    %s\n", body.c_str());
   CHECK(body.starts_with("{\"level\":\"speculative\",\"outcome\":\"trial_failed\",\"id\":\"" +
                          idHex + "\",\"head\":{\"number\":7,\"id\":\"" + idHex +
                          "\"},\"block\":null,\"trace\":{\"actionTraces\":["));
   // The trace keeps the cause as the number; the refusal has the word
   CHECK(body.ends_with(
       "\"error\":\"insufficient balance\",\"cause\":0},\"error\":\"insufficient balance\","
       "\"refusal\":{\"cause\":\"service\",\"error\":{\"trxId\":\"" +
       idHex +
       "\",\"actionIndex\":1,\"service\":\"tokens\",\"method\":\"transfer\","
       "\"bytes\":\"696e73756666696369656e742062616c616e6365\"},"
       "\"text\":\"insufficient balance\"},\"proof\":null}"));
   const auto packed = psio::to_pssz(reply);
   const auto back   = psio::from_pssz<PushReply>(packed);
   REQUIRE(back.refusal.has_value());
   CHECK(*back.refusal == *reply.refusal);
   REQUIRE(back.trace.has_value());
   CHECK(back.trace->cause == std::optional<std::uint8_t>{0});
}

TEST_CASE("push refusal: the cause names are the table's", "[push_refusal]")
{
   std::ifstream file(PSIBASE_HOST_API_TABLE);
   REQUIRE(file.good());
   const std::string text{std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>()};
   const auto        table  = psio::from_json<psio::json_value>(text);
   const auto*       causes = table.find("causes");
   REQUIRE(causes != nullptr);
   REQUIRE(causes->as_array() != nullptr);
   std::size_t count = 0;
   for (const auto& cause : *causes->as_array())
   {
      const auto* code = cause.find("code");
      const auto* name = cause.find("name");
      REQUIRE((code && name && code->as_number() && name->as_string()));
      const auto number = code->as_number()->as_uint64();
      REQUIRE(number.has_value());
      CHECK(pushCauseName(static_cast<std::uint8_t>(*number)) == *name->as_string());
      ++count;
   }
   // No name here that the table does not have
   CHECK(pushCauseName(0).empty());
   CHECK(pushCauseName(static_cast<std::uint8_t>(count + 1)).empty());
   CHECK(!pushCauseName(static_cast<std::uint8_t>(count)).empty());
}
