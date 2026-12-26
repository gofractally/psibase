// Stored code (doc/consensus/claims.md, section 5), as the SetCode service
// and the C++ that forms code keep it: code is one Brotli stream, its
// uploader states what it inflates to, and SetCode keeps that size beside
// its count. What is expected here comes from the text and from
// doc/consensus/vectors/stored-code.json, which the Rust service's tests
// read too (rust/node/psinode-native/tests/system_services.rs).
//
// This test is one wasm. The node it runs on holds a code row to the rule
// when the row is written; the texts of those refusals are the node's.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <psibase/storedCode.hpp>
#include <psibase/testerApi.hpp>
#include <services/system/SetCode.hpp>

// (the light validator of the snapshot tools: a header only)
#include "../../../programs/snapshot/LightValidator.hpp"

#include <algorithm>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

using namespace psibase;
using namespace SystemService;

namespace
{
   struct NotCompressedCase
   {
      std::uint32_t              length;
      std::uint32_t              codeLength;
      std::string                codeHash;
      std::optional<std::string> code;
   };
   PSIO_REFLECT(NotCompressedCase, length, codeLength, codeHash, code)
   struct NotCompressed
   {
      std::string                    note;
      std::vector<NotCompressedCase> cases;
   };
   PSIO_REFLECT(NotCompressed, note, cases)
   struct SetCodeVector
   {
      std::string   note;
      std::string   service;
      std::string   method;
      std::string   account;
      std::uint8_t  vmType;
      std::uint8_t  vmVersion;
      std::uint32_t inflatedSize;
      std::string   code;
      std::string   codeHash;
      std::string   data;
   };
   PSIO_REFLECT(SetCodeVector,
                note,
                service,
                method,
                account,
                vmType,
                vmVersion,
                inflatedSize,
                code,
                codeHash,
                data)
   struct RowVector
   {
      std::string  note;
      std::uint8_t vmType;
      std::uint8_t vmVersion;
      std::string  key;
      std::string  value;
   };
   PSIO_REFLECT(RowVector, note, vmType, vmVersion, key, value)
   struct StreamCase
   {
      std::string                  name;
      std::string                  code;
      std::string                  outcome;
      std::optional<std::uint32_t> inflatedSize;
      std::optional<std::string>   inflatedHash;
      std::optional<std::string>   note;
   };
   PSIO_REFLECT(StreamCase, name, code, outcome, inflatedSize, inflatedHash, note)
   // (the lists of the file this test does not read are skipped)
   struct Vectors
   {
      std::uint32_t           limit;
      SetCodeVector           setCode;
      RowVector               row;
      std::vector<StreamCase> streams;
      NotCompressed           notCompressed;
   };
   PSIO_REFLECT(Vectors, limit, setCode, row, streams, notCompressed)

   Vectors readVectors()
   {
      return psio::from_ijson<Vectors>(readWholeFile("stored-code.json"));
   }

   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (char ch : bytes)
      {
         const auto b = static_cast<unsigned char>(ch);
         result.push_back(digits[b >> 4]);
         result.push_back(digits[b & 15]);
      }
      return result;
   }
   std::string hex(const Checksum256& hash)
   {
      return hex(std::span<const char>{reinterpret_cast<const char*>(hash.data()), hash.size()});
   }
   std::vector<char> unhex(std::string_view text)
   {
      REQUIRE(text.size() % 2 == 0);
      auto nibble = [](char ch) -> unsigned
      {
         const bool digit = (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f');
         REQUIRE(digit);
         return ch <= '9' ? ch - '0' : ch - 'a' + 10;
      };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   // The smallest module a chain takes, with `mark` in a section of its
   // own so that two of them are two modules: one type
   // (i64, i64, i64, i32, i32) -> (), one function, exported as `called`.
   std::vector<char> module(unsigned char mark)
   {
      return {0,    'a',  's', 'm', 1,   0,   0,   0,   1,   9, 1, 0x60, 5,  0x7e, 0x7e, 0x7e,
              0x7f, 0x7f, 0,   3,   2,   1,   0,   7,   10,  1, 6, 'c',  'a', 'l',  'l',  'e',
              'd',  0,    0,   10,  4,   1,   2,   0,   0x0b,
              // a custom section named "m" with one byte
              0,    3,    1,   'm', static_cast<char>(mark)};
   }

   const char* const storedOther = "the code is stored with another size than was stated";
   const char* const otherSize   = "the code does not inflate to the size stated for it";
   const char* const aboveLimit  = "the code states a size above the limit for a module";
   const char* const removalSize = "removing code states no size";
   const char* const notOneStream = "the code is not one complete Brotli stream";

   struct Chain
   {
      DefaultTestChain t;

      // (a new block each time: the same action is pushed more than once)
      auto set(AccountNumber             account,
               std::uint32_t             inflatedSize,
               const std::vector<char>&  code)
      {
         transactor<SetCode> setCode{account, SetCode::service};
         t.startBlock();
         return t.pushTransaction(
             t.makeTransaction({setCode.setCode(account, 0, 0, inflatedSize, code)}));
      }
      std::optional<CodeRow> codeOf(AccountNumber account)
      {
         return t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
      }
      // The code's row, under whichever version the chain stores new code
      // with (a request names version 0: the chain's default)
      std::optional<CodeByHashRow> row(const Checksum256& hash)
      {
         for (std::uint8_t version : {0, 1})
            if (auto row = t.kvGet<CodeByHashRow>(CodeByHashRow::db,
                                                  codeByHashKey(hash, 0, version)))
               return row;
         return std::nullopt;
      }
      // SetCode's count of what names the code, with the size it was
      // stored with: (inflatedSize, numRefs)
      std::optional<std::pair<std::uint32_t, std::uint32_t>> counted(const Checksum256& hash)
      {
         auto counts = SetCode::Tables{SetCode::service}.open<CodeRefCountTable>();
         for (std::uint8_t version : {0, 1})
            if (auto row = counts.get(std::tuple(hash, std::uint8_t{0}, version)))
               return std::pair{row->inflatedSize, row->numRefs};
         return std::nullopt;
      }
      bool staged(AccountNumber from, std::uint64_t id, AccountNumber service)
      {
         return SetCode::Tables{SetCode::service}
             .open<StagedCodeTable>()
             .get(std::tuple(from, id, service))
             .has_value();
      }
   };
   using Counted = std::optional<std::pair<std::uint32_t, std::uint32_t>>;
}  // namespace

TEST_CASE("stored code: a module put in a stream without compressing is as the vectors say")
{
   const auto vectors = readVectors();
   REQUIRE(vectors.notCompressed.cases.size() == 8);
   CHECK(maxInflatedCode == vectors.limit);
   for (const auto& c : vectors.notCompressed.cases)
   {
      INFO("a module of " << c.length << " bytes");
      const std::vector<char> module(c.length, char{0x07});
      const auto              code = codeNotCompressed(std::span<const char>{module});
      CHECK(code.size() == c.codeLength);
      CHECK(hex(sha256(code.data(), code.size())) == c.codeHash);
      if (c.code)
         CHECK(hex(code) == *c.code);
      const auto stated = notCompressed(module);
      CHECK(stated.inflatedSize == c.length);
      CHECK(stated.code == code);
   }
}

// A tester program that forms a code row from the code of a block header
// (which states no size) asks the tester for the size: the tester answers
// with the one decoder. The snapshot tools do, through
// inflatedSizeOfHeaderCode.
TEST_CASE("stored code: the tester gives the size a stream inflates to, or says why it is none")
{
   const auto vectors = readVectors();
   REQUIRE(vectors.streams.size() == 27);
   auto result = []
   {
      char       text[256];
      const auto length = tester::raw::getResult(text, sizeof(text), 0);
      REQUIRE(length <= sizeof(text));
      return std::string{text, length};
   };
   const std::vector<std::string> texts = {
       "the code is not one complete Brotli stream",
       "bytes follow the end of the code's Brotli stream",
       "the code inflates to more than the limit",
   };
   unsigned taken = 0, refused = 0;
   for (const auto& c : vectors.streams)
   {
      INFO(c.name);
      const auto code = unhex(c.code);
      const auto size = tester::raw::testerCodeInflatedSize(code.data(), code.size());
      const std::span<const std::uint8_t> bytes{
          reinterpret_cast<const std::uint8_t*>(code.data()), code.size()};
      if (c.outcome == "accepted")
      {
         ++taken;
         REQUIRE(c.inflatedSize.has_value());
         CHECK(size == *c.inflatedSize);
         // nothing is left where the text of a refusal would be
         CHECK(result().empty());
         CHECK(inflatedSizeOfHeaderCode(bytes) == *c.inflatedSize);
      }
      else
      {
         ++refused;
         REQUIRE(c.outcome == "refused");
         CHECK(size == -1);
         const auto why = result();
         CHECK(std::ranges::find(texts, why) != texts.end());
         // (inflatedSizeOfHeaderCode would end this program here, with
         // "Wrong code: " and that text: a tester program is built
         // without exceptions)
      }
   }
   CHECK(taken >= 10);
   CHECK(refused >= 10);
}

TEST_CASE("stored code: setCode packs to the bytes of the vectors")
{
   const auto vectors = readVectors();
   const auto& v      = vectors.setCode;
   // (the file writes an account and a method as their 8 packed bytes)
   auto number = [](const std::string& packed)
   {
      const auto bytes = unhex(packed);
      REQUIRE(bytes.size() == 8);
      std::uint64_t value = 0;
      for (std::size_t i = 0; i < 8; ++i)
         value |= std::uint64_t{static_cast<unsigned char>(bytes[i])} << (8 * i);
      return value;
   };
   const auto account = AccountNumber{number(v.account)};
   transactor<SetCode> setCode{account, SetCode::service};
   const auto action =
       setCode.setCode(account, v.vmType, v.vmVersion, v.inflatedSize, unhex(v.code));
   CHECK(hex(action.rawData) == v.data);
   CHECK(action.service.value == number(v.service));
   CHECK(action.method.value == number(v.method));
   CHECK(hex(sha256(unhex(v.code).data(), unhex(v.code).size())) == v.codeHash);
}

TEST_CASE("stored code: the row of code packs to the key and value of the vectors")
{
   const auto vectors = readVectors();
   const auto code    = unhex(vectors.setCode.code);
   const CodeByHashRow row{.codeHash     = sha256(code.data(), code.size()),
                           .vmType       = vectors.row.vmType,
                           .vmVersion    = vectors.row.vmVersion,
                           .inflatedSize = vectors.setCode.inflatedSize,
                           .code{code.begin(), code.end()}};
   CHECK(hex(psio::to_pssz(row)) == vectors.row.value);
   CHECK(hex(psio::to_key(row.key())) == vectors.row.key);
   const auto back = psio::from_pssz<CodeByHashRow>(unhex(vectors.row.value));
   CHECK(back.inflatedSize == vectors.setCode.inflatedSize);
   CHECK(hex(std::span<const char>{reinterpret_cast<const char*>(back.code.data()),
                                   back.code.size()}) == vectors.setCode.code);
}

// The Rust service's `setcode_its_rows_checks_and_texts`, the part about
// sizes, on the C++ service.
TEST_CASE("stored code: SetCode keeps the size stated and holds later uploads to it")
{
   Chain          chain;
   constexpr auto alice = AccountNumber{"alice"};
   constexpr auto bob   = AccountNumber{"bob"};
   chain.t.addAccount(alice);
   chain.t.addAccount(bob);

   const auto          moduleOne = module(1);
   const auto          moduleTwo = module(2);
   const std::uint32_t size1     = moduleOne.size();
   const std::uint32_t size2     = moduleTwo.size();
   const auto          one       = codeNotCompressed(std::span<const char>{moduleOne});
   const auto          two       = codeNotCompressed(std::span<const char>{moduleTwo});
   const auto          h1        = sha256(one.data(), one.size());
   const auto          h2        = sha256(two.data(), two.size());

   // The stated size of code that is new is the node's to hold, when the
   // code's row is written; nothing of the action stays.
   expect(chain.set(alice, maxInflatedCode + 1, one), aboveLimit);
   for (std::uint32_t wrong : {size1 + 1, size1 - 1, std::uint32_t{0}})
   {
      INFO("stated " << wrong);
      expect(chain.set(alice, wrong, one), otherSize);
   }
   // the module as it was built is not code
   expect(chain.set(alice, size1, moduleOne), notOneStream);
   CHECK(chain.counted(h1) == Counted{});
   CHECK(!chain.row(h1));
   CHECK(!chain.codeOf(alice));

   // The row holds the code as it was sent, with the size stated; the
   // count's row holds that size too.
   expect(chain.set(alice, size1, one));
   {
      const auto row = chain.row(h1);
      REQUIRE(row.has_value());
      CHECK(row->inflatedSize == size1);
      CHECK(std::vector<char>(row->code.begin(), row->code.end()) == one);
      const auto account = chain.codeOf(alice);
      REQUIRE(account.has_value());
      CHECK(account->codeHash == h1);
   }
   CHECK(chain.counted(h1) == Counted{{size1, 1}});

   // init counts again what the code table names, each with the size in
   // its code's own row.
   {
      transactor<SetCode> asAlice{alice, SetCode::service};
      chain.t.startBlock();
      expect(chain.t.pushTransaction(chain.t.makeTransaction({asAlice.init()})));
   }
   CHECK(chain.counted(h1) == Counted{{size1, 1}});

   // Code that is stored: no row is written for it again, so the service
   // holds the size stated to the one it is stored with, for the account
   // that has it and for another. A size above the limit is another size
   // and no more: the node is not asked.
   expect(chain.set(alice, size1 + 1, one), storedOther);
   expect(chain.set(bob, size1 - 1, one), storedOther);
   expect(chain.set(bob, 0, one), storedOther);
   expect(chain.set(bob, maxInflatedCode + 1, one), storedOther);
   CHECK(chain.counted(h1) == Counted{{size1, 1}});
   CHECK(!chain.codeOf(bob));

   // the same code again changes nothing; a second account shares it
   expect(chain.set(alice, size1, one));
   CHECK(chain.counted(h1) == Counted{{size1, 1}});
   expect(chain.set(bob, size1, one));
   CHECK(chain.counted(h1) == Counted{{size1, 2}});

   // other code: the old count drops
   expect(chain.set(alice, size2, two));
   CHECK(chain.counted(h1) == Counted{{size1, 1}});
   CHECK(chain.counted(h2) == Counted{{size2, 1}});

   // no bytes remove the account's code, and state no size
   expect(chain.set(bob, 1, {}), removalSize);
   {
      const auto account = chain.codeOf(bob);
      REQUIRE(account.has_value());
      CHECK(account->codeHash == h1);
   }
   expect(chain.set(bob, 0, {}));
   CHECK(chain.counted(h1) == Counted{});
   CHECK(!chain.row(h1));
   CHECK(!chain.codeOf(bob));
}

// gofractally/psibase#3296: an account that takes staged code it already
// runs gives back the hold of the staged row. (The Rust service's
// `setcode_gives_back_the_hold_of_staged_code_the_account_already_runs`.)
TEST_CASE("stored code: SetCode gives back the hold of staged code the account already runs")
{
   Chain          chain;
   constexpr auto alice = AccountNumber{"alice"};
   constexpr auto bob   = AccountNumber{"bob"};
   chain.t.addAccount(alice);
   chain.t.addAccount(bob);

   const auto          moduleX = module(1);
   const std::uint32_t size    = moduleX.size();
   const auto          x       = codeNotCompressed(std::span<const char>{moduleX});
   const auto          hash    = sha256(x.data(), x.size());

   // 1. alice runs X: one holder.
   expect(chain.set(alice, size, x));
   CHECK(chain.counted(hash) == Counted{{size, 1}});
   // 2. bob stages X for alice: two. A staged upload states the size too,
   //    and is held to the one the code is stored with.
   transactor<SetCode> asBob{bob, SetCode::service};
   chain.t.startBlock();
   expect(chain.t.pushTransaction(
              chain.t.makeTransaction({asBob.stageCode(alice, 5, 0, 0, size + 1, x)})),
          storedOther);
   CHECK(chain.counted(hash) == Counted{{size, 1}});
   chain.t.startBlock();
   expect(chain.t.pushTransaction(
       chain.t.makeTransaction({asBob.stageCode(alice, 5, 0, 0, size, x)})));
   CHECK(chain.counted(hash) == Counted{{size, 2}});
   CHECK(chain.staged(bob, 5, alice));
   // 3. alice takes the staged code, which is the code she runs: the
   //    staged row is gone, and so is its hold.
   transactor<SetCode> asAlice{alice, SetCode::service};
   chain.t.startBlock();
   expect(chain.t.pushTransaction(
       chain.t.makeTransaction({asAlice.setCodeStaged(bob, 5, 0, 0, hash)})));
   CHECK(!chain.staged(bob, 5, alice));
   {
      const auto account = chain.codeOf(alice);
      REQUIRE(account.has_value());
      CHECK(account->codeHash == hash);
   }
   CHECK(chain.counted(hash) == Counted{{size, 1}});
   CHECK(chain.row(hash).has_value());
   // 4. alice removes her code: nobody holds X, and its bytes are gone.
   expect(chain.set(alice, 0, {}));
   CHECK(chain.counted(hash) == Counted{});
   CHECK(!chain.row(hash));
}

// The light validator of the snapshot tools is asked, of a change of
// services a header announces, whether the code the header came with can
// become the services' rows. Code that is not one stream cannot: the
// answer is no and the program goes on (updateServices would end it with
// "Wrong code"). The streams are the vector file's.
TEST_CASE("stored code: the light validator says no to a header whose code is no stream")
{
   const auto vectors = readVectors();
   auto       bytesOf = [](const std::string& hex)
   {
      const auto code = unhex(hex);
      return std::vector<std::uint8_t>{code.begin(), code.end()};
   };
   auto service = [](const std::vector<std::uint8_t>& code)
   {
      return BlockHeaderAuthAccount{.codeNum   = AccountNumber{"verify-new"},
                                    .codeHash  = sha256(code.data(), code.size()),
                                    .vmType    = 0,
                                    .vmVersion = 0};
   };
   unsigned taken = 0, refused = 0;
   for (const auto& c : vectors.streams)
   {
      INFO(c.name);
      const auto code = bytesOf(c.code);
      // (a service the header announces, with its code: the code is the
      // code of the hash the service names)
      const bool can =
          LightValidator::canUpdateServices({}, {service(code)}, {BlockHeaderCode{0, 0, code}});
      if (c.outcome == "accepted")
      {
         ++taken;
         CHECK(can);
      }
      else
      {
         ++refused;
         REQUIRE(c.outcome == "refused");
         CHECK(!can);
      }
   }
   CHECK(taken >= 10);
   CHECK(refused >= 10);
   // The answers it gave before stand: code the header does not come
   // with, and code of no service it announces
   const auto stream = bytesOf(vectors.setCode.code);
   CHECK(LightValidator::canUpdateServices({}, {service(stream)}, {BlockHeaderCode{0, 0, stream}}));
   CHECK(!LightValidator::canUpdateServices({}, {service(stream)}, {}));
   CHECK(!LightValidator::canUpdateServices({}, {}, {BlockHeaderCode{0, 0, stream}}));
}
