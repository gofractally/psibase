// The types that psibase declares in both C++ and Rust, as C++ declares them:
// their Schema IR and sample values in pSSZ, key and I-JSON form, written as
// one fixture, `rust-twins.json`, beside this file.
//
// This test fails when the fixture is not what the C++ declarations give
// (set PSIBASE_WRITE_RUST_TWINS=1 to rewrite it). The Rust test
// `rust/psibase/tests/psio_twins.rs` reads the same file and requires the
// Rust declaration of each type to have the same schema, to read every
// value, and to write the same bytes, key and text. The two languages are
// therefore compared through one file that neither can change alone.
//
// Native only (it reads and writes a file of the source tree).
#include <psibase/AccountNumber.hpp>
#include <psibase/ContentId.hpp>
#include <psibase/Memo.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/SnapshotHeader.hpp>
#include <psibase/SocketInfo.hpp>
#include <psibase/TokenName.hpp>
#include <psibase/TokenNumbers.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/schema.hpp>
#include <psibase/trace.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/XKeys.hpp>
#include <services/local/XPackages.hpp>
#include <services/local/XPeers.hpp>
#include <services/local/XProxy.hpp>
#include <services/local/XSites.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/CpuLimit.hpp>
#include <services/system/Db.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/Producers.hpp>
#include <services/system/Spki.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/StagedTx.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VerifyBls.hpp>
#include <services/system/VerifyBr1.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/system/VerifyR1.hpp>
#include <services/user/DynLd.hpp>
#include <services/user/Nft.hpp>
#include <services/user/Packages.hpp>
#include <services/user/Sites.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/tokenTypes.hpp>

#include <psio/emit_pssz.hpp>
#include <psio/helpers.hpp>
#include <psio/json.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_ir.hpp>
#include <psio/pssz_ir_json.hpp>
#include <psio/schema_builder.hpp>

#include <catch2/catch_all.hpp>

#include <cstdlib>
#include <fstream>
#include <limits>
#include <span>
#include <sstream>
#include <string>
#include <string_view>
#include <vector>

// Services that are declared in both languages, as interfaces: their
// functions are the methods PSIO_REFLECT lists. The name is the account the
// service runs on, which is what the Rust service macro knows it by.
namespace twins
{
   using SetCode      = SystemService::SetCode;
   using AuthDelegate = SystemService::AuthDelegate;
   PSIO_INTERFACE(SetCode, types(), name("setcode"))
   PSIO_INTERFACE(AuthDelegate, types(), name("auth-delg"))
}  // namespace twins

// A sample call of `Service::method`, for the fixture `f`.
#define CALL(Service, account, method, ...)                                           \
   f.call<Service, *psio::reflect<Service>::index_of_method(#method)>(account, #method \
                                                                      __VA_OPT__(, ) __VA_ARGS__)

namespace
{
   template <typename Bytes>
   std::string hex(const Bytes& bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (unsigned char c : bytes)
      {
         out += digits[c >> 4];
         out += digits[c & 15];
      }
      return out;
   }

   // The decimals of the fixture, which the test of `psibase_types()` below
   // reads as well: nothing; one decimal place; four with trailing zeros;
   // the largest quantity at the most places; then nothing at four places
   // ("0.0000"), a quantity shorter than its places ("0.0005": zeros after
   // the point that the quantity does not have), a fraction that ends in
   // zeros ("12.5000"), and the largest quantity at no places.
   std::vector<UserService::Decimal> decimals()
   {
      using UserService::Decimal;
      using UserService::Precision;
      using UserService::Quantity;
      constexpr auto max64   = std::numeric_limits<std::uint64_t>::max();
      auto           decimal = [](std::uint64_t quantity, std::uint8_t places)
      { return Decimal{Quantity{quantity}, Precision{places}}; };
      return {decimal(0, 0),     decimal(15, 1), decimal(1'0000, 4),  decimal(max64, 8),
              decimal(0, 4),     decimal(5, 4),  decimal(12'5000, 4), decimal(max64, 0)};
   }

   // A JSON string holding `text`.
   std::string jsonString(std::string_view text)
   {
      std::string out = "\"";
      for (char c : text)
      {
         if (c == '"' || c == '\\')
            out += '\\';
         out += c;
      }
      return out + "\"";
   }

   struct Fixture
   {
      psio::SchemaBuilder builder;
      std::string         vectors;
      std::string         calls;
      std::string         names;
      std::string         transactions;

      // The methods of a service with the names of their parameters, as
      // `PSIO_REFLECT(Service, method(name, params...))` states them: the
      // names of an action's arguments in JSON.
      template <typename Service>
      void interfaceNames(std::string_view account)
      {
         using R = psio::reflect<Service>;
         std::string methods;
         R::for_each_method(
             [&](auto index, std::string_view name)
             {
                constexpr std::size_t I = decltype(index)::value;
                if (!methods.empty())
                   methods += ",";
                methods += jsonString(name) + ":[";
                bool first = true;
                for (std::string_view param : R::template method_param_names<I>)
                {
                   if (!first)
                      methods += ",";
                   first = false;
                   methods += jsonString(param);
                }
                methods += "]";
             });
         if (!names.empty())
            names += ",\n";
         names += "{\"service\":" + jsonString(account) + ",\"methods\":{" + methods + "}}";
      }

      // The arguments of a call of method `I` of `Service`, as psibase packs
      // them (`Actor`, `transactor`, the tester): the method's argument list,
      // with the cap the method declares.
      template <typename Service, std::size_t I, typename... Args>
      void call(std::string_view interface, std::string_view method, Args&&... args)
      {
         if (!calls.empty())
            calls += ",\n";
         calls += "{\"interface\":" + jsonString(interface) + ",\"method\":" + jsonString(method) +
                  ",\"pssz\":" +
                  jsonString(hex(psio::method_args_to_pssz<Service, I>(std::forward<Args>(args)...))) +
                  "}";
      }

      template <typename T>
      void add(std::string_view name, const std::vector<T>& values)
      {
         builder.insert<T>(std::string{name});
         for (const auto& value : values)
            vector(name, value, jsonString(hex(psio::to_key(value))));
      }

      // A type that is never a key (a transaction, a schema).
      template <typename T>
      void addWithoutKey(std::string_view name, const std::vector<T>& values)
      {
         builder.insert<T>(std::string{name});
         for (const auto& value : values)
            vector(name, value, "null");
      }

      template <typename T>
      void vector(std::string_view name, const T& value, const std::string& key)
      {
         if (!vectors.empty())
            vectors += ",\n";
         vectors += "{\"type\":" + jsonString(name) +
                    ",\"pssz\":" + jsonString(hex(psio::to_pssz(value))) + ",\"key\":" + key +
                    ",\"ijson\":" + jsonString(psio::to_ijson(value)) + "}";
      }

      // A transaction as a client sends it, and its id: the SHA-256 of the
      // packed `Transaction` (the content of `SignedTransaction::transaction`).
      void transaction(std::string_view name, const psibase::Transaction& trx)
      {
         psibase::SignedTransaction signedTrx{psio::shared_pssz<psibase::Transaction>{trx}};
         const auto id = psibase::sha256(signedTrx.transaction.data(), signedTrx.transaction.size());
         if (!transactions.empty())
            transactions += ",\n";
         transactions += "{\"name\":" + jsonString(name) +
                         ",\"signed\":" + jsonString(hex(psio::to_pssz(signedTrx))) +
                         ",\"id\":" + jsonString(hex(id)) +
                         ",\"ijson\":" + jsonString(psio::to_ijson(signedTrx)) + "}";
      }

      std::string text() &&
      {
         return "{\n\"schema_ir\":" + jsonString(hex(psio::emit_pssz(std::move(builder).build()))) +
                ",\n\"vectors\":[\n" + vectors + "\n],\n\"calls\":[\n" + calls +
                "\n],\n\"transactions\":[\n" + transactions + "\n],\n\"names\":[\n" + names +
                "\n]\n}\n";
      }
   };

   std::string build()
   {
      using namespace psibase;
      using UserService::Decimal;
      using UserService::PackageExport;
      using UserService::PackageRef;
      using UserService::Precision;
      using UserService::Quantity;
      constexpr auto max64 = std::numeric_limits<std::uint64_t>::max();

      Fixture f;

      // Names.
      f.add<AccountNumber>("AccountNumber", {AccountNumber{}, AccountNumber{"alice"},
                                             AccountNumber{"a-b-c"}, AccountNumber{"zzzzzzzzzz"},
                                             AccountNumber{"alice+7"}, AccountNumber{"alice+255"}});
      f.add<MethodNumber>("MethodNumber",
                          {MethodNumber{}, MethodNumber{"transfer"}, MethodNumber{"setcode"},
                           MethodNumber{"someVeryLongMethodNameThatHashes"}});

      // Wrappers and token amounts.
      f.add<Memo>("Memo", {Memo{}, Memo{"hello"}, Memo{std::string(80, 'm')},
                           Memo{"gr\xc3\xbc\xc3\x9f dich"}});
      f.add<Precision>("Precision", {Precision{0}, Precision{4}, Precision{8}});
      auto quantity = [](std::uint64_t value) { return Quantity{value}; };
      f.add<Quantity>("Quantity", {quantity(0), quantity(1), quantity(1'0000), quantity(max64)});
      f.add<Decimal>("Decimal", decimals());

      // A token's name and a content id: their texts in JSON, their bytes
      // in PSSZ. (A number that is no name's code, and bytes that are no
      // content id, are not here: their text does not read back.)
      // (constexpr: a text that is no name does not compile.)
      constexpr TokenName psi = *TokenName::fromExact("psi"), usdSavings = *TokenName::fromExact("usd-savings"),
                          btcMain = *TokenName::fromExact("btc-main"), a = *TokenName::fromExact("a");
      f.add<TokenName>("TokenName", {psi, usdSavings, btcMain, a});
      {
         site_files::Handle raw{1, site_files::codecRaw, 0x12, 32};
         site_files::Handle node{1, site_files::codecDagPb, 0x12, 32};
         for (std::size_t i = 0; i < 32; ++i)
         {
            raw[4 + i]  = static_cast<std::uint8_t>(i);
            node[4 + i] = static_cast<std::uint8_t>(0xff - 3 * i);
         }
         f.add<ContentId>("ContentId", {ContentId{raw}, ContentId{node}});
      }

      // The token ledger's amount, volume and tag: their decimal digits in
      // a string in JSON, their number in PSSZ. 2^53 + 1 is the first number
      // a float does not hold. (A volume is not a key in Rust.)
      {
         constexpr psio::uint128 max128 = ~psio::uint128{0};
         f.add<Amount>("Amount", {Amount{}, Amount{12345}, Amount{(1ull << 53) + 1}, Amount{max64}});
         f.addWithoutKey<Volume>("Volume",
                                 {Volume{}, Volume{2600}, Volume{(1ull << 53) + 1},
                                  Volume{psio::uint128{1} << 64}, Volume{max128}});
         f.add<Tag>("Tag", {Tag{}, Tag{7}, Tag{max64}});
         // A transfer's number: every real one is above 2^53, and from
         // 2038 above 2^63.
         f.add<Seq>("Seq", {Seq{}, Seq{7}, Seq{0xf000'0000'0000'0007ull}});
      }

      // Core records.
      f.add<BlockHeaderCode>("BlockHeaderCode",
                             {BlockHeaderCode{}, BlockHeaderCode{1, 2, {0x00, 0x61, 0x73, 0x6d}}});
      f.add<HttpHeader>("HttpHeader",
                        {HttpHeader{}, HttpHeader{"Content-Type", "application/json"}});
      f.add<VMOptions>("VMOptions", {VMOptions{}, VMOptions{1, 2, 3, 4}});
      f.add<WasmConfigRow>("WasmConfigRow",
                           {WasmConfigRow{}, WasmConfigRow{32, VMOptions{1, 2, 3, 4}}});
      f.add<ConsensusChangeRow>("ConsensusChangeRow",
                                {ConsensusChangeRow{}, ConsensusChangeRow{1, 2, 0xfffffffe}});
      // The block header (doc/consensus/header-v2.md): neither optional
      // at the end, the code alone, the delta alone (the code's place
      // stays and holds 00), and both; then with the delta set
      // (doc/consensus/delta-set-attestation.md, section 3): the set
      // alone (two places stay and hold 00) and all three. With it the
      // records that hold a header.
      {
         StateDeltaRef delta{.size = 0x0102030405060708ull};
         delta.id[0]  = 0xd1;
         delta.id[31] = 0x1d;
         f.add<StateDeltaRef>("StateDeltaRef", {StateDeltaRef{}, delta});
         BlockHeader plain{};
         plain.blockNum   = 7;
         plain.producer   = AccountNumber{"prod"};
         plain.term       = 3;
         plain.commitNum  = 5;
         plain.trxHash[0] = 0x7a;
         auto withCode     = plain;
         withCode.authCode = std::vector{BlockHeaderCode{1, 2, {0x00, 0x61, 0x73, 0x6d}}};
         auto withDelta          = plain;
         withDelta.previousDelta = delta;
         auto withBoth          = withCode;
         withBoth.previousDelta = delta;
         DeltaSetRef set{.through = 255};
         set.id[0]  = 0x5e;
         set.id[31] = 0xe5;
         f.add<DeltaSetRef>("DeltaSetRef", {DeltaSetRef{}, set});
         auto withSet     = plain;
         withSet.deltaSet = set;
         auto withAll     = withBoth;
         withAll.deltaSet = set;
         f.add<BlockHeader>("BlockHeader", {BlockHeader{}, plain, withCode, withDelta, withBoth,
                                            withSet, withAll});
         f.add<BlockInfo>("BlockInfo", {BlockInfo{}, BlockInfo{plain}, BlockInfo{withBoth},
                                        BlockInfo{withSet}, BlockInfo{withAll}});
         StatusRow status{};
         status.chainId[0] = 0xc1;
         status.current    = withDelta;
         status.head       = BlockInfo{plain};
         // The chain's debug status: absent, set, and present but not set
         StatusRow debugStatus = status;
         debugStatus.debug     = true;
         StatusRow notDebug    = status;
         notDebug.debug        = false;
         f.add<StatusRow>("StatusRow", {StatusRow{}, status, debugStatus, notDebug});
         // The block: no transactions; two, with and without the proofs
         // section (doc/consensus/block-sections.md, section 1)
         Block empty{};
         empty.header = plain;
         empty.proofs.emplace();
         Block two{};
         two.header = withDelta;
         for (int i = 0; i < 2; ++i)
         {
            Transaction t{};
            t.tapos.refBlockIndex = static_cast<std::uint8_t>(i + 1);
            two.transactions.push_back(psio::shared_pssz<Transaction>{t});
         }
         two.subjectiveData = {{}, {{'\x51', '\x52'}, {}}};
         two.proofHash[0]   = 0x9f;
         two.proofs         = {{{{'\xa1'}}, {}}};
         auto bare          = two;
         bare.proofs.reset();
         // The record of failed events and the commits to delta sets
         // (doc/consensus/header-v2.md, section 10;
         // delta-set-attestation.md, section 3): each alone, and both on
         // a block without its proofs section, where the place of the
         // proofs stays
         DeltaCommit commit{.producer = AccountNumber{"prod"}, .through = 255};
         commit.commit[0]  = 0xc0;
         commit.commit[31] = 0x0c;
         commit.proof      = {'\x09', '\x08', '\x07'};
         DeltaCommit unsignedCommit{.producer = AccountNumber{"other"}, .through = 255};
         f.add<DeltaCommit>("DeltaCommit", {DeltaCommit{}, commit, unsignedCommit});
         // The rows of native that a block's commits and a header's set
         // leave (tables 25 and 26): the row of table 26 before anything
         // is revealed, with a set revealed, and with one attested too
         f.add<DeltaCommitRow>("DeltaCommitRow",
                               {DeltaCommitRow{},
                                DeltaCommitRow{commit.producer, commit.through, commit.commit}});
         f.add<ProducerChangeBlocks>("ProducerChangeBlocks",
                                     {ProducerChangeBlocks{}, ProducerChangeBlocks{300, 302}});
         DeltaAttestRow within{.changes = {{2, 2}}};
         DeltaAttestRow revealed{.revealed = set, .revealedAt = 260, .changes = {{300, 302}}};
         DeltaSetRef    next{.through = 511};
         next.id[7] = 0x77;
         DeltaAttestRow attested{.revealed   = next,
                                 .revealedAt = 520,
                                 .attested   = set,
                                 .attestedAt = 260,
                                 .changes    = {{300, 302}, {400, 400}}};
         f.add<DeltaAttestRow>("DeltaAttestRow", {DeltaAttestRow{}, within, revealed, attested});
         f.add<EventRootRow>("EventRootRow", {EventRootRow{}, EventRootRow{260, {1, 2, 3}}});
         f.add<ProvenRootsRow>("ProvenRootsRow",
                               {ProvenRootsRow{}, ProvenRootsRow{260, {1, 2, 3}, {4, 5}}});
         auto withRecord           = two;
         withRecord.failedEvents   = std::vector<char>{0, 12, 0, 3, 0x44, 4};
         auto withCommits          = two;
         withCommits.deltaCommits  = std::vector{commit};
         auto bareWithBoth         = bare;
         bareWithBoth.failedEvents = std::vector<char>{};
         bareWithBoth.deltaCommits = std::vector{commit, unsignedCommit};
         f.add<Block>("Block", {Block{}, empty, two, bare, withRecord, withCommits, bareWithBoth});
         f.add<SignedBlock>("SignedBlock",
                            {SignedBlock{}, SignedBlock{two, {'\x5b', '\x5b'}, {}},
                             SignedBlock{bare, {'\x5b'}, std::vector<char>{'\x0a'}}});
      }
      // The node's records for a light client: one record without the
      // finality part (a fixed part of 29 bytes) and one with it (33).
      f.add<ProducerChangeFinality>(
          "ProducerChangeFinality",
          {ProducerChangeFinality{},
           ProducerChangeFinality{9, {{'\x08', '\x08'}, {'\x09'}}, {'\xdd', '\xdd', '\xdd'}}});
      f.add<ProducerChangeRecord>(
          "ProducerChangeRecord",
          {ProducerChangeRecord{},
           ProducerChangeRecord{.start        = 5,
                                .commit       = 6,
                                .end          = 7,
                                .startHeader  = {'\x05', '\x05', '\x05'},
                                .commitHeader = {'\x06', '\x06'},
                                .endHeader    = {'\x07'},
                                .proofKind    = ProducerChangeRecord::blockConfirm,
                                .proof        = {'\xcc', '\xcc', '\xcc', '\xcc'}},
           ProducerChangeRecord{
               .start        = 5,
               .commit       = 6,
               .end          = 7,
               .startHeader  = {'\x05', '\x05', '\x05'},
               .commitHeader = {'\x06', '\x06'},
               .endHeader    = {'\x07'},
               .proofKind    = ProducerChangeRecord::blockConfirm,
               .proof        = {'\xcc', '\xcc', '\xcc', '\xcc'},
               .finality     = ProducerChangeFinality{
                   9, {{'\x08', '\x08'}, {'\x09'}}, {'\xdd', '\xdd', '\xdd'}}}});
      {
         DeltaRevealRecord unproven{.reveal = 13, .through = 9};
         unproven.id[0]  = 0x99;
         unproven.id[31] = 0x09;
         auto byConfirm      = unproven;
         byConfirm.headers   = {{'\x0d', '\x0d', '\x0d'}, {'\x0e'}};
         byConfirm.proofKind = DeltaRevealRecord::blockConfirm;
         byConfirm.proof     = {'\xcc', '\xcc', '\xcc', '\xcc'};
         auto bySignature      = unproven;
         bySignature.headers   = {{'\x0d', '\x0d', '\x0d'}};
         bySignature.proofKind = DeltaRevealRecord::endSignature;
         bySignature.proof     = {'\x5b', '\x5b'};
         f.add<DeltaRevealRecord>("DeltaRevealRecord",
                                  {DeltaRevealRecord{}, unproven, byConfirm, bySignature});
      }
      f.add<ScheduledSnapshotRow>("ScheduledSnapshotRow",
                                  {ScheduledSnapshotRow{}, ScheduledSnapshotRow{77}});
      f.add<LogTruncateRow>("LogTruncateRow", {LogTruncateRow{}, LogTruncateRow{9}});
      f.add<IPV4Address>("IPV4Address", {IPV4Address{}, IPV4Address{{127, 0, 0, 1}}});
      f.add<IPV6Address>(
          "IPV6Address",
          {IPV6Address{}, IPV6Address{{0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1}, 3}});
      f.add<IPV4Endpoint>("IPV4Endpoint",
                          {IPV4Endpoint{}, IPV4Endpoint{IPV4Address{{10, 0, 0, 2}}, 8080}});
      f.add<IPV6Endpoint>(
          "IPV6Endpoint",
          {IPV6Endpoint{},
           IPV6Endpoint{IPV6Address{{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1}, 0}, 443}});
      f.add<LocalEndpoint>("LocalEndpoint", {LocalEndpoint{}, LocalEndpoint{"/tmp/psinode.sock"}});
      f.add<TLSInfo>("TLSInfo", {TLSInfo{}});
      f.add<ServiceMethod>("ServiceMethod",
                           {ServiceMethod{}, ServiceMethod{AccountNumber{"transact"},
                                                           MethodNumber{"startsession"}}});
      f.add<EnvRow>("EnvRow", {EnvRow{}, EnvRow{"PATH", "/usr/bin"}});
      f.add<HostConfigRow>("HostConfigRow", {HostConfigRow{}, HostConfigRow{"1.2.3", "{\"a\":1}"}});
      f.add<PendingShutdownRow>("PendingShutdownRow",
                                {PendingShutdownRow{}, PendingShutdownRow{"[\"restart\"]"}});
      f.add<PackageRef>("PackageRef", {PackageRef{}, PackageRef{"Tokens", "^1.0.0"}});
      f.add<PackageExport>("PackageExport",
                           {PackageExport{}, PackageExport{"tokens", AccountNumber{"tokens"}}});
      f.add<ConsoleTrace>("ConsoleTrace", {ConsoleTrace{}, ConsoleTrace{"hello\n"}});

      // Byte sequences: what Rust's `Hex<T>` wraps. `Bytes` is the member type
      // most C++ records use, a `std::vector<char>`; `Octets` holds
      // `unsigned char`, as `CodeByHashRow::code` does.
      const Checksum256 digest = {{0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a,
                                   0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5,
                                   0xf6, 0xf7, 0xf8, 0xf9, 0xfa, 0xfb, 0xfc, 0xfd, 0xfe, 0xff}};
      const std::vector<char> bytes = {'\x00', '\x01', '\x7f', '\x80', '\xff'};
      f.add<Checksum256>("Checksum256", {Checksum256{}, digest});
      f.add<std::vector<char>>("Bytes", {{}, bytes});
      f.add<std::vector<std::uint8_t>>("Octets", {{}, {0x00, 0x01, 0x7f, 0x80, 0xff}});

      // Core records that hold byte sequences.
      const Action action{AccountNumber{"alice"}, AccountNumber{"tokens"}, MethodNumber{"credit"},
                          bytes};
      // (a claim names its code by the 32 bytes of the code's hash)
      const Claim  claim{digest, bytes};
      // (a sample of the form: the bytes are no stream, and nothing here inflates them)
      const GenesisService genesisService{AccountNumber{"transact"}, 3, 1, 1, 9, bytes};
      const Producer       producer{AccountNumber{"prod1"}, claim};
      f.add<Action>("Action", {Action{}, action});
      f.add<GenesisService>("GenesisService", {GenesisService{}, genesisService});
      f.add<GenesisActionData>("GenesisActionData",
                               {GenesisActionData{}, GenesisActionData{"boot", {genesisService}},
                                GenesisActionData{"boot", {genesisService}, true},
                                GenesisActionData{"", {}, false}});
      f.add<Claim>("Claim", {Claim{}, claim});
      // A producer with a finality key beside its block key, and a
      // consensus that proves finality by one aggregated signature
      // (gofractally/psibase#2399). In these lines the finality claim has
      // the same hash and the same bytes as the block key's: what is
      // shown is the member's place.
      const Claim    finalityClaim{digest, bytes};
      const Producer finalityProducer{AccountNumber{"prod2"}, claim, finalityClaim};
      f.add<Producer>("Producer", {Producer{}, producer, finalityProducer});
      f.add<CftConsensus>("CftConsensus", {CftConsensus{}, CftConsensus{{producer, Producer{}}}});
      f.add<BftConsensus>("BftConsensus",
                          {BftConsensus{}, BftConsensus{{producer}},
                           BftConsensus{{producer, finalityProducer}}});
      f.add<Consensus>(
          "Consensus",
          {Consensus{}, Consensus{BftConsensus{{producer}}, {}, {}, {}},
           Consensus{BftConsensus{{finalityProducer}},
                     {BlockHeaderAuthAccount{AccountNumber{"verify-bls"}, digest, 1, 1}},
                     {},
                     digest}});
      f.add<BlockHeaderAuthAccount>(
          "BlockHeaderAuthAccount",
          {BlockHeaderAuthAccount{}, BlockHeaderAuthAccount{AccountNumber{"verify-k1"}, digest, 1, 1}});
      f.add<HttpRequest>(
          "HttpRequest",
          {HttpRequest{},
           HttpRequest{"psibase.localhost", "POST", "/graphql?x=1", "application/json",
                       {HttpHeader{"Accept", "*/*"}}, {'{', '}'}}});
      f.add<HttpReply>("HttpReply",
                       {HttpReply{}, HttpReply{HttpStatus::notFound, "text/html", {'n', 'o'},
                                               {HttpHeader{"Cache-Control", "no-store"}}}});
      f.add<CodeRow>("CodeRow", {CodeRow{}, CodeRow{AccountNumber{"transact"}, CodeRow::isPrivileged,
                                                    digest, 1, 1}});
      f.add<CodeByHashRow>("CodeByHashRow",
                           {CodeByHashRow{}, CodeByHashRow{digest, 1, 1, 9, {0x00, 0x61, 0x73, 0x6d}}});
      f.add<BlockDataRow>("BlockDataRow",
                          {BlockDataRow{}, BlockDataRow{digest, std::nullopt},
                           BlockDataRow{digest, bytes}});
      const snapshot::StateChecksum  stateChecksum{digest, Checksum256{}, {1, 2, 3}};
      const snapshot::StateSignature stateSignature{AccountNumber{"prod1"}, claim, bytes};
      const SnapshotStateItem        stateItem{stateChecksum, {stateSignature}};
      // What producers sign for a state (doc/consensus/state-deltas.md,
      // section 6a): the two roots alone, then with the delta of the
      // head, with the roots of the events databases, and with both
      snapshot::EventsRoots eventsRoots{};
      eventsRoots.events3[0] = 0xe3;
      StateDeltaRef headDelta{.size = 805};
      headDelta.id[0]            = 0xa9;
      auto checksumWithDelta     = stateChecksum;
      checksumWithDelta.headDelta = headDelta;
      auto checksumWithEvents    = stateChecksum;
      checksumWithEvents.eventsRoots = eventsRoots;
      auto checksumWithBoth      = checksumWithEvents;
      checksumWithBoth.headDelta = headDelta;
      f.add<snapshot::EventsRoots>("EventsRoots", {snapshot::EventsRoots{}, eventsRoots});
      f.add<snapshot::StateChecksum>("StateChecksum",
                                     {snapshot::StateChecksum{}, stateChecksum, checksumWithDelta,
                                      checksumWithEvents, checksumWithBoth});
      f.add<snapshot::StateSignature>("StateSignature",
                                      {snapshot::StateSignature{}, stateSignature});
      f.add<SnapshotStateItem>("SnapshotStateItem", {SnapshotStateItem{}, stateItem});
      f.add<SnapshotRow>("SnapshotRow",
                         {SnapshotRow{}, SnapshotRow{digest, stateItem, {stateItem, SnapshotStateItem{}}}});

      // Rows whose Rust declaration had fallen behind this one.
      f.add<ConfigRow>("ConfigRow", {ConfigRow{}, ConfigRow{1, 2, 3}, ConfigRow{1, 2, 3, 4, 5, 9, 17}, ConfigRow{1, 2, 3, 4, 5, {}, 17}});
      f.add<LogMessage>("LogMessage",
                        {LogMessage{}, LogMessage{.message  = "started",
                                                  .severity = LogMessage::Severity::warning,
                                                  .service  = AccountNumber{"transact"}}});
      f.add<NotifyRow>("NotifyRow", {NotifyRow{}, NotifyRow{NotifyType::acceptTransaction, {action}}});
      f.add<RunMode>("RunMode", {RunMode::verify, RunMode::speculative, RunMode::rpc,
                                 RunMode::callback});

      // Records of services that are implemented in Rust and mirrored in a C++
      // header.
      f.add<SystemService::Response>(
          "Response",
          {SystemService::Response{},
           SystemService::Response{
               7, AccountNumber{"alice"}, 0x0102030405060708, true,
               {SystemService::Backer{AccountNumber{"bob"}, 3},
                SystemService::Backer{AccountNumber{"carol"}, 0x0807060504030201}}}});

      // Enums that are their name in JSON, and the types that are one string
      // there (a PEM key, an address, an endpoint).
      using SystemService::NewAccountMode;
      using SystemService::AuthSig::SubjectPublicKeyInfo;
      f.add<DbId>("DbId", {DbId::service, DbId::writeOnly, DbId::native, DbId::blockLog,
                           DbId::blockProof, DbId::prevAuthServices, DbId::merkleRows,
                           DbId::merkleTree, DbId::events1,
                           DbId::events2, DbId::events3, DbId::subjective,
                           DbId::nativeSubjective, DbId::session, DbId::nativeSession,
                           DbId::temporary, DbId::blockConfirm, DbId::producerChange,
                           DbId::firstBlock, DbId::deltaReveal});
      f.add<NewAccountMode>("NewAccountMode", {NewAccountMode::keepExisting,
                                               NewAccountMode::matchExisting,
                                               NewAccountMode::requireNew});
      // A P-256 key: the DER header of such a key and 64 bytes for the point.
      SubjectPublicKeyInfo spki{{0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48,
                                 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
                                 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04}};
      for (unsigned char i = 1; i <= 64; ++i)
         spki.data.push_back(i);
      f.addWithoutKey<SubjectPublicKeyInfo>("SubjectPublicKeyInfo", {spki});
      const IPV6Address loopback6{{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1}, 0};
      f.addWithoutKey<IPAddress>("IPAddress", {IPAddress{IPV4Address{{127, 0, 0, 1}}},
                                               IPAddress{loopback6}, IPAddress{IPV6Address{}}});
      f.addWithoutKey<SocketEndpoint>(
          "SocketEndpoint",
          {SocketEndpoint{IPV4Endpoint{IPV4Address{{127, 0, 0, 1}}, 8080}},
           SocketEndpoint{IPV6Endpoint{loopback6, 8080}},
           SocketEndpoint{LocalEndpoint{"/run/psinode.sock"}}});

      // The schema of a service: the record itself (its bytes are the
      // argument of `packages::setSchema` and the installed row, its text
      // the schema files) for a service both languages declare.
      const ServiceSchema setcodeSchema = ServiceSchema::make<SystemService::SetCode>();
      f.addWithoutKey<ServiceSchema>("ServiceSchema", {ServiceSchema{}, setcodeSchema});

      // Transactions. The first is a genesis transaction (one action whose
      // arguments are the services to install); the second is a boot
      // transaction: `transact::startBoot` with the ids of the transactions
      // that follow, then calls of the services the boot sets up.
      const Tapos        tapos{TimePointSec{Seconds{1700000000}}, 0, 7, 0x89ab};
      const Transaction  genesis{Tapos{tapos.expiration, 0, 0, 0},
                                 {Action{AccountNumber{}, AccountNumber{}, MethodNumber{"boot"},
                                         psio::to_pssz(GenesisActionData{"", {genesisService}})}},
                                 {}};
      f.add<Tapos>("Tapos", {Tapos{}, tapos});
      f.addWithoutKey<Transaction>("Transaction", {Transaction{}, genesis});
      f.addWithoutKey<SignedTransaction>(
          "SignedTransaction",
          {SignedTransaction{psio::shared_pssz<Transaction>{Transaction{}}},
           SignedTransaction{psio::shared_pssz<Transaction>{genesis}},
           SignedTransaction{psio::shared_pssz<Transaction>{genesis},
                             {bytes, {}},
                             std::vector<std::vector<char>>{bytes}}});
      f.transaction("genesis", genesis);

      // Services: the interface (functions, parameter names and types,
      // results) and the arguments of sample calls.
      using SystemService::AuthDelegate;
      using SystemService::SetCode;
      const AccountNumber alice{"alice"}, bob{"bob"};
      f.builder.insert_interface<twins::SetCode>();
      f.builder.insert_interface<twins::AuthDelegate>();
      CALL(SetCode, "setcode", init);
      CALL(SetCode, "setcode", setCode, alice, 1, 1, 9, bytes);
      CALL(SetCode, "setcode", authCode, alice, digest, 1, 1);
      CALL(SetCode, "setcode", stageCode, alice, 7, 1, 1, 9, bytes);
      CALL(SetCode, "setcode", unstageCode, alice, 7);
      CALL(SetCode, "setcode", setCodeStaged, alice, 7, 1, 1, digest);
      CALL(SetCode, "setcode", setFlags, alice, CodeRow::isPrivileged);
      CALL(SetCode, "setcode", verifySeq);
      CALL(SetCode, "setcode", defaultVmVersion);
      CALL(SetCode, "setcode", setDefaultVmVersion, 1);
      // (checkAuthSys twice: a caller that names no sign-in packs the call
      // as it was before the argument, and one that names it packs it last)
      CALL(AuthDelegate, "auth-delg", checkAuthSys, 3, alice,
          ServiceMethod{AccountNumber{"tokens"}, MethodNumber{"credit"}}, std::vector{claim, Claim{}},
          std::optional<AccountNumber>{});
      CALL(AuthDelegate, "auth-delg", checkAuthSys, 3, alice,
          ServiceMethod{AccountNumber{"tokens"}, MethodNumber{"credit"}}, std::vector{claim, Claim{}},
          std::optional<AccountNumber>{bob});
      CALL(AuthDelegate, "auth-delg", canAuthUserSys, alice);
      CALL(AuthDelegate, "auth-delg", getDlgsSys, alice);
      CALL(AuthDelegate, "auth-delg", isAuthSys, alice, std::vector{alice, bob},
                                       std::optional{ServiceMethod{
                                           AccountNumber{"accounts"}, MethodNumber{"setAuthServ"}}});
      CALL(AuthDelegate, "auth-delg", isRejectSys, alice,
                                         std::vector<AccountNumber>{});
      CALL(AuthDelegate, "auth-delg", setOwner, bob);
      CALL(AuthDelegate, "auth-delg", newAccount, alice, bob,
                                        NewAccountMode::requireNew);
      CALL(AuthDelegate, "auth-delg", getOwner, alice);
      CALL(AuthDelegate, "auth-delg", checkOwner, alice);
      CALL(AuthDelegate, "auth-delg", actAs, alice,
           std::vector{Action{alice, AccountNumber{"tokens"}, MethodNumber{"credit"}, bytes}});
      CALL(AuthDelegate, "auth-delg", mayAct, alice, bob);
      CALL(AuthDelegate, "auth-delg", ownedBy, bob, alice, 64);

      // What a boot packs, for services implemented in C++ ...
      using LocalService::XPeers;
      using LocalService::XProxy;
      using SystemService::Accounts;
      using SystemService::AuthAny;
      using SystemService::HttpServer;
      using SystemService::Producers;
      using SystemService::Sites;
      using SystemService::Transact;
      using UserService::Nft;
      using UserService::Packages;
      using UserService::Tokens;
      using UserService::TokensAddress;
      using AuthSigService = SystemService::AuthSig::AuthSig;
      const UserService::PackageMeta meta{"Tokens",
                                          "1.0.0",
                                          "network",
                                          "Token service",
                                          {PackageRef{"Nft", "^1.0.0"}},
                                          {AccountNumber{"tokens"}, AccountNumber{"r-tokens"}},
                                          {AccountNumber{"tokens"}},
                                          {PackageExport{"tokens", AccountNumber{"tokens"}}}};
      CALL(Transact, "transact", startBoot, std::vector<Checksum256>{digest, Checksum256{}});
      // (checkFirstAuth and execTrx three times each, for the transaction
      // `genesis` and its id: a caller that names no gateway packs the call
      // as it was before the argument; a gateway that names nobody is not
      // no gateway; and a gateway with bob's sign-in)
      using SystemService::Gateway;
      const psio::shared_pssz<Transaction> genesisPacked{genesis};
      const Checksum256 genesisId = psibase::sha256(genesisPacked.data(), genesisPacked.size());
      const std::optional<Gateway> told[] = {std::nullopt, Gateway{}, Gateway{bob}};
      for (const auto& gateway : told)
         CALL(Transact, "transact", checkFirstAuth, genesisId, genesis, gateway);
      for (const auto& gateway : told)
         CALL(Transact, "transact", execTrx, genesisPacked, true, gateway);
      CALL(Accounts, "accounts", newAccount, alice, AccountNumber{"auth-sig"},
           NewAccountMode::requireNew);
      CALL(Accounts, "accounts", signOut);
      // (auth-any: an account made with its host data, by its number and by
      // its spelling, and host data set by an account that is there)
      CALL(AuthAny, "auth-any", newAccount, AccountNumber{"hostedone"}, bytes);
      CALL(AuthAny, "auth-any", newNamed, std::string{"abcdefghijklmnopqrstuvwx"}, bytes);
      CALL(AuthAny, "auth-any", setHost, bytes);
      CALL(AuthSigService, "auth-sig", newAccount, alice,
           SystemService::AuthSig::KeySpec{spki, 7, AccountNumber{"verify-r1"}},
           SystemService::AuthSig::KeySpec::of(spki),
           std::optional<AccountNumber>{AccountNumber{"bob"}});
      // (The handle of a package file: a content id of a raw leaf.)
      UserService::PackageHandle packageHandle{1, 0x55, 0x12, 32};
      std::ranges::copy(digest, packageHandle.begin() + 4);
      CALL(Packages, "packages", postinstall, meta, packageHandle, bytes);
      CALL(Packages, "packages", setSchema, setcodeSchema);
      CALL(Sites, "sites", storeSys, "/index.html", "text/html", std::optional<std::string>{"gzip"},
           bytes);
      CALL(Sites, "sites", storeSys, "/app.js", "text/javascript", std::optional<std::string>{},
           std::vector<char>{});
      CALL(Producers, "producers", setProducers, std::vector{producer});
      CALL(HttpServer, "http", registerServer, AccountNumber{"r-tokens"});
      // ... and for services implemented in Rust, through their C++ headers.
      // `transfer` holds two addresses (fixed, 25 bytes each: two accounts,
      // a kind and a 64-bit tag), a memo (a bounded string), bytes and two
      // named bytes; `setOrder` and `setOffer` end in an optional named
      // byte; `createNamed` in a token's name (8 bytes); `setIcon` in a
      // content id's 36 bytes; `nft.mint` ends in a bounded optional.
      const auto escrow = TokensAddress::held(alice, bob, Tokens::Kind::firstFree);
      CALL(Tokens, "tokens", transfer, 1, TokensAddress::own(alice), TokensAddress::own(bob),
           quantity(5), Memo{"thanks"}, std::vector<std::uint8_t>{}, Tokens::TransferFlags{},
           Tokens::Terms{});
      CALL(Tokens, "tokens", transfer, 1, escrow,
           TokensAddress::tagged(bob, bob, Tokens::Kind::waiting,
                                 Tokens::Tag{0x0123'4567'89ab'cdefull}),
           quantity(5), Memo{}, std::vector<std::uint8_t>{1, 2, 3},
           Tokens::TransferFlags::prove | Tokens::TransferFlags::wait,
           Tokens::Terms::beneficiaryWithdraws | Tokens::Terms::allOrNothing);
      CALL(Tokens, "tokens", setOrder, 1, escrow, true, std::optional<Tokens::Terms>{});
      CALL(Tokens, "tokens", setOrder, 1, escrow, false,
           std::optional{Tokens::Terms::trusteeWithdraws | Tokens::Terms::beneficiaryWithdraws});
      CALL(Tokens, "tokens", setOffer, 1, Tokens::Kind::own(1), std::optional<Tokens::Terms>{});
      CALL(Tokens, "tokens", setOffer, 1, Tokens::Kind::firstFree,
           std::optional{Tokens::Terms::trusteeWithdraws | Tokens::Terms::keepZero});
      CALL(Tokens, "tokens", setHistory, 1, true);
      CALL(Tokens, "tokens", cleanLog, 64);
      CALL(Tokens, "tokens", setTokenConf, 1,
           Tokens::TokenSettings::unrecallable | Tokens::TokenSettings::uncancellable);
      CALL(Tokens, "tokens", allowHolder, 1, alice);
      CALL(Tokens, "tokens", denyHolder, 1, bob);
      CALL(Tokens, "tokens", forgetHolder, 1, alice);
      CALL(Tokens, "tokens", setIcon, 1, packageHandle);
      // The display data: `describe` holds three strings after a number;
      // `nameKind` a byte and a string; `setHalves` three numbers;
      // `setMark` a content id's 36 bytes.
      CALL(Tokens, "tokens", describe, 1, std::string{"Bond due 13 December 2027"},
           std::string{"Pays one psi at the full moon it is named for"},
           std::string{"2027 \xc2\xb7 12 \xc2\xb7 13"});
      CALL(Tokens, "tokens", describe, 1, std::string{}, std::string{}, std::string{});
      CALL(Tokens, "tokens", setMark, packageHandle);
      CALL(Tokens, "tokens", nameKind, std::uint8_t{16}, std::string{"Trading balance"});
      CALL(Tokens, "tokens", setHalves, 7, 1, 3);
      CALL(Tokens, "tokens", createNamed, UserService::Precision{4}, quantity(1'0000),
           Tokens::TokenSettings::issuerSeesAll,
           Tokens::Proxies::transfer | Tokens::Proxies::accept,
           *psibase::TokenName::fromExact("usd-savings"));
      CALL(Nft, "nft", mint, std::optional<UserService::NID>{});
      CALL(Nft, "nft", mint, std::optional<UserService::NID>{7});
      // The two callbacks whose argument list declares a cap.
      const HttpReply notFound{HttpStatus::notFound, "text/html", {'n', 'o'}, {}};
      CALL(XProxy, "x-proxy", onError, 7, std::optional<HttpReply>{});
      CALL(XProxy, "x-proxy", onError, 7, std::optional<HttpReply>{notFound});
      CALL(XPeers, "x-peers", errP2P, 7, std::optional<HttpReply>{});
      CALL(XPeers, "x-peers", errP2P, 7, std::optional<HttpReply>{notFound});

      // The boot transaction that follows a genesis transaction.
      {
         auto action = [](AccountNumber sender, AccountNumber service, std::string_view method,
                          std::vector<char> arguments)
         { return Action{sender, service, MethodNumber{method}, std::move(arguments)}; };
         const AccountNumber transact{"transact"}, producers{"producers"}, accounts{"accounts"};
         f.transaction(
             "boot",
             Transaction{
                 tapos,
                 {action(transact, transact, "startBoot",
                         psio::method_args_to_pssz<
                             Transact, *psio::reflect<Transact>::index_of_method("startBoot")>(
                             std::vector<Checksum256>{digest})),
                  action(producers, producers, "setProducers",
                         psio::method_args_to_pssz<
                             Producers, *psio::reflect<Producers>::index_of_method("setProducers")>(
                             std::vector{producer})),
                  action(accounts, accounts, "newAccount",
                         psio::method_args_to_pssz<
                             Accounts, *psio::reflect<Accounts>::index_of_method("newAccount")>(
                             alice, AccountNumber{"auth-any"}, NewAccountMode::requireNew))},
                 {claim}});
      }

      // Every service that has a Rust view: its methods and their parameter
      // names. The first group is implemented in C++ (C++ is the authority
      // and the Rust view mirrors it); the second is implemented in Rust and
      // mirrored by a C++ header (the Rust view is checked against the
      // header, which was renamed to the Rust service's names). Not here:
      // brotli-svc, whose C++ header is not on this target's include path.
      f.interfaceNames<SystemService::Accounts>("accounts");
      f.interfaceNames<SystemService::AuthAny>("auth-any");
      f.interfaceNames<SystemService::AuthDelegate>("auth-delg");
      f.interfaceNames<SystemService::AuthNone>("auth-none");
      f.interfaceNames<SystemService::AuthSig::AuthSig>("auth-sig");
      f.interfaceNames<SystemService::CpuLimit>("cpu-limit");
      f.interfaceNames<SystemService::Db>("db");
      f.interfaceNames<UserService::DynLd>("dyn-ld");
      f.interfaceNames<SystemService::HttpServer>("http");
      f.interfaceNames<UserService::Packages>("packages");
      f.interfaceNames<SystemService::Producers>("producers");
      f.interfaceNames<SystemService::SetCode>("setcode");
      f.interfaceNames<SystemService::Sites>("sites");
      f.interfaceNames<SystemService::Transact>("transact");
      f.interfaceNames<SystemService::VerifyBls>("verify-bls");
      f.interfaceNames<SystemService::VerifyBr1>("verify-br1");
      f.interfaceNames<SystemService::VerifyK1>("verify-k1");
      f.interfaceNames<SystemService::VerifyR1>("verify-r1");
      f.interfaceNames<LocalService::XAdmin>("x-admin");
      f.interfaceNames<LocalService::XDb>("x-db");
      f.interfaceNames<LocalService::XHttp>("x-http");
      f.interfaceNames<LocalService::XKeys>("x-keys");
      f.interfaceNames<LocalService::XPackages>("x-packages");
      f.interfaceNames<LocalService::XSites>("x-sites");

      f.interfaceNames<UserService::Nft>("nft");
      f.interfaceNames<SystemService::StagedTxService>("staged-tx");
      f.interfaceNames<UserService::Tokens>("tokens");

      return std::move(f).text();
   }
}  // namespace

// A DECIMAL THROUGH `psibase_types()`: the text the type itself writes.
//
// THE FAULT this keeps out: with no handler for the id `Decimal`, a decimal
// read by its schema (the node's text door does that for every compiled
// answer it writes as JSON for a page or a script) was written as the record
// under it, {"quantity":{"value":15},"precision":1}, where typed code and
// every reader have its decimal number, "1.5".
//
// The handler is written over the wire (common/src/schema.cpp: the type is
// the Tokens package's, which the common library does not include), so it is
// held here to the type's own bytes and text, for every decimal of the
// fixture. The Rust test psio_twins holds `psibase::schema_handlers()` to
// the same lines of the fixture.
TEST_CASE("A Decimal through psibase_types() is the text the type writes", "[twins]")
{
   using UserService::Decimal;
   namespace st = psio::schema_types;
   namespace ir = psio::pssz_ir;
   static_assert(psio::schema_custom_id<Decimal>() == "Decimal");

   const auto        schema = psio::SchemaBuilder{}.insert<Decimal>("Decimal").build();
   const st::AnyType root{st::Type{"Decimal"}};
   const auto        handlers = psibase::psibase_types();
   auto written = [&](auto format, std::span<const char> from, std::string& text)
   { return ir::pssz_to_json(schema, root, format, from, text, nullptr, &handlers); };
   auto read = [&](auto format, std::string_view text, std::vector<char>& out)
   {
      return ir::json_to_pssz(schema, root, format, std::span<const char>{text}, out, nullptr,
                              psio::json_parser::automatic, &handlers);
   };

   for (const Decimal& value : decimals())
   {
      const std::string typed = psio::to_ijson(value);
      INFO(typed);
      // Its decimal number in a string, and never the record.
      CHECK(typed == "\"" + value.str() + "\"");
      const std::vector<char> bytes = psio::to_pssz(value);
      for (bool interoperable : {true, false})
      {
         std::string text;
         REQUIRE((interoperable ? written(psio::ijson{}, bytes, text)
                                : written(psio::json{}, bytes, text))
                     .ok());
         CHECK(text == typed);
         std::vector<char> packed;
         REQUIRE((interoperable ? read(psio::ijson{}, typed, packed)
                                : read(psio::json{}, typed, packed))
                     .ok());
         CHECK(packed == bytes);
      }
   }

   // The two that a planted fault in the handler's padding shows on, with
   // their bytes: the record's header and its two members (where the
   // quantity is, then the places), then the quantity's own header and its
   // number.
   {
      const std::vector<char> small = psio::to_pssz(decimals()[5]);
      CHECK(hex(small) == "020204080500000000000000");
      std::string text;
      REQUIRE(written(psio::ijson{}, small, text).ok());
      CHECK(text == R"("0.0005")");
      text.clear();
      REQUIRE(written(psio::ijson{}, psio::to_pssz(decimals()[6]), text).ok());
      CHECK(text == R"("12.5000")");
   }

   // Every spelling `Decimal::parse` reads is read here, to the same bytes:
   // a missing whole part, a trailing point, leading zeros. The digits after
   // the point are the precision.
   {
      const std::pair<std::string_view, std::string_view> spelled[] = {
          {".5", "0.5"}, {"5.", "5"}, {"007", "7"}, {"01.50", "1.50"}, {"12.5", "12.5"}};
      for (const auto& [text, canonical] : spelled)
      {
         INFO(text);
         const auto value = Decimal::parse(text);
         REQUIRE(value);
         CHECK(value->str() == canonical);
         std::vector<char> packed;
         REQUIRE(read(psio::ijson{}, "\"" + std::string{text} + "\"", packed).ok());
         CHECK(packed == psio::to_pssz(*value));
      }
   }

   // What is no decimal number is no value: by the schema as for the type.
   // An empty text, a point alone, two points, a sign, a space, an exponent,
   // hex, a letter, a ninth place, one more than a quantity holds (at no
   // places and at eight), the record under the id, and a bare number.
   {
      const std::vector<std::string> bad = {
          R"("")",      R"(".")",       R"("1.2.3")",      R"("+1")",   R"("-1")",
          R"(" 1")",    R"("1 ")",      R"("1e3")",        R"("0x10")", R"("1a")",
          R"("0.123456789")",           R"("18446744073709551616")",
          R"("184467440737.09551616")", R"({"quantity":{"value":15},"precision":1})",
          "15"};
      for (const auto& text : bad)
      {
         INFO(text);
         std::vector<char> out;
         CHECK_FALSE(read(psio::ijson{}, text, out).ok());
         out.clear();
         CHECK_FALSE(read(psio::json{}, text, out).ok());
      }
   }

   // More places than 8 are no decimal: the bytes are refused, in the words
   // of the invariant of `Precision`, which Rust has too.
   {
      auto nine = psio::to_pssz(decimals()[1]);
      REQUIRE(hex(nine) == "020201080f00000000000000");
      nine[2] = 9;
      std::string text;
      const auto  status = written(psio::ijson{}, nine, text);
      REQUIRE_FALSE(status.ok());
      CHECK(std::string{status.error().what} == "Value 9 outside allowed Precision range: 0 to 8");
      CHECK_FALSE(psio::validate<Decimal>(psio::pssz{}, std::span<const char>{nine}).ok());
   }
}

namespace twins_test
{
   // A service with an amount among the members of an event.
   struct Shop
   {
      static constexpr auto service = psibase::AccountNumber{"shop"};

      void init() {}

      struct Events
      {
         struct History
         {
            void sold(psibase::AccountNumber buyer, UserService::Decimal price) {}
         };
      };
   };
   PSIO_REFLECT(Shop, method(init))
   PSIBASE_REFLECT_HISTORY_EVENTS(Shop, method(sold, buyer, price))
}  // namespace twins_test

// AN AMOUNT AMONG AN EVENT'S MEMBERS is its decimal number too, wherever an
// event is read by its schema with `psibase_types()`: the Events service
// (packages/user/Events/src/types.cpp takes its table from here) and traces.
// One spelling of a decimal for every reader of the table.
//
// The bytes and the text are the ones of the Rust test
// `a_decimal_among_an_events_members_is_its_decimal_number`
// (rust/psibase/tests/service_schema.rs), which reads them through
// `psibase::schema_handlers()`.
TEST_CASE("A Decimal among an event's members is its decimal number through psibase_types()",
          "[twins]")
{
   using twins_test::Shop;
   using UserService::Decimal;
   using UserService::Precision;
   using UserService::Quantity;
   namespace ir = psio::pssz_ir;

   const auto  schema   = psibase::ServiceSchema::make<Shop>();
   const auto  handlers = psibase::psibase_types();
   const auto& sold     = schema.history.at("sold").type;
   const std::vector<char> bytes = psio::method_args_to_pssz<Shop::Events::History, 0>(
       psibase::AccountNumber{"alice"},
       Decimal{Quantity{std::uint64_t{12'5000}}, Precision{std::uint8_t{4}}});
   // The record's header and where its price is, the buyer, then the decimal.
   CHECK(hex(bytes) == "0900000000008f1709090202040848e8010000000000");

   const std::string expected = R"({"buyer":"alice","price":"12.5000"})";
   for (bool interoperable : {true, false})
   {
      std::string text;
      REQUIRE((interoperable ? ir::pssz_to_json(schema.types, sold, psio::ijson{},
                                                std::span<const char>{bytes}, text, nullptr,
                                                &handlers)
                             : ir::pssz_to_json(schema.types, sold, psio::json{},
                                                std::span<const char>{bytes}, text, nullptr,
                                                &handlers))
                  .ok());
      CHECK(text == expected);
      std::vector<char> packed;
      REQUIRE((interoperable
                   ? ir::json_to_pssz(schema.types, sold, psio::ijson{},
                                      std::span<const char>{expected}, packed, nullptr,
                                      psio::json_parser::automatic, &handlers)
                   : ir::json_to_pssz(schema.types, sold, psio::json{},
                                      std::span<const char>{expected}, packed, nullptr,
                                      psio::json_parser::automatic, &handlers))
                  .ok());
      CHECK(packed == bytes);
   }
}

TEST_CASE("The fixture of the types Rust also declares is current", "[twins]")
{
   const std::string path     = PSIBASE_RUST_TWINS_FIXTURE;
   const std::string expected = build();
   if (std::getenv("PSIBASE_WRITE_RUST_TWINS"))
   {
      std::ofstream{path, std::ios::binary} << expected;
   }
   std::ifstream     in{path, std::ios::binary};
   std::stringstream committed;
   committed << in.rdbuf();
   // Not CHECK(a == b): on a mismatch Catch would print both files.
   const bool current = committed.str() == expected;
   INFO(
       "rust-twins.json is not what the C++ declarations give; run this test with "
       "PSIBASE_WRITE_RUST_TWINS=1 and run the Rust test psio_twins");
   CHECK(current);
}
