#include <services/test/TestModes.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/testerApi.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/Db.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/SetCode.hpp>

#include <optional>
#include <string>
#include <string_view>
#include <tuple>
#include <variant>
#include <vector>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

namespace
{
   // NoteRow without its declaration: what a writer that does not know the
   // bound puts in a JSON body.
   struct LooseNote
   {
      std::uint32_t id;
      std::string   text;
   };
   PSIO_REFLECT(LooseNote, id, text)

   // NoteRow as an older version of the service had it: no text yet
   struct OldNote
   {
      std::uint32_t id;
   };
   PSIO_REFLECT(OldNote, id)

   const std::string fits    = "12345678";
   const std::string tooLong = "123456789";
   const std::string notUtf8 = "ab\xff";
}  // namespace

// The ordinary PSIO write checks nothing a type declares and a trusted read
// checks nothing either (gofractally/psio#14), so each boundary states its
// mode (gofractally/psibase#2281).
TEST_CASE("two modes: an action argument outside its declaration is refused at dispatch")
{
   DefaultTestChain t;
   t.addService(TestModes::service, "TestModes.wasm");
   auto svc = t.from(TestModes::service).to<TestModes>();

   CHECK(svc.declared(fits).returnVal() == 8);

   // The ordinary write packs an argument list whatever it holds (the fast
   // write): the transaction reaches the service, and its dispatcher refuses
   // the arguments before the action runs.
   using Args = psio::reflect<TestModes>::method_arg_tuple<0>;
   auto push  = [&](std::vector<char> args)
   {
      return TraceResult{t.pushTransaction(t.makeTransaction({Action{
          TestModes::service, TestModes::service, MethodNumber{"declared"}, std::move(args)}}))};
   };
   const std::string_view refused = "invalid argument encoding for declared";
   CHECK(push(psio::to_pssz(Args{"caf\xc3\xa9"})).succeeded());
   CHECK(push(psio::to_pssz(Args{tooLong})).failed(refused));
   CHECK(push(psio::to_pssz(Args{notUtf8})).failed(refused));
   // The action builders (the tester here, transactor, Actor) pack with the
   // fast write too: the same refusal, from the dispatcher.
   CHECK(svc.declared(tooLong).failed(refused));
   CHECK(svc.declared(notUtf8).failed(refused));
   // The validated write of the same values refuses them at the caller.
   std::vector<char> out;
   CHECK(psio::encode_pssz_checked(psio::pssz{}, Args{fits}, out).ok());
   CHECK(!psio::encode_pssz_checked(psio::pssz{}, Args{tooLong}, out).ok());
   CHECK(!psio::encode_pssz_checked(psio::pssz{}, Args{notUtf8}, out).ok());
   // An argument list packed without the declaration (wide offsets) is
   // another encoding, refused as well.
   CHECK(push(psio::to_pssz(std::tuple{notUtf8})).failed(refused));
}

TEST_CASE("two modes: a row of the service's own table is written fast and read trusted")
{
   DefaultTestChain t;
   t.addService(TestModes::service, "TestModes.wasm");
   auto svc = t.from(TestModes::service).to<TestModes>();

   REQUIRE(svc.store(1, fits).succeeded());
   CHECK(svc.length(1).returnVal() == 8);
   CHECK(svc.valid(1).returnVal());

   // Text that is not UTF-8: the row is stored and read back as written.
   // Only a reader that validates sees that it is not a NoteRow.
   REQUIRE(svc.store(2, notUtf8).succeeded());
   CHECK(svc.length(2).returnVal() == 3);
   CHECK(!svc.valid(2).returnVal());

   // Nine bytes under max<8>, the last member of the row: the offsets still
   // fit, so the fast write has a frame for it.
   REQUIRE(svc.store(3, tooLong).succeeded());
   CHECK(svc.length(3).returnVal() == 9);
   CHECK(!svc.valid(3).returnVal());

   // The validated write is asked for by name and refuses both.
   CHECK(svc.storeChecked(4, fits).succeeded());
   CHECK(svc.storeChecked(5, notUtf8).failed("utf8"));
   CHECK(svc.storeChecked(6, tooLong).failed("length_bound"));

   // A test is not the service: it reads the row with validation.
   CHECK(t.kvGet<NoteRow>(DbId::service, std::tuple{TestModes::service, std::uint16_t{0},
                                                     std::uint8_t{0}, std::uint32_t{1}})
             .value()
             .text == fits);
}

TEST_CASE("two modes: an HTTP JSON body outside its declaration is refused")
{
   DefaultTestChain t;
   t.addService(TestModes::service, "TestModes.wasm");
   t.from(TestModes::service).to<HttpServer>().registerServer(TestModes::service);

   auto ok = t.post(TestModes::service, "/note", JsonBody{LooseNote{7, fits}});
   CHECK(static_cast<int>(ok.status) == 200);
   CHECK(std::string(ok.body.begin(), ok.body.end()) == "7");

   auto bad = t.post(TestModes::service, "/note", JsonBody{LooseNote{7, tooLong}});
   CHECK(static_cast<int>(bad.status) != 200);
   CHECK(std::string(bad.body.begin(), bad.body.end()).find("length_bound") != std::string::npos);
}

// What "its own table" rests on: a service that is not privileged reaches a
// database only through the db service, which lets it write under its own
// account and no other; the node itself opens a database for a privileged
// service only.
TEST_CASE("two modes: only the service writes under its own account")
{
   DefaultTestChain t;
   t.addService(TestModes::service, "TestModes.wasm");
   const auto other = AccountNumber{"test-mds2"};
   t.addService(other, "TestModes.wasm");
   auto svc = t.from(TestModes::service).to<TestModes>();

   CHECK(svc.writeOther(TestModes::service, 0).succeeded());
   CHECK(svc.writeOther(TestModes::service, 1).succeeded());
   CHECK(svc.writeOther(other, 0).failed("cannot write to another service's prefix"));
   CHECK(svc.writeOther(other, 1).failed("cannot write to another service's prefix"));
   CHECK(svc.openDirect(other).failed("service may not open databases"));
   CHECK(svc.openDirect(TestModes::service).failed("service may not open databases"));
}

// A trusted read holds nothing against what the row's type declares, but it
// stays inside the row: bytes that are not a frame of the type (what a wrong
// change of the type would leave in the table) end the action that reads
// them, through the decode (Table::get) and through a view (Table::getView),
// each with its message (gofractally/psio#15).
TEST_CASE("two modes: an own row that is not a frame of its type ends the action")
{
   DefaultTestChain t;
   t.addService(TestModes::service, "TestModes.wasm");
   auto svc = t.from(TestModes::service).to<TestModes>();

   const std::string_view view = "view: the bytes are not a frame of the type: ";
   auto viewFails = [&](std::uint32_t id, std::string_view why)
   { return svc.viewLength(id).failed(std::string(view) + std::string(why)); };

   // header (size of the fixed part), id, offset of the text, text
   const auto row = psio::to_pssz(NoteRow{7, "abcdefgh"});
   REQUIRE(row.size() == 14);
   REQUIRE(svc.storeBytes(7, row).succeeded());
   CHECK(svc.length(7).returnVal() == 8);
   CHECK(svc.viewLength(7).returnVal() == 8);

   // Cut inside the fixed part
   REQUIRE(svc.storeBytes(8, std::vector<char>(row.begin(), row.begin() + 3)).succeeded());
   CHECK(svc.length(8).failed("pssz: record fixed region truncated"));
   CHECK(viewFails(8, "a record's header announces more than the record holds"));
   CHECK(!svc.valid(8).returnVal());
   // No bytes at all
   REQUIRE(svc.storeBytes(9, std::vector<char>{}).succeeded());
   CHECK(svc.length(9).failed("pssz: record header truncated"));
   // The offset of the text points past the end of the row
   auto past = row;
   past[5]   = static_cast<char>(200);
   REQUIRE(svc.storeBytes(10, past).succeeded());
   CHECK(svc.length(10).failed("pssz: invalid record payload offset"));
   CHECK(viewFails(10, "the offsets of a record member are out of order or out of range"));
   // The header claims a fixed part larger than the row
   auto header = row;
   header[0]   = static_cast<char>(200);
   REQUIRE(svc.storeBytes(11, header).succeeded());
   CHECK(svc.length(11).failed("pssz: record fixed region truncated"));
   CHECK(viewFails(11, "a record's header announces more than the record holds"));
   // A row of an older layout of the type, from before it had its text
   REQUIRE(svc.storeBytes(12, psio::to_pssz(OldNote{12})).succeeded());
   CHECK(svc.length(12).failed("pssz: required record field missing"));
   CHECK(viewFails(12, "a record's header omits a required member"));

   // A list whose count is corrupted. The count of a list of strings is its
   // first offset (the size of the offset table): one byte makes it claim
   // more elements than the row holds.
   const auto tags = psio::to_pssz(TagsRow{7, {"ab", "cde"}});
   REQUIRE(tags.size() == 25);
   REQUIRE(svc.storeTagBytes(7, tags).succeeded());
   CHECK(svc.tagCount(7).returnVal() == 2);
   CHECK(svc.viewTagCount(7).returnVal() == 2);
   auto count = tags;
   count[12]  = static_cast<char>(0xff);
   REQUIRE(svc.storeTagBytes(8, count).succeeded());
   CHECK(svc.tagCount(8).failed("pssz: offset table past the end of the list"));
   CHECK(svc.viewTagCount(8).failed(std::string(view) +
                                    "the offset table of a list is cut short"));
   count     = tags;
   count[15] = static_cast<char>(0x7f);
   REQUIRE(svc.storeTagBytes(9, count).succeeded());
   CHECK(svc.tagCount(9).failed("pssz: offset table past the end of the list"));
   CHECK(svc.viewTagCount(9).failed(std::string(view) +
                                    "the offset table of a list is cut short"));
}

// ─────────────────────────────────────────────────────────────────────────
// The two handles a service starts with, in the C++ service library
// (gofractally/psibase#3406).
//
// An instance starts with handle 0, the rows under its own account, read
// and written, and handle 1, the rows under the 7 bytes its account shares
// with the accounts beside it, read only. The library answers an open from
// one of the two where it can (psibase::startingHandle, Table.hpp;
// proxyKvOpen, service/src/Table.cpp) and asks the db service for every
// other open, as before.
//
// The cases below are the twins of the cases the Rust service library has
// in rust/test_package/service/src/lib.rs; each names its twin. They read
// the trace: an open that is asked of the db service is a call to it, and
// the node puts a call into the trace whether or not it failed. A tester
// that keeps no trace (PSITEST_TRACE=0) fails them at the first count that
// is not 0, which each case asks for before it asks for a 0.
//
// What the service is refused is refused in somebody's words: the db
// service's, which name the caller and the account, or the node's.
// ─────────────────────────────────────────────────────────────────────────

namespace
{
   // The calls `sender` made to the `open` action of the db service,
   // anywhere below `trace` (`db_opens` of the Rust cases)
   std::size_t dbOpens(const ActionTrace& trace, AccountNumber sender)
   {
      std::size_t count = trace.action.service == Db::service && trace.action.sender == sender &&
                          trace.action.method == MethodNumber{"open"};
      for (const auto& inner : trace.innerTraces)
         if (auto* a = std::get_if<ActionTrace>(&inner.inner))
            count += dbOpens(*a, sender);
      return count;
   }
   std::size_t dbOpens(const TransactionTrace& trace, AccountNumber sender)
   {
      std::size_t count = 0;
      for (const auto& a : trace.actionTraces)
         count += dbOpens(a, sender);
      return count;
   }

   // What `readOther` returns: the length of a row's text, or no row
   using Length = std::optional<std::uint32_t>;

   // TestModes under `account`. A sub-account is made by its primary account.
   void addModes(DefaultTestChain& t, AccountNumber account)
   {
      auto creator = account.subaccount() ? account.base() : Accounts::service;
      REQUIRE(t.from(creator)
                  .to<Accounts>()
                  .newAccount(account, AuthAny::service, NewAccountMode::requireNew)
                  .succeeded());
      const auto stated = notCompressed(readWholeFile("TestModes.wasm"));
      REQUIRE(t.from(account.base())
                  .to<SetCode>()
                  .setCode(account, 0, 0, stated.inflatedSize, stated.code)
                  .succeeded());
   }

   // The copy of TestModes at `account`, called by the account itself
   auto modesAt(TestChain& t, AccountNumber account)
   {
      return TestChain::ServiceUser<TestModes>(t, account, account, KeyList{});
   }

   // The 7 bytes of its key that an account shares with the accounts beside it
   std::vector<char> sharedBytes(AccountNumber account)
   {
      auto key = psio::encode(psio::key{}, account);
      key.resize(7);
      return key;
   }

   // TestModes at three accounts, each with a row 5 of its own length
   struct FamilyChain
   {
      DefaultTestChain t;
      // The account beside the service's: the same but for the last byte
      const AccountNumber beside{TestModes::service, 1};
      // An account that shares nothing with it
      const AccountNumber other{"test-mds2"};

      FamilyChain()
      {
         // What the rule rests on
         REQUIRE(beside != TestModes::service);
         REQUIRE(sharedBytes(beside) == sharedBytes(TestModes::service));
         REQUIRE(sharedBytes(other) != sharedBytes(TestModes::service));

         for (auto account : {TestModes::service, beside, other})
            addModes(t, account);
         REQUIRE(modesAt(t, TestModes::service).store(5, std::string{"abc"}).succeeded());
         REQUIRE(modesAt(t, beside).store(5, std::string{"seven77"}).succeeded());
         REQUIRE(modesAt(t, other).store(5, std::string{"nine....9"}).succeeded());
      }
   };
}  // namespace

// The twin of `the_tables_of_a_service_cost_no_call_to_db`: the tables of a
// service cost no call to the db service, in whichever of the three modes
// they are opened, however many actions open them, and in the transaction
// after, which runs in an instance of its own.
TEST_CASE("starting handles: the tables of a service cost no call to db")
{
   DefaultTestChain t;
   t.addService(TestModes::service, "TestModes.wasm");
   auto                  svc = t.from(TestModes::service).to<TestModes>();
   transactor<TestModes> act{TestModes::service, TestModes::service};

   // THE COUNT COUNTS. The write-only database is not the one the two
   // handles are of: a table of the service's own there is asked of the db
   // service, once, and the call is in the trace.
   auto asked = svc.writeOther(TestModes::service, 1);
   REQUIRE(asked.succeeded());
   REQUIRE(dbOpens(asked.trace(), TestModes::service) == 1);

   // One transaction, five actions, two tables. Opened for reading and
   // writing (store, length, tagCount: `Tables{}` opens so), for writing
   // only (storeTagBytes: the prefix of a table's index, longer than the
   // table's own) and for reading only (readOther of its own account).
   t.startBlock();
   TraceResult first{t.pushTransaction(t.makeTransaction({
       act.store(1, std::string{"abc"}),
       act.storeTagBytes(1, psio::to_pssz(TagsRow{1, {"ab", "cde"}})),
       act.length(1),
       act.tagCount(1),
       act.readOther(TestModes::service, 1),
   }))};
   REQUIRE(first.succeeded());
   CHECK(dbOpens(first.trace(), TestModes::service) == 0);

   // The transactions after it: what the first wrote is read, in each of
   // the two modes that read, and none of them calls db either.
   auto length = svc.length(1);
   CHECK(length.returnVal() == 3);
   CHECK(dbOpens(length.trace(), TestModes::service) == 0);
   auto tags = svc.tagCount(1);
   CHECK(tags.returnVal() == 2);
   CHECK(dbOpens(tags.trace(), TestModes::service) == 0);
   auto readOnly = svc.readOther(TestModes::service, 1);
   CHECK(readOnly.returnVal() == Length{3});
   CHECK(dbOpens(readOnly.trace(), TestModes::service) == 0);

   // The service database, its own account, through the action that was
   // one call above: none here.
   auto own = svc.writeOther(TestModes::service, 0);
   REQUIRE(own.succeeded());
   CHECK(dbOpens(own.trace(), TestModes::service) == 0);
   CHECK(svc.length(1).returnVal() == 1);
}

// The twin of the reading half of `a_prefix_outside_the_services_own_rows`
// and of `the_query_service_reads_the_table_of_the_account_beside_it_
// without_a_call`: a table of the account beside the service's is read
// through the second handle, without a call to the db service. A table of
// an account that shares nothing with it is asked of the db service, which
// refuses.
TEST_CASE("starting handles: a table of the account beside it is read from the second handle")
{
   FamilyChain c;
   auto        svc = modesAt(c.t, TestModes::service);

   // THE COUNT COUNTS. An account that shares nothing with the service's:
   // neither handle answers. The db service is asked, once, and the
   // refusal is its own.
   auto refused = svc.readOther(c.other, 5);
   REQUIRE(refused.failed(TestModes::service.str() +
                          " cannot read from another service's prefix: " + c.other.str()));
   REQUIRE(dbOpens(refused.trace(), TestModes::service) == 1);

   // The row of the account beside it (7 bytes of text), not its own at
   // the same key (3 bytes)
   auto theirs = svc.readOther(c.beside, 5);
   CHECK(theirs.returnVal() == Length{7});
   CHECK(dbOpens(theirs.trace(), TestModes::service) == 0);

   // A row only the service has: under the account beside it nothing is
   // there, so the read did not come to the service's own rows.
   REQUIRE(svc.store(6, std::string{"own"}).succeeded());
   auto none = svc.readOther(c.beside, 6);
   CHECK(none.returnVal() == Length{});
   CHECK(dbOpens(none.trace(), TestModes::service) == 0);

   // The other way round: the account beside it reads the service's row
   auto back = modesAt(c.t, c.beside).readOther(TestModes::service, 5);
   CHECK(back.returnVal() == Length{3});
   CHECK(dbOpens(back.trace(), c.beside) == 0);
}

// The twin of the writing half of `a_prefix_outside_the_services_own_rows`:
// the second handle only reads. An open for writing under the account
// beside the service's is asked of the db service, once, and the refusal
// is the db service's, in its words. (Derived from the second handle, the
// open would have been the node's to refuse, "Cannot increase
// permissions", with no call to db.)
TEST_CASE("starting handles: a write under the account beside it is db's to refuse")
{
   FamilyChain c;
   auto        svc = modesAt(c.t, TestModes::service);
   const auto  notYours =
       TestModes::service.str() + " cannot write to another service's prefix: " + c.beside.str();

   // The service database, which the second handle is of
   auto refused = svc.writeOther(c.beside, 0);
   REQUIRE(refused.failed(notYours));
   REQUIRE(dbOpens(refused.trace(), TestModes::service) == 1);
   // The write-only database, which neither handle is of
   auto log = svc.writeOther(c.beside, 1);
   CHECK(log.failed(notYours));
   CHECK(dbOpens(log.trace(), TestModes::service) == 1);

   // The account beside it has the row it had, and not the row the action
   // writes (row 1)
   CHECK(svc.readOther(c.beside, 5).returnVal() == Length{7});
   CHECK(svc.readOther(c.beside, 1).returnVal() == Length{});

   // Under its own account the same action writes, and asks nobody
   auto own = svc.writeOther(TestModes::service, 0);
   REQUIRE(own.succeeded());
   CHECK(dbOpens(own.trace(), TestModes::service) == 0);
   CHECK(svc.readOther(TestModes::service, 1).returnVal() == Length{1});
}

// The twin of `a_table_is_read_where_nothing_may_be_written`: in the run
// mode of a query a table is read whatever it was opened for. The open is
// answered from the handle the instance starts with, and the node asks the
// run mode where a handle is used, not where one is derived. A write is
// refused there by the node, in the node's words: the db service is not
// called at all.
TEST_CASE("starting handles: a table is read where nothing may be written")
{
   DefaultTestChain t;
   t.addService(TestModes::service, "TestModes.wasm");
   REQUIRE(t.from(TestModes::service).to<TestModes>().store(1, std::string{"abc"}).succeeded());
   t.finishBlock();

   transactor<TestModes> act{TestModes::service, TestModes::service};
   auto                  asQuery = [&](const Action& action)
   { return TraceResult{tester::runAction(t.nativeHandle(), RunMode::rpc, true, action)}; };

   // THE COUNT COUNTS in this run mode too: an open neither handle answers
   // is asked of the db service, which refuses to read another account's
   // rows, and the call is in the trace.
   auto asked = asQuery(act.readOther(AccountNumber{"test-mds2"}, 1));
   REQUIRE(asked.failed(TestModes::service.str() +
                        " cannot read from another service's prefix: test-mds2"));
   REQUIRE(dbOpens(asked.trace(), TestModes::service) == 1);

   // What the two reads below return: the length of "abc". (The result of
   // an action run this way is the action's own; a length that is there
   // is the number's own bytes, as the number alone is.)
   const auto three = psio::to_pssz(std::uint32_t{3});

   // Opened for reading and writing (`Tables{}` in `length`), and only
   // read. (Asked of the db service, this open was refused.)
   auto read = asQuery(act.length(1));
   REQUIRE(read.succeeded());
   CHECK(read.trace().actionTraces.at(0).rawRetval == three);
   CHECK(dbOpens(read.trace(), TestModes::service) == 0);

   // Opened for reading only
   auto readOnly = asQuery(act.readOther(TestModes::service, 1));
   REQUIRE(readOnly.succeeded());
   CHECK(readOnly.trace().actionTraces.at(0).rawRetval == three);
   CHECK(dbOpens(readOnly.trace(), TestModes::service) == 0);

   // A write: the open is granted as the two above were, and the write
   // itself is what the node refuses.
   auto written = asQuery(act.store(2, std::string{"x"}));
   CHECK(written.failed("database cannot be written in subjective context"));
   CHECK(dbOpens(written.trace(), TestModes::service) == 0);
}
