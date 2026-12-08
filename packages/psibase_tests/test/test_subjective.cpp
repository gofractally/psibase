#include <psibase/blockStore.hpp>
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/SetCode.hpp>
#include <services/test/AsRpc.hpp>
#include <services/test/SubjectiveCounterService.hpp>
#include <services/test/SubjectiveDb.hpp>
#include <services/test/XDbProbe.hpp>
#include <services/test/XSudo.hpp>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

TEST_CASE("subjective db")
{
   DefaultTestChain t;
   t.addService(SubjectiveDb::service, "SubjectiveDb.wasm");
   t.from(SetCode::service)
       .to<SetCode>()
       .setFlags(SubjectiveDb::service, SubjectiveDb::serviceFlags);
   t.from(SubjectiveDb::service).to<HttpServer>().registerServer(SubjectiveDb::service);
   auto subjective = t.from(SubjectiveDb::service).to<SubjectiveDb>();

   CHECK(subjective.write("a", "b").succeeded());
   CHECK(subjective.read("a").returnVal() == std::optional{std::string("b")});

   for (int i = 0; i < 3; ++i)
   {
      subjective.abort("a", "WRONG", i);
      CHECK(subjective.read("a").returnVal() == std::optional{std::string("b")});
   }

   CHECK(subjective.nested("n", "1", "2").succeeded());
   CHECK(subjective.read("n").returnVal() == std::optional{std::string("1")});

   for (bool b : {false, true})
   {
      for (int i = 0; i < 4; ++i)
      {
         // Reading needs no section: outside one it is a read of what is
         // published (gofractally/psibase#2276).
         CHECK(subjective.testRFail1("a", b, i).succeeded());
      }
   }
   for (int i = 0; i < 4; ++i)
   {
      CHECK(subjective.testRFail2(AccountNumber{"alice"}, "a", i)
                .failed("key prefix must match service"));
   }
   CHECK(subjective.testWFail1("a", "b").failed(
       "subjectiveCheckout is required to write the subjective database"));

   for (bool b : {false, true})
   {
      CHECK(subjective.nestFail1a(b).failed("requires checkoutSubjective"));
      CHECK(subjective.nestFail2a(b).failed("requires checkoutSubjective"));
      for (bool b2 : {false, true})
      {
         CHECK(subjective.nestFail3a(b, b2).failed("requires checkoutSubjective"));
      }
   }

   t.post(SubjectiveDb::service, "/write", SubjectiveRow{"c", "d"});
   CHECK(t.post<std::optional<std::string>>(SubjectiveDb::service, "/read", "c") ==
         std::optional{std::string("d")});
}

void addLocalService(TestChain&       t,
                     AccountNumber    account,
                     std::string_view filename,
                     std::uint64_t    flags)
{
   auto          code = readWholeFile(filename);
   auto          hash = sha256(code.data(), code.size());
   CodeByHashRow codeByHashRow{hash, 0, 0, {code.begin(), code.end()}};
   CodeRow       codeRow{account, flags, hash, 0, 0};
   PSIBASE_SUBJECTIVE_TX
   {
      t.kvPut(DbId::nativeSubjective, codeByHashRow.key(), codeByHashRow);
      t.kvPut(DbId::nativeSubjective, codeRow.key(), codeRow);
   }
}

void registerLocalServer(TestChain& t, AccountNumber service)
{
   auto reply = t.post(LocalService::XHttp::service, "/register_server",
                       JsonBody{RegisteredServiceRow{.service = service, .server = service}});
   REQUIRE((int)reply.status == 200);
}

TEST_CASE("local service sudo")
{
   DefaultTestChain t;
   auto             callee = AccountNumber{"callee"};
   // as-rpc calls it in subjective mode, which its code row must allow
   t.addService(callee, "Nop.wasm", CodeRow::allowSubjectiveMode);
   t.addService(AsRpc::service, "AsRpc.wasm", AsRpc::flags);
   t.startBlock();
   // sanity check
   REQUIRE(t.to<AsRpc>().asRpc(Action{.sender = AsRpc::service, .service = callee}).succeeded());

   addLocalService(t, AccountNumber{"callee"}, "Nop.wasm", 0);
   t.startBlock();
   CHECK(t.to<AsRpc>()
             .asRpc(Action{.sender = AsRpc::service, .service = callee})
             .failed("cannot sudo"));

   auto sudo = AccountNumber{"sudo"};
   t.addService(sudo, "XSudo.wasm", XSudo::flags);
   t.from(sudo).to<HttpServer>().registerServer(sudo);
   t.startBlock();
   {
      auto reply = t.post(sudo, "/", PsszBody{Action{.sender = callee, .service = callee}});
      CHECK((int)reply.status == 500);
      CHECK_THAT(std::string(reply.body.data(), reply.body.size()),
                 Catch::Matchers::ContainsSubstring("cannot sudo"));
   }

   t.addAccount(XSudo::service);
   t.from(XSudo::service).to<HttpServer>().registerServer(XSudo::service);
   addLocalService(t, XSudo::service, "XSudo.wasm", XSudo::flags);
   registerLocalServer(t, XSudo::service);
   {
      auto reply =
          t.post(XSudo::service, "/", PsszBody{Action{.sender = callee, .service = callee}});
      CHECK((int)reply.status == 200);
   }
}

TEST_CASE("replay subjective")
{
   DefaultTestChain t;
   TestChain        u(t, true);

   auto sync = [&]
   {
      auto tHeadNum =
          t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.blockNum;
      auto uHeadNum =
          u.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.blockNum;
      for (auto i = uHeadNum + 1; i <= tHeadNum; ++i)
      {
         // A row of the block log is the stored form
         // (doc/consensus/block-sections.md, section 11)
         auto row = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, i));
         u.pushBlock(SignedBlock{fromStored(row.value())});
      }
   };

   t.addService<SubjectiveCounterService>("SubjectiveCounterService.wasm");
   t.from(SubjectiveCounterService::service)
       .to<HttpServer>()
       .registerServer(SubjectiveCounterService::service);

   // RPC mode is skipped on replay
   CHECK(t.to<SubjectiveCounterService>().checkIncRpc("", 0, 1).succeeded());
   CHECK(t.get<int>(SubjectiveCounterService::service, "/value") == 1);
   sync();
   CHECK(u.get<int>(SubjectiveCounterService::service, "/value") == 0);

   // Callback mode does run on replay, but the return value is from the producer
   CHECK(t.to<SubjectiveCounterService>().checkIncCallback("", 0, 2).succeeded());
   CHECK(t.get<int>(SubjectiveCounterService::service, "/value") == 2);
   sync();
   CHECK(u.get<int>(SubjectiveCounterService::service, "/value") == 1);
}

namespace
{
   // The file a test service is installed from, and its code row as a local service
   CodeRow localCodeRow(AccountNumber account, std::string_view filename, std::uint64_t flags)
   {
      auto code = readWholeFile(filename);
      return CodeRow{account, flags, sha256(code.data(), code.size()), 0, 0};
   }
}  // namespace

// What the db service keeps of a sender's code rows within one transaction
// or request must not outlive a change of those rows
// (gofractally/psibase#2402).
TEST_CASE("x-db: privilege taken away in the middle of a transaction")
{
   DefaultTestChain t;
   auto             probe = AccountNumber{"probe"};
   auto             other = AccountNumber{"probe2"};
   t.addService(probe, "XDbProbe.wasm", XDbProbe::flags);
   t.addService(other, "XDbProbe.wasm", XDbProbe::flags);
   t.startBlock();

   transactor<XDbProbe> asProbe{probe, probe};
   transactor<XDbProbe> asOther{other, other};
   transactor<SetCode>  setCode{SetCode::service, SetCode::service};
   auto                 run = [&](std::vector<Action> actions, const std::string& error = "")
   {
      // A block of its own: the same actions are sent more than once
      t.startBlock();
      expect(t.pushTransaction(t.makeTransaction(std::move(actions))), error);
   };
   const std::string refused = "Service cannot write this db";

   // The chain marks it privileged: it may write its node-local tables
   run({asProbe.openWrite(), asProbe.openWrite()});

   // The flag goes between two opens of one transaction: the db service
   // answered "privileged" for the first and must not answer it from
   // memory for the second
   run({asProbe.openWrite(), setCode.setFlags(probe, XDbProbe::unprivileged), asProbe.openWrite()}, refused);
   run({asProbe.openWrite(), setCode.setFlags(probe, XDbProbe::unprivileged), asOther.openWrite(), asProbe.openWrite()},
       refused);
   // The flag is taken away and the table opened in one transaction: refused
   run({setCode.setFlags(probe, XDbProbe::unprivileged), asProbe.openWrite()}, refused);
   // ... also when the db service is running already and has answered
   // for another service, and for this one where it needed no privilege
   run({asOther.openWrite(), setCode.setFlags(probe, XDbProbe::unprivileged), asProbe.openWrite()}, refused);
   run({asOther.openWrite(), asOther.openWrite(), setCode.setFlags(probe, XDbProbe::unprivileged), asOther.openWrite(),
        asProbe.openWrite()},
       refused);
   // Those transactions failed and changed nothing
   run({asProbe.openWrite()});

   // Given in the transaction that opens: allowed
   run({setCode.setFlags(probe, XDbProbe::unprivileged)});
   run({asProbe.openWrite()}, refused);
   run({asOther.openWrite(), setCode.setFlags(probe, XDbProbe::flags), asProbe.openWrite()});

   // Taken away in one transaction, refused in the next of the same block
   t.startBlock();
   expect(t.pushTransaction(t.makeTransaction({asProbe.openWrite()})));
   expect(t.pushTransaction(t.makeTransaction({setCode.setFlags(probe, XDbProbe::unprivileged)})));
   expect(t.pushTransaction(t.makeTransaction({asProbe.openNative(), asProbe.openWrite()})),
          "Service cannot access this db");
   expect(t.pushTransaction(t.makeTransaction({asOther.openWrite(), asProbe.openWrite()})),
          refused);

}

// Nothing the db service read in one request is there in the next: the
// instance that kept it is gone with its request. A service is read as
// not local in one request, made a privileged local service by the node
// (not through the db service, which therefore cannot know), and asked
// again in the next.
TEST_CASE("x-db: nothing is kept from one request to the next")
{
   DefaultTestChain t;
   auto             probe = AccountNumber{"probe"};
   t.addService(probe, "XDbProbe.wasm", XDbProbe::flags);
   t.from(probe).to<HttpServer>().registerServer(probe);
   t.startBlock();
   auto status = [&](std::string_view path)
   {
      auto reply = t.post(probe, path, PsszBody{std::tuple{}});
      INFO(std::string(reply.body.data(), reply.body.size()));
      return (int)reply.status;
   };

   // Privileged on the chain, not local: its own table, not the native ones
   CHECK(status("/write") == 200);
   CHECK(status("/native") == 500);
   CHECK(status("/write") == 200);

   addLocalService(t, probe, "XDbProbe.wasm", XDbProbe::flags);
   registerLocalServer(t, probe);

   CHECK(status("/native") == 200);
   CHECK(status("/write") == 200);
}

TEST_CASE("x-db: a local code row installed in the middle of a request")
{
   DefaultTestChain t;
   auto             probe     = AccountNumber{"probe"};
   auto             installer = AccountNumber{"x-probe"};
   // On the chain and privileged there, not a local service
   t.addService(probe, "XDbProbe.wasm", XDbProbe::flags);
   t.from(probe).to<HttpServer>().registerServer(probe);
   // A privileged local service, which may write the node-local native tables
   t.addAccount(installer);
   addLocalService(t, installer, "XDbProbe.wasm", XDbProbe::flags);
   t.startBlock();

   auto row = localCodeRow(probe, "XDbProbe.wasm", XDbProbe::flags);
   // The code itself is there already (the installer runs the same file);
   // the request installs the row that makes `probe` a local service.

   // Not local: the node-local native tables are closed to it, in a
   // transaction and in a request alike
   expect(t.pushTransaction(
              t.makeTransaction({transactor<XDbProbe>{probe, probe}.openNative()})),
          "Service cannot access this db");

   // One request: it opens its own table to write (the db service reads
   // that it is not local), is made a privileged local service, and opens
   // the native tables, which only a privileged local service may
   auto reply = t.post(probe, "/", PsszBody{std::tuple{installer, row}});
   INFO(std::string(reply.body.data(), reply.body.size()));
   CHECK((int)reply.status == 200);
}
