// The node's answer to a run of `serve` that failed
// (doc/consensus/host-api.md, section 16): status 500, JSON, the refusal
// with no action and no transaction. The bytes are the Rust node's
// (`serve_refusal` in psinode-native's error.rs), and the socket of the
// request is handed them where the run fails.
#include <psibase/BlockContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/Socket.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>

#include <catch2/catch_test_macros.hpp>

#include <string>
#include <vector>

using namespace psibase;

namespace
{
   SharedDatabase temporaryDatabase()
   {
      return SharedDatabase{
          {}, {1 << 26, 1 << 26, 1 << 26, 1 << 26}, psibase::storage::open_mode::temporary};
   }

   using Log = std::vector<std::string>;

   // The socket of a request: it has a use for the refusal
   struct RequestSocket : AutoCloseSocket
   {
      Log        log;
      void       send(Writer&, std::span<const char>, std::uint32_t) override {}
      SocketInfo info() const override { return HttpSocketInfo{}; }
      void       onClose(const std::optional<std::string>& message) noexcept override
      {
         log.push_back("closed: " + message.value_or("-"));
      }
      void onServeFailed(const std::optional<std::string>& message,
                         const std::string&                refusal) noexcept override
      {
         log.push_back("refused: " + message.value_or("-") + " / " + refusal);
      }
   };

   // Any other socket the run owned
   struct OtherSocket : AutoCloseSocket
   {
      Log        log;
      void       send(Writer&, std::span<const char>, std::uint32_t) override {}
      SocketInfo info() const override { return HttpSocketInfo{}; }
      void       onClose(const std::optional<std::string>& message) noexcept override
      {
         log.push_back("closed: " + message.value_or("-"));
      }
   };

   const std::string noAction =
       R"("error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":)";
}  // namespace

TEST_CASE("the refusal of a failed run of serve has the bytes the Rust node writes")
{
   // The two the Rust node's tests hold it to
   // (rust/node/psinode-http/tests/parking.rs and threads.rs)
   CHECK(
       serveRefusal(10, "unknown service account: transact+1") ==
       R"({"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"0a000000"},"text":"unknown service account: transact+1"})");
   CHECK(
       serveRefusal(1, "transaction timed out") ==
       R"({"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"})");
   // The node's code is a u32, low byte first
   CHECK(serveRefusal(0x01020304, "x") ==
         R"({"cause":"node",)" + noAction + R"("04030201"},"text":"x"})");
   // A service's abort: its words as bytes and as text
   CHECK(serveRefusal(0, "no") == R"({"cause":"service",)" + noAction + R"("6e6f"},"text":"no"})");
   CHECK(serveRefusal(0, "") == R"({"cause":"service",)" + noAction + R"(""},"text":""})");
   // What a JSON string escapes, as serde_json writes it; 0x7f is not one
   const std::string odd = std::string("a\"b\\c\n\t\r\b\f") + '\x01' + '\x1f' + '\x7f';
   CHECK(serveRefusal(0, odd) == R"({"cause":"service",)" + noAction +
                                     R"("6122625c630a090d080c011f7f"},"text":"a\"b\\c\n\t\r\b\f\u0001\u001f)" +
                                     '\x7f' + R"("})");
   // Words that are not UTF-8 are told as the trace tells them: U+FFFD
   CHECK(serveRefusal(0, "\xff!") == R"({"cause":"service",)" + noAction +
                                         R"("efbfbd21"},"text":")" + "\xef\xbf\xbd" + R"(!"})");
   // (text that is UTF-8 is not touched)
   CHECK(serveRefusal(0, "\xc3\xa9") ==
         R"({"cause":"service",)" + noAction + R"("c3a9"},"text":")" + "\xc3\xa9" + R"("})");
}

TEST_CASE("a run of serve that fails hands the sockets it owns the refusal")
{
   ExecutionContext::registerHostFunctions();
   auto        database = temporaryDatabase();
   SharedState shared{database, WasmCache{4}};
   auto        system = shared.getSystemContext();
   {
      BlockContext      block{*system, database.getHead(), database.createWriter(), true};
      SignedTransaction trx;
      // There is no service to run: the run fails at its first call, and
      // the failure is the node's (cause 10, `code`)
      auto run = [&](bool serve)
      {
         auto               request = std::make_shared<RequestSocket>();
         auto               other   = std::make_shared<OtherSocket>();
         TransactionTrace   trace;
         TransactionContext tc{block, trx, trace, DbMode::rpc()};
         system->sockets->add(*block.writer, request, &tc.ownedSockets);
         system->sockets->add(*block.writer, other, &tc.ownedSockets);
         ActionTrace atrace;
         Action      action{.service = AccountNumber{"nobody"}};
         if (serve)
            CHECK_THROWS(tc.execServe(action, atrace));
         else
            CHECK_THROWS(tc.execExport("recv", action, atrace));
         return std::pair{request->log, other->log};
      };
      const std::string words = "unknown service account: nobody";
      {
         auto [request, other] = run(true);
         CHECK(request == Log{"refused: " + words + " / " + serveRefusal(10, words)});
         // A socket with no use for it is closed as it was
         CHECK(other == Log{"closed: " + words});
      }
      {
         // Only a run of `serve` has a request to answer
         auto [request, other] = run(false);
         CHECK(request == Log{"closed: " + words});
         CHECK(other == Log{"closed: " + words});
      }
   }
   shared.addSystemContext(std::move(system));
}
