#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <services/system/SetCode.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/test/AbortService.hpp>
#include <services/test/RemoveCode.hpp>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

namespace psibase
{
   std::ostream& operator<<(std::ostream& os, const BlockHeaderAuthAccount& a)
   {
      return os << psio::to_ijson(a);
   }
}  // namespace psibase

namespace
{
   auto pubFromPem = [](std::string param) {  //
      return AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(param)};
   };

   auto privFromPem = [](std::string param) {  //
      return AuthSig::PrivateKeyInfo{AuthSig::parsePrivateKeyInfo(param)};
   };

   auto aliceKeys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----\n"
                          "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
                          "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
                          "-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
                           "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
                           "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
                           "-----END PRIVATE KEY-----\n")};

   // What is tested here is how the chain tracks verify services, whatever
   // they verify. One of the installed verifiers stands for all of them.
   using Verifier           = VerifyK1;
   const char* verifierWasm = "VerifyK1.wasm";

   std::vector<BlockHeaderAuthAccount> getActual(TestChain& t)
   {
      std::vector<BlockHeaderAuthAccount> result;
      std::vector<char>                   key       = psio::encode(psio::key{}, codePrefix());
      auto                                prefixLen = key.size();
      while (auto row = t.kvGreaterEqualRaw(CodeRow::db, key, prefixLen))
      {
         auto a = psio::from_pssz<CodeRow>(*row);
         if ((a.flags & CodeRow::isVerify) &&
             t.kvGet<CodeByHashRow>(CodeByHashRow::db,
                                    codeByHashKey(a.codeHash, a.vmType, a.vmVersion)))
            result.push_back({a.codeNum, a.codeHash, a.vmType, a.vmVersion});
         key = psio::encode(psio::key{}, a.key());
         key.push_back(0);
      }
      return result;
   }

   std::vector<BlockHeaderAuthAccount> getReported(TestChain& t)
   {
      if (auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey()))
      {
         if (status->consensus.next)
            return std::move(status->consensus.next->consensus.services);
         else
            return std::move(status->consensus.current.services);
      }
      return {};
   }
}  // namespace

// SetCode keeps one copy of each code and counts the accounts (and staged
// uploads) that name it; the copy is erased with its last reference.
TEST_CASE("SetCode: code is kept while referenced and erased with its last reference")
{
   DefaultTestChain t;
   constexpr auto   first  = AccountNumber{"refcount1"};
   constexpr auto   second = AccountNumber{"refcount2"};
   constexpr auto   stager = AccountNumber{"refcount3"};
   const char*      file   = "AbortService.wasm";

   auto setCode = [&](AccountNumber account, const char* filename)
   {
      transactor<SetCode> setCode{account, SetCode::service};
      // (no file removes the account's code: no bytes, and no size)
      auto stated = filename ? notCompressed(readWholeFile(filename)) : StatedCode{};
      // A new block each time: the same action is pushed more than once.
      t.startBlock();
      return t.pushTransaction(t.makeTransaction(
          {setCode.setCode(account, 0, 0, stated.inflatedSize, stated.code)}));
   };

   t.addService(first, file);
   t.addService(second, file);
   t.addAccount(stager);
   const auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(first)).value();
   {
      const auto other = t.kvGet<CodeRow>(CodeRow::db, codeKey(second)).value();
      REQUIRE(other.codeHash == row.codeHash);
      REQUIRE(other.vmType == row.vmType);
      REQUIRE(other.vmVersion == row.vmVersion);
   }
   auto stored = [&]
   {
      return t
          .kvGet<CodeByHashRow>(CodeByHashRow::db,
                                codeByHashKey(row.codeHash, row.vmType, row.vmVersion))
          .has_value();
   };
   REQUIRE(stored());

   // Deploying what an account already runs changes nothing.
   expect(setCode(first, file));
   CHECK(stored());

   // One of two references goes: the code stays, the other account runs it.
   expect(setCode(first, nullptr));
   CHECK(!t.kvGet<CodeRow>(CodeRow::db, codeKey(first)).has_value());
   CHECK(stored());

   // A staged upload is a reference too.
   {
      transactor<SetCode> stage{stager, SetCode::service};
      const auto stated = notCompressed(readWholeFile(file));
      expect(t.pushTransaction(t.makeTransaction(
          {stage.stageCode(second, 7, 0, 0, stated.inflatedSize, stated.code)})));
   }
   expect(setCode(second, nullptr));
   CHECK(stored());

   // The last reference goes: the code is erased.
   {
      transactor<SetCode> stage{stager, SetCode::service};
      expect(t.pushTransaction(t.makeTransaction({stage.unstageCode(second, 7)})));
   }
   CHECK(!stored());

   // It can be deployed again, and is erased again.
   expect(setCode(first, file));
   CHECK(stored());
   expect(setCode(first, nullptr));
   CHECK(!stored());
}

// Code is checked when it is stored: a transaction that stores code no node
// could run fails itself, rather than leaving the failure to whoever calls
// the service first.
TEST_CASE("SetCode: code that is not admissible fails the transaction that stores it")
{
   DefaultTestChain t;
   constexpr auto   account = AccountNumber{"admit1"};
   constexpr auto   stager  = AccountNumber{"admit2"};
   t.addAccount(account);
   t.addAccount(stager);

   auto wasm = [](std::initializer_list<unsigned char> sections)
   {
      std::vector<char> code{0, 'a', 's', 'm', 1, 0, 0, 0};
      code.insert(code.end(), sections.begin(), sections.end());
      return code;
   };
   struct Refused
   {
      std::vector<char> code;
      std::string       reason;
   };
   const std::vector<Refused> refused = {
       {{'n', 'o', 't', ' ', 'w', 'a', 's', 'm'}, "invalid native WASM header"},
       // An imported memory: services import functions only.
       {wasm({2, 7, 1, 0, 0, 2, 0, 1, 0}), "native WASM permits function imports only"},
       // 513 pages of memory on a chain that allows 512.
       {wasm({5, 4, 1, 0, 0x81, 0x04}), "native WASM exceeds max_pages"},
       // An import the node has no host function for: (import "env" "nosuch" (func)).
       {wasm({1,   4,   1, 0x60, 0,   0,   2,   14,  1,   3, 'e',
              'n', 'v', 6, 'n',  'o', 's', 'u', 'c', 'h', 0, 0}),
        "native WASM imports env.nosuch, which is not a host function"},
       // A host function with the wrong signature: env.kvClose takes an i32.
       {wasm({1,   4, 1,   0x60, 0,   0,   2,   15,  1,   3, 'e', 'n',
              'v', 7, 'k', 'v',  'C', 'l', 'o', 's', 'e', 0, 0}),
        "native WASM imports env.kvClose with a signature that is not the host function's"},
       // An entry point with the wrong signature: (func (export "called")), no parameters.
       {wasm({1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0, 7, 10, 1, 6, 'c', 'a', 'l', 'l', 'e', 'd', 0, 0,
              10, 4, 1, 2, 0, 0x0b}),
        "native WASM export called must be a function (i64, i64, i64, i32, i32) -> ()"},
       // `called` is the entry point every module must export. Types 0 (i64) -> () and
       // 1 (i64, i64, i64, i32, i32) -> (): only (func (export "start") (type 0)), then a
       // module with no export at all.
       {wasm({1,   13,  2,   0x60, 1,   0x7e, 0, 0x60, 5,  0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0, 3, 2, 1,
              0,   7,   9,   1,    5,   's',  't',
              'a', 'r', 't', 0,    0,   10,   4, 1,    2,  0,    0x0b}),
        "native WASM must export called, a function (i64, i64, i64, i32, i32) -> ()"},
       {wasm({}), "native WASM must export called, a function (i64, i64, i64, i32, i32) -> ()"},
   };
   // `start` is required of no module (doc/consensus/host-api.json, `exports`): the same two
   // types and only (func (export "called") (type 1)) is admissible.
   const auto onlyCalled =
       wasm({1,   13,  2,   0x60, 1,   0x7e, 0, 0x60, 5,  0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0, 3, 2, 1,
             1,   7,   10,  1,    6,   'c',  'a',
             'l', 'l', 'e', 'd',  0,   0,    10, 4,   1,  2,    0,    0x0b});
   // (`code` is a module: it is uploaded in a stream, not compressed, and
   // stored under the hash of that stream)
   auto stored = [&](const std::vector<char>& module)
   {
      // Under whichever version the chain deploys by default.
      const auto code = codeNotCompressed(std::span<const char>{module});
      const auto hash = sha256(code.data(), code.size());
      for (std::uint8_t version : {0, 1})
         if (t.kvGet<CodeByHashRow>(CodeByHashRow::db, codeByHashKey(hash, 0, version)))
            return true;
      return false;
   };

   transactor<SetCode> setCode{account, SetCode::service};
   transactor<SetCode> stage{stager, SetCode::service};
   std::uint64_t       id = 1;
   auto set = [&](const std::vector<char>& module)
   {
      const auto stated = notCompressed(module);
      return setCode.setCode(account, 0, 0, stated.inflatedSize, stated.code);
   };
   auto staged = [&](std::uint64_t id, const std::vector<char>& module)
   {
      const auto stated = notCompressed(module);
      return stage.stageCode(account, id, 0, 0, stated.inflatedSize, stated.code);
   };
   for (const auto& [code, reason] : refused)
   {
      t.startBlock();
      expect(t.pushTransaction(t.makeTransaction({set(code)})), reason);
      CHECK(!stored(code));
      CHECK(!t.kvGet<CodeRow>(CodeRow::db, codeKey(account)).has_value());
      // Staged code is stored the same way and refused the same way.
      expect(t.pushTransaction(t.makeTransaction({staged(id++, code)})), reason);
      CHECK(!stored(code));
   }

   // A module without `start` is stored.
   t.startBlock();
   expect(t.pushTransaction(t.makeTransaction({set(onlyCalled)})));
   CHECK(stored(onlyCalled));
   CHECK(t.kvGet<CodeRow>(CodeRow::db, codeKey(account)).has_value());

   // What is admissible is stored by either route, and the account runs it.
   const auto valid = readWholeFile("AbortService.wasm");
   t.startBlock();
   expect(t.pushTransaction(t.makeTransaction({staged(id, valid)})));
   CHECK(stored(valid));
   expect(t.pushTransaction(t.makeTransaction({set(valid)})));
   CHECK(t.kvGet<CodeRow>(CodeRow::db, codeKey(account)).has_value());
   expect(t.pushTransaction(t.makeTransaction(
              {transactor<AbortService>{account, account}.abort("admitted and running")})),
          "admitted and running");
}

// A DEFAULT CHAIN IS HANDED TO A TEST WITH NO CHANGE OF CONSENSUS WAITING
// (gofractally/psibase#3472). The boot names the chain's producers in its
// first block, and they are in office from the second (TestChain::boot):
// no change the boot asked for is waiting when the chain is handed over.
// FAULT: the boot asked for its producers in one of the transactions of its
// later blocks, and a change of consensus is in office two blocks after the
// block that asks. Where that was the boot's last transaction (which one it
// was depended on the bytes of the packages that followed it) the change
// was still waiting in a test's first block. There setcode refuses a change
// of the verify services, and one block later the boot's change took office
// among the test's own blocks, where a test that reads the headers counted
// it as its own.
TEST_CASE("A default chain is handed over with no change of consensus waiting")
{
   DefaultTestChain t;
   auto             status = t.kvGet<StatusRow>(StatusRow::db, statusKey());
   REQUIRE(status.has_value());
   CHECK(!status->consensus.next.has_value());

   // So a verify service can be added in a test's first block
   constexpr auto      added = AccountNumber{"verify-new"};
   transactor<SetCode> asAccount{added, SetCode::service};
   transactor<SetCode> asSetCode{SetCode::service, SetCode::service};
   const auto          stated = notCompressed(readWholeFile(verifierWasm));
   t.addAccount(added);
   CHECK(TraceResult{t.pushTransaction(t.makeTransaction(
                         {asAccount.setCode(added, 0, 0, stated.inflatedSize, stated.code),
                          asSetCode.setFlags(added, Verifier::serviceFlags)}))}
             .succeeded());
   // (the first block: none was started since the chain was handed over)
   auto after = t.kvGet<StatusRow>(StatusRow::db, statusKey());
   REQUIRE(after.has_value());
   CHECK(after->current.blockNum == status->current.blockNum);
}

TEST_CASE("Verify service tracking")
{
   DefaultTestChain t;
   t.addService(RemoveCode::service, "RemoveCode.wasm");
   REQUIRE(t.from(SetCode::service)
               .to<SetCode>()
               .setFlags(RemoveCode::service, RemoveCode::serviceFlags)
               .succeeded());
   t.addService(AbortService::service, "AbortService.wasm");

   auto removeCode = [&](AccountNumber account)
   {
      auto                   row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account)).value();
      transactor<RemoveCode> removeCode{RemoveCode::service, RemoveCode::service};
      return removeCode.removeCode(row.codeHash, row.vmType, row.vmVersion);
   };
   auto setCodeRow = [&](CodeRow row)
   {
      transactor<RemoveCode> removeCode{RemoveCode::service, RemoveCode::service};
      return removeCode.setCodeRow(row);
   };

   auto setCode = [&](AccountNumber account, const char* filename = nullptr)
   {
      transactor<SetCode> setCode{account, SetCode::service};
      auto stated = filename ? notCompressed(readWholeFile(filename)) : StatedCode{};
      return setCode.setCode(account, 0, 0, stated.inflatedSize, stated.code);
   };
   auto setFlags = [&](AccountNumber account, std::uint64_t flags)
   {
      transactor<SetCode> setCode{SetCode::service, SetCode::service};
      return setCode.setFlags(account, flags);
   };
   auto passOrFail = [&](std::vector<Action> actions)
   {
      SECTION("succeed")
      {
         expect(t.pushTransaction(t.makeTransaction(std::move(actions))));
      }
      SECTION("fail")
      {
         transactor<AbortService> abort{AbortService::service, AbortService::service};
         std::string              message{"abort after setting flags"};
         actions.push_back(abort.abort(message));
         expect(t.pushTransaction(t.makeTransaction(std::move(actions))), message);
      }
   };

   constexpr auto verify2 = AccountNumber{"verify2"};

   t.setAutoBlockStart(false);
   t.startBlock();

   SECTION("Add new service")
   {
      t.addAccount(verify2);
      passOrFail({setCode(verify2, verifierWasm), setFlags(verify2, Verifier::serviceFlags)});
   }
   SECTION("Add new service after flag")
   {
      t.addAccount(verify2);
      REQUIRE(t.from(SetCode::service)
                  .to<SetCode>()
                  .setFlags(verify2, Verifier::serviceFlags)
                  .succeeded());
      t.startBlock();
      passOrFail({setCode(verify2, verifierWasm)});
   }
   SECTION("Set flag without service")
   {
      t.addAccount(verify2);
      REQUIRE(t.from(SetCode::service)
                  .to<SetCode>()
                  .setFlags(verify2, Verifier::serviceFlags)
                  .succeeded());
   }
   SECTION("Set flag for service")
   {
      passOrFail({setFlags(RemoveCode::service, CodeRow::isVerify)});
   }
   SECTION("Unset flag for service")
   {
      passOrFail({setFlags(Verifier::service, 0)});
   }
   SECTION("Remove service")
   {
      passOrFail({setCode(Verifier::service, nullptr)});
   }
   SECTION("Remove code")
   {
      passOrFail({removeCode(Verifier::service)});
   }
   SECTION("Add without code")
   {
      passOrFail({setCodeRow({verify2, Verifier::serviceFlags, sha256("", 0), 0, 0})});
   }
   SECTION("Add and...")
   {
      t.addService(verify2, verifierWasm, Verifier::serviceFlags);
      SECTION("remove")
      {
         passOrFail({setCode(verify2, nullptr)});
      }
      SECTION("unset flag")
      {
         passOrFail({setFlags(verify2, 0)});
      }
      SECTION("remove code")
      {
         passOrFail({removeCode(verify2)});
      }
   }
   SECTION("Remove and...")
   {
      expect(t.pushTransaction(t.makeTransaction({setCode(Verifier::service, nullptr)})));
      SECTION("add")
      {
         passOrFail({setCode(Verifier::service, verifierWasm)});
      }
   }

   t.finishBlock();
   CHECK(getReported(t) == getActual(t));
}
