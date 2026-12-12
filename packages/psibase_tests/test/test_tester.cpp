// What a test that has the tester can name and do:
//  - the arguments of an index service's action `index`
//    (psibase/indexRequests.hpp), in a file that has the tester and so
//    psibase/serveGraphQL.hpp, whose argument group for a table index had
//    the same name (now TableIndexArgs);
//  - an account and a service on a sub-account, which only its primary
//    account may create.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/serveGraphQL.hpp>

#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthSig.hpp>
#include <services/test/TestMemo.hpp>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

// Both are named in one file: the arguments of the action, a record, and
// the arguments of a GraphQL field that returns a table index, a group.
static_assert(psio::reflect<IndexArgs>::member_count == 7);
static_assert(!psio::graphql::argument_group<IndexArgs>);
static_assert(psio::graphql::argument_group<TableIndexArgs<std::uint32_t>>);

TEST_CASE("tester: the arguments of an index action are named in a test")
{
   const auto index = AccountNumber{"index-svc"};
   for (bool tombstone : {false, true})
   {
      IndexArgs args{.emitter   = AccountNumber{"emitter"},
                     .key       = {'k', 'e', 'y'},
                     .value     = std::vector<char>{'v', 'a', 'l'},
                     .eventNum  = 3,
                     .gas       = 9600,
                     .blockNum  = 7,
                     .blockTime = BlockTime{MicroSeconds{1'800'000'000'750'000}}};
      if (tombstone)
         args.value.reset();

      const auto action = indexAction(index, args);
      CHECK(action.sender == AccountNumber{});
      CHECK(action.service == index);
      CHECK(action.method == indexMethod);

      // The action's arguments are the record, as an index service reads it
      const auto back = psio::from_pssz<IndexArgs>(action.rawData);
      CHECK(back.emitter == args.emitter);
      CHECK(back.key == args.key);
      CHECK(back.value == args.value);
      CHECK(back.eventNum == args.eventNum);
      CHECK(back.gas == args.gas);
      CHECK(back.blockNum == args.blockNum);
      CHECK(back.blockTime == args.blockTime);
   }
}

namespace
{
   const auto subKey =
       AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(
           "-----BEGIN PUBLIC KEY-----\n"
           "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
           "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
           "-----END PUBLIC KEY-----\n")};
}  // namespace

TEST_CASE("tester: an account and a service on a sub-account")
{
   DefaultTestChain t;
   const auto       primary = t.addService(TestMemo::service, "TestMemo.wasm");
   auto             authOf  = [&](AccountNumber account)
   {
      auto found = t.from(primary).to<Accounts>().getAccount(account).returnVal();
      return found ? found->authService : AccountNumber{};
   };
   auto answers = [&](AccountNumber service)
   {
      return TestChain::ServiceUser<TestMemo>(t, primary, service, {})
          .testValue(Memo{service.str()})
          .returnVal();
   };
   CHECK(answers(primary) == "memo-svc");

   // A service: the account, made by the primary, and its code
   const AccountNumber one{primary, 1};
   REQUIRE(one.str() == "memo-svc+1");
   CHECK(authOf(one) == AccountNumber{});
   CHECK(t.addService(one, "TestMemo.wasm") == one);
   CHECK(authOf(one) == AuthAny::service);
   CHECK(answers(one) == "memo-svc+1");

   // by its name, and with flags
   CHECK(t.addService("memo-svc+2", "TestMemo.wasm") == AccountNumber{primary, 2});
   CHECK(answers(AccountNumber{primary, 2}) == "memo-svc+2");
   const AccountNumber three{primary, 3};
   CHECK(t.addService(three, "TestMemo.wasm", std::uint64_t{0}) == three);
   CHECK(answers(three) == "memo-svc+3");

   // An account alone, with an auth service and with a key
   const AccountNumber four{primary, 4}, five{primary, 5};
   CHECK(t.addAccount(four) == four);
   CHECK(authOf(four) == AuthAny::service);
   CHECK(t.addAccount(five, subKey) == five);
   CHECK(authOf(five) == AuthSig::AuthSig::service);

   // An account that is not a sub-account is made as before
   CHECK(t.addAccount("alice") == AccountNumber{"alice"});
   CHECK(authOf(AccountNumber{"alice"}) == AuthAny::service);
}
