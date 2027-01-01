// The auth-sig query service (`auth-sig+1`) answers pql in front of its
// GraphQL text (`psibase::servePql` with the root `serveGraphQL` has), and
// every key it hands out carries `checker`: the hash of the code that
// checks the key's signatures, 32 bytes (gofractally/psibase#3275;
// doc/consensus/claims-build.md, 3.3 and H.2). The member that was there,
// `verifier` (an account's name), is gone.
//
// THE ROWS ARE WRITTEN HERE AS THE RUST BUILD OF `auth-sig` STORES THEM
// (`stored`, below, declared from ../../service-rs/src/lib.rs and
// rust/psibase/src/services/auth_sig.rs), straight into the service's
// table: the query service must read what that build writes, whichever
// build of `auth-sig` the test chain runs.
//
// TWO FILES ARE HELD TO WHAT THE RUNNING SERVICE ANSWERS, so that every
// reader is held to one file and not to its own reading:
//   ../vectors/record-pql.json   the packed request and answer of each case,
//                                of each page of a recovery partner's two
//                                lists, and of each list as it is refused
//                                to anybody but the partner
//   ../../schema.bin             the schema a page's queries are prepared
//                                against at build time
// A run with PSIO_WRITE_FIXTURES=1 in its environment writes from the
// service and FAILS (a run that writes compares nothing); every other run
// compares and writes nothing. Nobody computes these bytes by hand.
//
// WRITE CASE BY CASE. A case that writes ends in FAIL, and a FAIL ends the
// whole run here, not its case alone (a wasm test is built without
// exceptions, so nothing leaves a case half way and goes on to the next).
// One run of the whole test with the variable therefore writes the part of
// ONE case and stops. Name each of the five cases that write alone, one
// after another, with the variable: the schema file's, and the four that
// each write their part of record-pql.json (its cases, a partner's lists,
// an account's requests by id, its record with the requests' ids). Then
// run the whole test without the variable: that run is the judge.
//
// Each case names the fault it fails for.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/schema.hpp>
#include <psibase/testerApi.hpp>
#include <psio/graphql/pql_client.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/RAuthSig.hpp>

#include <algorithm>
#include <cstdlib>
#include <initializer_list>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

#include <fcntl.h>
#include <unistd.h>

using namespace SystemService;
using namespace psibase;
using AuthSig::AccountState;
using AuthSig::ChangeKind;
using AuthSig::RAuthSig;
using AuthSig::SubjectPublicKeyInfo;
using AuthService = AuthSig::AuthSig;

#ifndef AUTHSIG_TEST_DIR
#error "AUTHSIG_TEST_DIR: the directory of this test's CMakeLists.txt, in the source tree"
#endif

namespace stored
{
   // A key as the Rust build stores it: the 32 bytes of the hash of what
   // checks its signatures, the key, the sequence value.
   struct AuthKey
   {
      Checksum256          verifier = {};
      SubjectPublicKeyInfo key;
      std::uint64_t        seq = 0;
   };
   PSIO_REFLECT(AuthKey, verifier, key, seq)

   struct PriorOwnerKey
   {
      Checksum256          verifier = {};
      SubjectPublicKeyInfo key;
      std::uint64_t        seq = 0;
      TimePointSec         expires;
      bool                 paused = false;
   };
   PSIO_REFLECT(PriorOwnerKey, verifier, key, seq, expires, paused)

   struct PendingChange
   {
      ChangeKind                   kind = ChangeKind::ownerKeys;
      std::optional<AuthKey>       owner;
      std::optional<AuthKey>       active;
      std::optional<AccountNumber> partner;
      std::optional<std::uint32_t> pauseSeconds;
      std::optional<std::uint32_t> freezeSeconds;
      TimePointSec                 requested;
   };
   PSIO_REFLECT(PendingChange, kind, owner, active, partner, pauseSeconds, freezeSeconds, requested)

   struct AuthRecord
   {
      AccountNumber                account;
      AuthKey                      owner;
      AuthKey                      active;
      std::optional<AccountNumber> partner;
      std::uint32_t                pauseSeconds  = 0;
      std::uint32_t                freezeSeconds = 0;
      AccountState                 state         = AccountState::normal;
      std::optional<TimePointSec>  stateSince;
      std::optional<TimePointSec>  stateUntil;
      std::optional<PendingChange> pending;
      std::vector<PriorOwnerKey>   priorOwners;
      std::uint32_t                nextRequestId = 1;
   };
   PSIO_REFLECT(AuthRecord,
                account,
                owner,
                active,
                partner,
                pauseSeconds,
                freezeSeconds,
                state,
                stateSince,
                stateUntil,
                pending,
                priorOwners,
                nextRequestId)

   // A set of new keys proposed for a frozen account, as the Rust build
   // stores it (`RecoveryRequest` there): the second table of `auth-sig`.
   struct RecoveryRequest
   {
      AccountNumber account;
      std::uint32_t id = 0;
      AuthKey       owner;
      AuthKey       active;
      AuthKey       signedBy;
      TimePointSec  time;
   };
   PSIO_REFLECT(RecoveryRequest, account, id, owner, active, signedBy, time)
}  // namespace stored

namespace
{
   namespace pql = psio::graphql::pql;

   // ---- the vector file -------------------------------------------------

   // A key in plain members: `checker` is the hash (64 hex digits), `key`
   // the DER SubjectPublicKeyInfo (hex).
   struct FileKey
   {
      std::string   checker;
      std::string   key;
      std::uint64_t seq = 0;
   };
   PSIO_REFLECT(FileKey, checker, key, seq)
   struct FilePrior
   {
      std::string   checker;
      std::string   key;
      std::uint64_t seq = 0;
      TimePointSec  expires;
      bool          paused = false;
   };
   PSIO_REFLECT(FilePrior, checker, key, seq, expires, paused)
   struct FilePending
   {
      ChangeKind                   kind = ChangeKind::ownerKeys;
      std::optional<FileKey>       owner;
      std::optional<FileKey>       active;
      std::optional<AccountNumber> partner;
      std::optional<std::uint32_t> pauseSeconds;
      std::optional<std::uint32_t> freezeSeconds;
      TimePointSec                 requested;
   };
   PSIO_REFLECT(FilePending, kind, owner, active, partner, pauseSeconds, freezeSeconds, requested)
   struct FileRecord
   {
      AccountNumber                account;
      FileKey                      owner;
      FileKey                      active;
      std::optional<AccountNumber> partner;
      std::uint32_t                pauseSeconds  = 0;
      std::uint32_t                freezeSeconds = 0;
      AccountState                 state         = AccountState::normal;
      std::optional<TimePointSec>  stateSince;
      std::optional<TimePointSec>  stateUntil;
      std::optional<FilePending>   pending;
      std::vector<FilePrior>       priorOwners;
      std::uint32_t                nextRequestId = 1;
   };
   PSIO_REFLECT(FileRecord,
                account,
                owner,
                active,
                partner,
                pauseSeconds,
                freezeSeconds,
                state,
                stateSince,
                stateUntil,
                pending,
                priorOwners,
                nextRequestId)
   // The second pair of a case: the selection a reader of an account's keys
   // asks. `query` is the text of `QUERY` in rust/psibase/src/checkers.rs,
   // copied by hand. It names no account: the account is its variable
   // `$name`, which the request gives as the account's number.
   struct FileNarrow
   {
      std::string query;
      // As `request` and `answer` of the case: hex, written by a run with
      // PSIO_WRITE_FIXTURES=1, never by hand.
      std::optional<std::string> request;
      std::optional<std::string> answer;
   };
   PSIO_REFLECT(FileNarrow, query, request, answer)
   // The third pair of a case: the selection of the case's own `query`,
   // member for member and in its order, as a reader prepares it once and
   // asks it for any account. `query` is written by hand and names no
   // account: the account is its variable `$name`, which the request gives
   // as the account's number.
   struct FilePrepared
   {
      std::string query;
      // As `request` and `answer` of the case: hex, written by a run with
      // PSIO_WRITE_FIXTURES=1, never by hand.
      std::optional<std::string> request;
      std::optional<std::string> answer;
   };
   PSIO_REFLECT(FilePrepared, query, request, answer)
   struct FileCase
   {
      std::string name;
      // The account the query asks for
      AccountNumber account;
      std::string   query;
      // What is stored for the account; nothing: it has no record
      std::optional<FileRecord> record;
      // The compiled query as it is POSTed to `/pql`, and the answer: hex.
      // Written by a run with PSIO_WRITE_FIXTURES=1, never by hand.
      std::optional<std::string> request;
      std::optional<std::string> answer;
      // Nothing: the case has no second pair yet, and the test fails for it
      std::optional<FileNarrow> narrow;
      // Nothing: the case has no third pair yet, and the test fails for it
      std::optional<FilePrepared> prepared;
   };
   PSIO_REFLECT(FileCase, name, account, query, record, request, answer, narrow, prepared)

   // ---- the recovery partner's part of the file (`recovery`) -------------

   // A set of new keys stored for a frozen account, in plain members
   struct FileRecovery
   {
      std::uint32_t id = 0;
      FileKey       owner;
      FileKey       active;
      // The owner key, current or replaced, that signed the request
      FileKey      signedBy;
      TimePointSec time;
   };
   PSIO_REFLECT(FileRecovery, id, owner, active, signedBy, time)
   // An account of this part: its record, and what the table of recovery
   // requests holds for it, in the order of the ids
   struct FileHeld
   {
      FileRecord                record;
      std::vector<FileRecovery> recoveryRequests;
   };
   PSIO_REFLECT(FileHeld, record, recoveryRequests)
   // One page of a list: what is POSTed to `/pql` and the whole answer, hex
   struct FilePage
   {
      std::string request;
      std::string answer;
   };
   PSIO_REFLECT(FilePage, request, answer)
   // One whole read of a list, page after page
   struct FileListCase
   {
      std::string name;
      // Whose list it is, and whose session asks
      AccountNumber partner;
      // How many accounts a page is asked for
      std::uint32_t first = 0;
      // What the pages list, in their order
      std::vector<AccountNumber> accounts;
      // Written by a run with PSIO_WRITE_FIXTURES=1, never by hand.
      // Nothing: the case has not been run yet, and the test fails for it
      std::optional<std::vector<FilePage>> pages;
   };
   PSIO_REFLECT(FileListCase, name, partner, first, accounts, pages)
   // What an answer says of a field it did not answer, in plain members
   struct FileFailed
   {
      // Where the field is, in the answer's keys
      std::string at;
      // The service's own words
      std::string message;
   };
   PSIO_REFLECT(FileFailed, at, message)
   // A list asked by anybody but the partner: its first page, refused
   struct FileRefused
   {
      std::string name;
      // Whose list is asked, and for how many accounts
      AccountNumber partner;
      std::uint32_t first = 0;
      // Whose session asks. Nothing: nobody's (the request has no session)
      std::optional<AccountNumber> asker;
      // What the answer says, written by hand
      FileFailed failed;
      // Hex: what is POSTed to `/pql` and the whole answer. Written by a
      // run with PSIO_WRITE_FIXTURES=1. Nothing: the case has not been run
      // yet, and the test fails for it
      std::optional<std::string> request;
      std::optional<std::string> answer;
   };
   PSIO_REFLECT(FileRefused, name, partner, first, asker, failed, request, answer)
   struct FileList
   {
      // The field of the query root: accountsByPartner or requestsForPartner
      std::string field;
      // Its text, written by hand. It names no partner: the partner, the
      // size of a page and the place a page starts after are its variables
      // `$partner`, `$first` and `$after`.
      std::string               query;
      std::vector<FileListCase> cases;
      // The same question, asked by anybody but the partner
      std::vector<FileRefused> refused;
   };
   PSIO_REFLECT(FileList, field, query, cases, refused)
   // One case of a query that asks an account's recovery requests by their
   // ids: alone (`requests`), or after its whole record
   // (`recordWithRequests`)
   struct FileIdsCase
   {
      std::string   name;
      AccountNumber account;
      // The ids stored for the account, in their order. Nothing: the
      // account has no record
      std::optional<std::vector<std::uint32_t>> ids;
      // As `request` and `answer` of a case of `cases`: hex, written by a
      // run with PSIO_WRITE_FIXTURES=1, never by hand.
      std::optional<std::string> request;
      std::optional<std::string> answer;
   };
   PSIO_REFLECT(FileIdsCase, name, account, ids, request, answer)
   struct FileIds
   {
      // Written by hand. It names no account: the account is its variable
      // `$name`.
      std::string              query;
      std::vector<FileIdsCase> cases;
   };
   PSIO_REFLECT(FileIds, query, cases)
   struct FilePartnerPart
   {
      std::vector<std::string> rule;
      std::vector<FileHeld>    records;
      // Nothing: the part has no such query, and its test fails for it
      std::optional<FileIds> requests;
      // The whole record and, after it, the ids. Nothing: as `requests`
      std::optional<FileIds> recordWithRequests;
      std::vector<FileList>  lists;
   };
   PSIO_REFLECT(FilePartnerPart, rule, records, requests, recordWithRequests, lists)

   struct File
   {
      std::string              about;
      std::vector<std::string> rule;
      std::vector<FileCase>    cases;
      // Nothing: the file has no such part, and the test of the lists
      // fails for it
      std::optional<FilePartnerPart> recovery;
   };
   PSIO_REFLECT(File, about, rule, cases, recovery)

   const std::string vectorPath = std::string{AUTHSIG_TEST_DIR} + "/vectors/record-pql.json";
   const std::string schemaPath = std::string{AUTHSIG_TEST_DIR} + "/../schema.bin";

   bool writing()
   {
      const char* asked = std::getenv("PSIO_WRITE_FIXTURES");
      return asked && std::string_view{asked} == "1";
   }

   std::optional<std::vector<char>> readFile(const std::string& path)
   {
      int fd = ::open(path.c_str(), O_RDONLY);
      if (fd < 0)
         return std::nullopt;
      std::vector<char> out;
      char              buffer[4096];
      for (;;)
      {
         auto count = ::read(fd, buffer, sizeof(buffer));
         REQUIRE(count >= 0);
         if (count == 0)
            break;
         out.insert(out.end(), buffer, buffer + count);
      }
      ::close(fd);
      return out;
   }

   void writeFile(const std::string& path, std::span<const char> bytes)
   {
      int fd = ::open(path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0644);
      INFO("cannot write " << path);
      REQUIRE(fd >= 0);
      while (!bytes.empty())
      {
         auto count = ::write(fd, bytes.data(), bytes.size());
         REQUIRE(count > 0);
         bytes = bytes.subspan(static_cast<std::size_t>(count));
      }
      ::close(fd);
   }

   // ---- bytes -----------------------------------------------------------

   std::string hex(std::span<const char> bytes, bool upper = false)
   {
      const char* digits = upper ? "0123456789ABCDEF" : "0123456789abcdef";
      std::string out;
      for (auto c : bytes)
      {
         auto byte = static_cast<unsigned char>(c);
         out.push_back(digits[byte >> 4]);
         out.push_back(digits[byte & 0xf]);
      }
      return out;
   }

   std::vector<char> unhex(std::string_view text)
   {
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         if (c >= 'A' && c <= 'F')
            return c - 'A' + 10;
         return -1;
      };
      REQUIRE(text.size() % 2 == 0);
      std::vector<char> out;
      for (std::size_t i = 0; i < text.size(); i += 2)
      {
         REQUIRE(digit(text[i]) >= 0);
         REQUIRE(digit(text[i + 1]) >= 0);
         out.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      }
      return out;
   }

   std::string upper(std::string text)
   {
      for (auto& c : text)
         if (c >= 'a' && c <= 'z')
            c = static_cast<char>(c - ('a' - 'A'));
      return text;
   }

   bool contains(std::span<const char> in, std::span<const char> what)
   {
      return std::search(in.begin(), in.end(), what.begin(), what.end()) != in.end();
   }
   bool containsText(std::span<const char> in, std::string_view what)
   {
      return contains(in, std::span<const char>{what.data(), what.size()});
   }

   // The hash a `checker` of the file stands for: all 32 bytes of it
   Checksum256 hashOfText(std::string_view text)
   {
      auto bytes = unhex(text);
      REQUIRE(bytes.size() == 32);
      Checksum256 hash{};
      for (std::size_t i = 0; i < hash.size(); ++i)
         hash[i] = static_cast<std::uint8_t>(bytes[i]);
      return hash;
   }

   SubjectPublicKeyInfo keyOf(std::string_view text)
   {
      auto bytes = unhex(text);
      return SubjectPublicKeyInfo{std::vector<unsigned char>(bytes.begin(), bytes.end())};
   }

   stored::AuthKey rowOf(const FileKey& key)
   {
      return {hashOfText(key.checker), keyOf(key.key), key.seq};
   }
   std::optional<stored::AuthKey> rowOf(const std::optional<FileKey>& key)
   {
      if (!key)
         return std::nullopt;
      return rowOf(*key);
   }

   stored::AuthRecord rowOf(const FileRecord& r)
   {
      stored::AuthRecord row{
          .account       = r.account,
          .owner         = rowOf(r.owner),
          .active        = rowOf(r.active),
          .partner       = r.partner,
          .pauseSeconds  = r.pauseSeconds,
          .freezeSeconds = r.freezeSeconds,
          .state         = r.state,
          .stateSince    = r.stateSince,
          .stateUntil    = r.stateUntil,
          .nextRequestId = r.nextRequestId,
      };
      if (r.pending)
         row.pending = stored::PendingChange{
             .kind          = r.pending->kind,
             .owner         = rowOf(r.pending->owner),
             .active        = rowOf(r.pending->active),
             .partner       = r.pending->partner,
             .pauseSeconds  = r.pending->pauseSeconds,
             .freezeSeconds = r.pending->freezeSeconds,
             .requested     = r.pending->requested,
         };
      for (const auto& prior : r.priorOwners)
         row.priorOwners.push_back(stored::PriorOwnerKey{hashOfText(prior.checker),
                                                         keyOf(prior.key), prior.seq,
                                                         prior.expires, prior.paused});
      return row;
   }

   stored::RecoveryRequest rowOf(AccountNumber account, const FileRecovery& r)
   {
      return {account, r.id, rowOf(r.owner), rowOf(r.active), rowOf(r.signedBy), r.time};
   }

   std::vector<std::string> namesOf(const std::vector<AccountNumber>& accounts)
   {
      std::vector<std::string> out;
      for (auto account : accounts)
         out.push_back(account.str());
      return out;
   }

   // ---- answers ---------------------------------------------------------

   struct OctetBody
   {
      std::string       contentType() const { return "application/octet-stream"; }
      std::vector<char> body() const { return bytes; }
      std::vector<char> bytes;
   };

   std::string header(const HttpReply& reply, std::string_view name)
   {
      auto value = reply.getHeader(name);
      return value ? std::string{*value} : std::string{"<no header>"};
   }

   psio::json_value parse(const std::string& text)
   {
      return psio::from_ijson<psio::json_value>(std::span<const char>{text.data(), text.size()});
   }

   // The member at `path` of a response; the test ends where there is none.
   const psio::json_value& at(const psio::json_value&                 response,
                              std::initializer_list<std::string_view> path)
   {
      const psio::json_value* found = &response;
      for (auto key : path)
      {
         INFO("member " << key << " of " << psio::to_ijson(response));
         found = found->find(key);
         REQUIRE(found != nullptr);
      }
      return *found;
   }

   bool hasErrors(const psio::json_value& response)
   {
      auto errors = response.find("errors");
      auto list   = errors ? errors->as_array() : nullptr;
      return list && !list->empty();
   }

   // The names of an object type's fields, sorted; a slot with no field is
   // `<hidden>`.
   std::vector<std::string> fieldsOf(const pql::published_schema& schema, std::string_view name)
   {
      auto found =
          std::ranges::find_if(schema.objects, [&](const auto& o) { return o.name == name; });
      if (found == schema.objects.end())
         return {"<no such type: " + std::string{name} + ">"};
      std::vector<std::string> out;
      for (const auto& slot : found->slots)
         out.push_back(slot ? slot->name : std::string{"<hidden>"});
      std::sort(out.begin(), out.end());
      return out;
   }

   // `a,b,c`: the arguments of a field of the query root, in order.
   std::string argsOf(const pql::published_schema& schema, std::string_view field)
   {
      for (const auto& slot : schema.objects[schema.query].slots)
         if (slot && slot->name == field)
         {
            std::string out;
            for (std::size_t i = 0; i < slot->args.size(); ++i)
               out += (i ? "," : "") + slot->args[i].name;
            return out;
         }
      return "<no such field>";
   }

   std::vector<std::string> sorted(std::vector<std::string> names)
   {
      std::sort(names.begin(), names.end());
      return names;
   }

   // Whether `text` reads as an account's name: what a reader that numbered
   // it would take for the checker's account.
   bool readsAsAccountName(std::string_view text)
   {
      return !text.empty() && AccountNumber{text}.value != 0;
   }

   const char* const keyFields = "checker key seq";

   struct Fixture
   {
      DefaultTestChain t;
      // Pushes the transactions that ask the text door
      AccountNumber asker = t.addAccount("asker");
      AccountNumber bob   = t.addAccount("bob");

      Fixture()
      {
         // The tester refuses a write to the chain's state while a block is
         // being built.
         t.finishBlock();
      }

      // The record of an account, as the Rust build of auth-sig stores it:
      // table 0 of `auth-sig`, by its primary key.
      void store(const stored::AuthRecord& row)
      {
         t.kvPut(DbId::service,
                 std::tuple{AuthService::service, std::uint16_t{0}, std::uint8_t{0}, row.account},
                 row);
         tester::raw::commitState(t.nativeHandle());
      }

      // A record AND THE ROWS OF THE TWO INDEXES A PARTNER'S LISTS ARE READ
      // THROUGH, as the service's own write of the record leaves them: by
      // recovery partner (index 2 of the table: `accountsByPartner`) and by
      // the partner an account that is not in its normal state waits for
      // (index 3: `requestsForPartner`). The null account stands for "none"
      // in both. The value of an index row is the key of the record under
      // the table: the number of the primary index, 0, and the account.
      // (The row of the index by active key, 1, is not written: nothing
      // here reads through it.)
      void storeListed(const stored::AuthRecord& row)
      {
         const auto record  = psio::encode(psio::key{}, std::tuple{std::uint8_t{0}, row.account});
         const auto partner = row.partner.value_or(AccountNumber{});
         const auto waiting = row.state == AccountState::normal ? AccountNumber{} : partner;
         t.kvPutRaw(DbId::service,
                    psio::encode(psio::key{}, std::tuple{AuthService::service, std::uint16_t{0},
                                                         std::uint8_t{2}, partner, row.account}),
                    record);
         t.kvPutRaw(DbId::service,
                    psio::encode(psio::key{}, std::tuple{AuthService::service, std::uint16_t{0},
                                                         std::uint8_t{3}, waiting, row.account}),
                    record);
         store(row);
      }

      // A recovery request, as the Rust build of auth-sig stores it: table
      // 1 of `auth-sig`, by the account and the request's id.
      void store(const stored::RecoveryRequest& row)
      {
         t.kvPut(DbId::service,
                 std::tuple{AuthService::service, std::uint16_t{1}, std::uint8_t{0}, row.account,
                            row.id},
                 row);
         tester::raw::commitState(t.nativeHandle());
      }

      HttpReply getSchema(std::string_view        target  = "/pql-schema",
                          std::vector<HttpHeader> headers = {})
      {
         return t.http(HttpRequestBuilder{}.get(AuthService::service, target, std::move(headers)));
      }

      pql::published_schema schema()
      {
         auto reply = getSchema();
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         auto read = pql::read_schema(reply.body);
         INFO((read ? std::string{} : read.error()));
         REQUIRE(read.has_value());
         return std::move(*read);
      }

      // The request `query` compiles to against `schema`: what a client
      // POSTs to `/pql`.
      std::vector<char> request(const pql::published_schema& schema,
                                std::string_view             query,
                                pql::compiled_query&         compiled)
      {
         const auto handlers = psibase::psibase_types();
         auto       made = pql::compile(schema, query, pql::compile_options{.handlers = &handlers});
         INFO(query << ": " << (made ? std::string{} : made.error().to_string()));
         REQUIRE(made.has_value());
         compiled  = std::move(*made);
         auto body = compiled.request();
         REQUIRE(body.has_value());
         return std::move(*body);
      }

      // The request of a query that is prepared once and asked many times,
      // as a reader that keeps it has it: no variable's value is in the
      // query, each is a parameter of it, and their values follow the query
      // in the request. `values` is the JSON object of the variables.
      std::vector<char> preparedRequest(const pql::published_schema& schema,
                                        std::string_view             query,
                                        std::string_view             values,
                                        pql::compiled_query&         compiled)
      {
         const auto handlers = psibase::psibase_types();
         auto       made = pql::prepare(schema, query, pql::compile_options{.handlers = &handlers});
         INFO(query << ": " << (made ? std::string{} : made.error().to_string()));
         REQUIRE(made.has_value());
         compiled  = std::move(*made);
         auto body = pql::request(schema, compiled, values, &handlers);
         INFO(values << ": " << (body ? std::string{} : body.error()));
         REQUIRE(body.has_value());
         return std::move(*body);
      }

      // The answer of `POST /pql`, from nobody (no token).
      std::vector<char> pqlAnswer(const pql::published_schema& schema,
                                  std::string_view             query,
                                  pql::compiled_query&         compiled)
      {
         auto reply =
             t.post(AuthService::service, "/pql", OctetBody{request(schema, query, compiled)});
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         return std::move(reply.body);
      }

      // An answer as the JSON of a GraphQL response, by the I-JSON rule (a
      // byte array is one hex string).
      psio::json_value read(const pql::published_schema& schema,
                            const pql::compiled_query&   compiled,
                            std::span<const char>        answer)
      {
         const auto handlers = psibase::psibase_types();
         auto json = pql::read_answer(schema, compiled, answer, pql::read_options{.handlers = &handlers});
         INFO((json ? *json : json.error()));
         REQUIRE(json.has_value());
         return parse(*json);
      }

      // The service's OWN text door, asked in a transaction: over HTTP,
      // `/graphql` of a service that publishes a pql schema is the node's
      // (HttpServer, "the virtual /graphql").
      HttpReply ownText(std::string_view query)
      {
         HttpRequest request{.host        = "auth-sig.psibase.io",
                             .method      = "POST",
                             .target      = "/graphql",
                             .contentType = "application/graphql",
                             .body        = {query.begin(), query.end()}};
         auto result = t.from(asker).to<RAuthSig>().serveSys(
             request, std::optional<std::int32_t>{}, std::optional<AccountNumber>{});
         REQUIRE(result.succeeded());
         auto reply = result.returnVal();
         REQUIRE(reply.has_value());
         return *reply;
      }

      // `/graphql` as a page posts it
      HttpReply nodeText(std::string_view query)
      {
         return t.post(AuthService::service, "/graphql", GraphQLBody{query});
      }
   };

   std::string text(const HttpReply& reply)
   {
      return std::string(reply.body.begin(), reply.body.end());
   }

   // A P-256 key in the encoding the verifiers take; the point is made of
   // `x` and `y` repeated and is on no curve (nothing here checks one).
   SubjectPublicKeyInfo someKey(unsigned char x, unsigned char y)
   {
      std::vector<unsigned char> der{0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48,
                                     0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
                                     0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04};
      der.insert(der.end(), 32, x);
      der.insert(der.end(), 32, y);
      return SubjectPublicKeyInfo{std::move(der)};
   }

   // alice: an owner key and an active key under two different hashes, and
   // a replaced owner key under a third. They are the three hashes of
   // `codes` in doc/consensus/vectors/code-hash.json, whole (the three
   // that checkers.json gives its default checkers).
   const Checksum256 ownerHash = {{
       0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21,
       0x8e, 0x4c, 0x00, 0xd4, 0x79, 0xe4, 0xc1, 0x43,
       0x58, 0x12, 0x2a, 0x38, 0x9a, 0xcc, 0xa1, 0x62,
       0x05, 0xb1, 0xe4, 0xd0, 0xdc, 0x5f, 0x94, 0x76}};
   const Checksum256 activeHash = {{
       0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72,
       0x9d, 0x0f, 0x55, 0x43, 0xa5, 0xac, 0x04, 0x39,
       0x47, 0x66, 0xdd, 0x44, 0xf1, 0xea, 0xd4, 0x1a,
       0xc1, 0x72, 0x84, 0x02, 0x18, 0xec, 0x82, 0x11}};
   const Checksum256 priorHash = {{
       0x19, 0x1c, 0x49, 0xb6, 0x48, 0x64, 0xb6, 0xba,
       0xe3, 0x7c, 0x2a, 0x7f, 0xbb, 0x02, 0x51, 0x43,
       0x1b, 0x9f, 0x43, 0x0d, 0x6b, 0x72, 0x96, 0x97,
       0xef, 0x69, 0x0b, 0x03, 0x68, 0x98, 0xe7, 0xad}};
   // A made-up hash whose hex is decimal digits only: 12 34 56 78 90 12 34
   // 56, four times over. Cut short and written as text, it would read as
   // an account's name.
   const Checksum256 digitsHash = {{
       0x12, 0x34, 0x56, 0x78, 0x90, 0x12, 0x34, 0x56,
       0x12, 0x34, 0x56, 0x78, 0x90, 0x12, 0x34, 0x56,
       0x12, 0x34, 0x56, 0x78, 0x90, 0x12, 0x34, 0x56,
       0x12, 0x34, 0x56, 0x78, 0x90, 0x12, 0x34, 0x56}};

   std::span<const char> bytesOf(const Checksum256& hash)
   {
      return {reinterpret_cast<const char*>(hash.data()), hash.size()};
   }

   // A key's DER bytes
   std::span<const char> bytesOf(const SubjectPublicKeyInfo& key)
   {
      return {reinterpret_cast<const char*>(key.data.data()), key.data.size()};
   }

   // A key's text as the type itself writes it (its JSON is this text in
   // one string): the PEM armor of its bytes.
   std::string pemOf(const SubjectPublicKeyInfo& key)
   {
      return AuthSig::SubjectPublicKeyInfoText::text(key);
   }

   stored::AuthRecord aliceRow(AccountNumber partner)
   {
      stored::AuthRecord row{
          .account       = AccountNumber{"alice"},
          .owner         = {ownerHash, someKey(0x11, 0x12), 1},
          .active        = {activeHash, someKey(0x21, 0x22), 2},
          .partner       = partner,
          .pauseSeconds  = 86400,
          .freezeSeconds = 604800,
      };
      row.priorOwners.push_back(stored::PriorOwnerKey{
          priorHash, someKey(0x31, 0x32), 3,
          TimePointSec{Seconds{4102444800}},  // 2100-01-01: its window has not ended
          false});
      return row;
   }

   // What `shown` (a key of an answer read as JSON) says is what `key` of
   // the file says: the hash stored with the key and its sequence value;
   // and the hash and the key are in `answer` as their bytes.
   void sameKeyAs(const psio::json_value& shown, const FileKey& key, std::span<const char> answer)
   {
      CHECK(psio::to_ijson(at(shown, {"checker"})) == "\"" + upper(key.checker) + "\"");
      CHECK(psio::to_ijson(at(shown, {"seq"})) == std::to_string(key.seq));
      CHECK(contains(answer, unhex(key.checker)));
      CHECK(contains(answer, unhex(key.key)));
   }

   // What `node` (an account's record in an answer read as JSON) says is
   // what the plain members of `r` say: the account, its two keys, whether
   // a change is pending and how many replaced owner keys it has.
   void sameRecordAs(const psio::json_value& node,
                     const FileRecord&       r,
                     std::span<const char>   answer)
   {
      CHECK(psio::to_ijson(at(node, {"account"})) == "\"" + r.account.str() + "\"");
      sameKeyAs(at(node, {"owner"}), r.owner, answer);
      sameKeyAs(at(node, {"active"}), r.active, answer);
      CHECK(at(node, {"pending"}).is_null() == !r.pending.has_value());
      auto priors = at(node, {"priorOwners"}).as_array();
      REQUIRE(priors != nullptr);
      CHECK(priors->size() == r.priorOwners.size());
   }

   // What `node` (an account of a partner's list, read as JSON) says is what
   // the plain members of `held` say: its record (`sameRecordAs`) and, of
   // every set of new keys that waits for the partner, in the order of the
   // ids, the id and the two keys.
   void sameAccountAs(const psio::json_value& node,
                      const FileHeld&         held,
                      std::span<const char>   answer)
   {
      sameRecordAs(node, held.record, answer);
      auto requests = at(node, {"recoveryRequests"}).as_array();
      REQUIRE(requests != nullptr);
      REQUIRE(requests->size() == held.recoveryRequests.size());
      for (std::size_t i = 0; i < requests->size(); ++i)
      {
         const auto& asked = held.recoveryRequests[i];
         INFO("recovery request " << asked.id);
         CHECK(psio::to_ijson(at((*requests)[i], {"id"})) == std::to_string(asked.id));
         sameKeyAs(at((*requests)[i], {"owner"}), asked.owner, answer);
         sameKeyAs(at((*requests)[i], {"active"}), asked.active, answer);
      }
   }

   // The accounts of the partner's part, stored as the Rust build stores
   // them: each record with the rows of the two indexes a partner's lists
   // are read through, and its recovery requests.
   void storeAll(Fixture& f, const FilePartnerPart& part)
   {
      for (const auto& held : part.records)
      {
         INFO(held.record.account.str());
         // The service answers the recovery requests of a frozen account,
         // and of no other.
         REQUIRE((held.recoveryRequests.empty() || held.record.state == AccountState::frozen));
         f.storeListed(rowOf(held.record));
         for (const auto& request : held.recoveryRequests)
            f.store(rowOf(held.record.account, request));
      }
   }

   // An account's number as a request gives it: 8 bytes, least significant
   // first.
   std::vector<char> numberOf(AccountNumber account)
   {
      std::vector<char> number;
      for (int i = 0; i < 8; ++i)
         number.push_back(static_cast<char>((account.value >> (8 * i)) & 0xff));
      return number;
   }
}  // namespace

// The engine leaves a field whose type it cannot write out of the published
// schema, with no compile error. Fails when a root field auth-sig has under
// GraphQL, or a member of what it returns, is not in the schema
// `GET /pql-schema` publishes; when a key is handed out without `checker`;
// and when any type still has a member `verifier`.
TEST_CASE("auth-sig publishes every GraphQL field in its pql schema, with checker and no verifier")
{
   Fixture f;
   auto    schema = f.schema();
   REQUIRE(schema.query < schema.objects.size());

   std::vector<std::string> root;
   for (const auto& slot : schema.objects[schema.query].slots)
      root.push_back(slot ? slot->name : std::string{"<hidden>"});
   CHECK(root == std::vector<std::string>{"accWithKey", "account", "accountsByPartner",
                                          "requestsForPartner"});
   CHECK(argsOf(schema, "account") == "name");
   for (auto [field, first] : {std::pair{"accWithKey", "pubkeyPem"},
                               std::pair{"accountsByPartner", "partner"},
                               std::pair{"requestsForPartner", "partner"}})
   {
      auto args = argsOf(schema, field);
      INFO(field << "(" << args << ")");
      CHECK(args.starts_with(std::string{first} + ","));
      // a page of them
      CHECK(("," + args + ",").find(",first,") != std::string::npos);
      CHECK(("," + args + ",").find(",after,") != std::string::npos);
   }

   CHECK(fieldsOf(schema, "AuthKey") == sorted({"checker", "key", "seq"}));
   CHECK(fieldsOf(schema, "PriorOwnerKey") ==
         sorted({"checker", "key", "seq", "expires", "paused"}));
   CHECK(fieldsOf(schema, "PendingChange") ==
         sorted({"kind", "owner", "active", "partner", "pauseSeconds", "freezeSeconds",
                 "requested"}));
   CHECK(fieldsOf(schema, "RecoveryRequest") ==
         sorted({"account", "id", "owner", "active", "signedBy", "time"}));
   // The record's members are the account's own (`flatten`), beside its
   // recovery requests.
   CHECK(fieldsOf(schema, "AccountStatus") ==
         sorted({"account", "owner", "active", "partner", "pauseSeconds", "freezeSeconds", "state",
                 "stateSince", "stateUntil", "pending", "priorOwners", "nextRequestId",
                 "recoveryRequests"}));

   for (const auto& object : schema.objects)
      for (const auto& slot : object.slots)
      {
         INFO(object.name);
         CHECK((!slot || slot->name != "verifier"));
      }
}

// Fails when `checker` is not the 32 bytes stored with the key (another
// key's, the account's default checker's, a hash cut short, one worked out
// from a name), when it is in the packed answer as text (hex, or an
// account's name) and not as its 32 bytes, or when a record the Rust build
// of auth-sig stored is not read member for member.
TEST_CASE("auth-sig hands out the hash stored with each key, as 32 bytes")
{
   Fixture f;
   f.store(aliceRow(f.bob));
   auto schema = f.schema();

   pql::compiled_query compiled;
   auto                answer = f.pqlAnswer(schema,
                                            "query { account(name: \"alice\") { owner { key seq checker } "
                                            "active { key seq checker } priorOwners { key checker } "
                                            "partner } }",
                                            compiled);
   REQUIRE(!answer.empty());
   // 0: data and field errors (1: refused, 2: compiled for other fields).
   REQUIRE(answer[0] == 0);

   // The bytes themselves, all 32 of each hash
   for (const auto* hash : {&ownerHash, &activeHash, &priorHash})
   {
      INFO(hex(bytesOf(*hash)));
      CHECK(contains(answer, bytesOf(*hash)));
      // ... and not as text
      CHECK(!containsText(answer, hex(bytesOf(*hash))));
      CHECK(!containsText(answer, hex(bytesOf(*hash), true)));
   }
   CHECK(!containsText(answer, "verify-"));
   // The keys, as their DER bytes
   auto der = someKey(0x11, 0x12).data;
   CHECK(contains(answer, std::span<const char>{reinterpret_cast<const char*>(der.data()), der.size()}));

   // What the answer says, member by member
   auto response = f.read(schema, compiled, answer);
   CHECK(!hasErrors(response));
   CHECK(psio::to_ijson(at(response, {"data", "account", "owner", "checker"})) ==
         "\"" + hex(bytesOf(ownerHash), true) + "\"");
   CHECK(psio::to_ijson(at(response, {"data", "account", "active", "checker"})) ==
         "\"" + hex(bytesOf(activeHash), true) + "\"");
   CHECK(psio::to_ijson(at(response, {"data", "account", "owner", "seq"})) == "1");
   CHECK(psio::to_ijson(at(response, {"data", "account", "active", "seq"})) == "2");
   CHECK(psio::to_ijson(at(response, {"data", "account", "partner"})) == "\"bob\"");
   auto priors = at(response, {"data", "account", "priorOwners"}).as_array();
   REQUIRE(priors != nullptr);
   REQUIRE(priors->size() == 1);
   CHECK(psio::to_ijson(at((*priors)[0], {"checker"})) ==
         "\"" + hex(bytesOf(priorHash), true) + "\"");
}

// Fails when a reader that still asks `verifier` is answered at any door:
// with a hash under the old name, with an account, or with anything that
// is not a refusal of the field.
TEST_CASE("auth-sig refuses a query that asks verifier")
{
   Fixture f;
   f.store(aliceRow(f.bob));
   auto schema = f.schema();

   for (std::string_view query :
        {"query { account(name: \"alice\") { owner { key seq verifier } } }",
         "query { account(name: \"alice\") { active { verifier } } }",
         "query { account(name: \"alice\") { priorOwners { key verifier } } }",
         "query { account(name: \"alice\") { pending { owner { verifier } } } }"})
   {
      INFO(query);
      // It does not compile against what the service publishes ...
      const auto handlers = psibase::psibase_types();
      auto made = pql::compile(schema, query, pql::compile_options{.handlers = &handlers});
      REQUIRE(!made.has_value());
      CHECK(made.error().to_string().find("verifier") != std::string::npos);

      // ... the service's own text door refuses the field ...
      auto own = f.ownText(query);
      INFO("own text door: " << text(own));
      auto ownResponse = parse(text(own));
      CHECK(hasErrors(ownResponse));
      CHECK(text(own).find("verifier") != std::string::npos);
      if (auto data = ownResponse.find("data"))
         CHECK(data->is_null());

      // ... and so does `/graphql` as a page posts it. Nothing of the
      // record is in either refusal.
      auto node = f.nodeText(query);
      INFO("node /graphql: " << text(node));
      auto nodeResponse = parse(text(node));
      CHECK(hasErrors(nodeResponse));
      if (auto data = nodeResponse.find("data"))
         CHECK(data->is_null());
      for (const auto& reply : {own, node})
      {
         CHECK(!containsText(reply.body, hex(bytesOf(ownerHash))));
         CHECK(!containsText(reply.body, hex(bytesOf(ownerHash), true)));
         CHECK(!containsText(reply.body, "verify-"));
      }
   }
}

// What a page that posts GraphQL text is answered (`/graphql` over HTTP:
// the node compiles the text, asks `/pql` and writes the JSON). The readers
// of the record do not use this form; it must still not be one a reader
// could number as an account. Fails when `checker` comes out there as text
// that reads as an account's name: the hash of this case is made up, 12 34
// 56 78 90 12 34 56 four times over, whose hex is decimal digits only. All
// 64 digits are too long for a name; the hash cut to the width a name has,
// and written as hex, is one (the control below).
TEST_CASE("auth-sig's checker is never text that reads as an account's name over /graphql")
{
   Fixture f;
   auto    row      = aliceRow(f.bob);
   row.owner.verifier = digitsHash;
   f.store(row);
   REQUIRE(readsAsAccountName("1234567890123456"));
   REQUIRE(!readsAsAccountName(hex(bytesOf(digitsHash))));

   auto reply = f.nodeText("query { account(name: \"alice\") { owner { checker } } }");
   INFO(text(reply));
   REQUIRE(reply.status == HttpStatus::ok);
   auto        response = parse(text(reply));
   const auto& checker  = at(response, {"data", "account", "owner", "checker"});
   auto        shown    = psio::to_ijson(checker);
   INFO("checker: " << shown);
   // A JSON string is `"..."`: what is inside the quotes is the text.
   if (shown.size() >= 2 && shown.front() == '"' && shown.back() == '"')
      CHECK(!readsAsAccountName(std::string_view{shown}.substr(1, shown.size() - 2)));
}

// A READER THAT POSTS TEXT TO `/graphql` AND ASKS `key` GETS WHAT IT ALWAYS
// GOT, the PEM text of the key; the same query, compiled, gets the key's
// bytes at `/pql`. Over HTTP the text is not answered by the service's own
// text door: the node compiles it, asks `/pql` and writes the JSON by the
// schema (GraphqlProxy). The PEM there is the handler GraphqlProxy has for
// the id `SubjectPublicKeyInfo` in a table of its own (proxyTypes in
// packages/system/HttpServer/src/GraphqlProxy.cpp).
//
// The text half fails when GraphqlProxy reads the answer with a table that
// has no handler for the id (the key is then an array of numbers, which is
// where this stood before the handler), or with one that writes another
// text than the type's own (another label, base64 with no armor, hex). The
// packed half fails when the query object declares `key` as text, or
// anything else puts the armor and not the DER bytes into the packed
// answer.
TEST_CASE("auth-sig answers key as its PEM text at /graphql and as its bytes at /pql")
{
   Fixture f;
   f.store(aliceRow(f.bob));
   const SubjectPublicKeyInfo ownerKey  = someKey(0x11, 0x12);
   const SubjectPublicKeyInfo activeKey = someKey(0x21, 0x22);
   const SubjectPublicKeyInfo priorKey  = someKey(0x31, 0x32);
   // What a reader of today asks: no `checker`
   const std::string_view query =
       "query { account(name: \"alice\") { owner { key seq } active { key seq } "
       "priorOwners { key } } }";
   // The armor, said once in so many words
   REQUIRE(pemOf(ownerKey).starts_with("-----BEGIN PUBLIC KEY-----\n"));
   REQUIRE(pemOf(ownerKey).ends_with("-----END PUBLIC KEY-----\n"));

   SECTION("text posted to /graphql: the PEM of the stored key")
   {
      auto reply = f.nodeText(query);
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(reply.contentType.starts_with("application/json"));
      auto response = parse(text(reply));
      CHECK(!hasErrors(response));
      // The text of a member that is one JSON string; anything else (an
      // array of numbers, an object) is shown as what it is.
      auto shown = [](const psio::json_value& member) -> std::string
      {
         auto string = member.as_string();
         return string ? *string : "<not one JSON string: " + psio::to_ijson(member) + ">";
      };
      const auto& owner = at(response, {"data", "account", "owner", "key"});
      CHECK(shown(owner) == pemOf(ownerKey));
      CHECK(shown(at(response, {"data", "account", "active", "key"})) == pemOf(activeKey));
      auto priors = at(response, {"data", "account", "priorOwners"}).as_array();
      REQUIRE(priors != nullptr);
      REQUIRE(priors->size() == 1);
      CHECK(shown(at((*priors)[0], {"key"})) == pemOf(priorKey));
      CHECK(psio::to_ijson(at(response, {"data", "account", "owner", "seq"})) == "1");
      // ... and the type itself reads that member back to the stored key
      if (owner.is_string())
      {
         const std::string json = psio::to_ijson(owner);
         CHECK(psio::from_ijson<SubjectPublicKeyInfo>(
                   std::span<const char>{json.data(), json.size()}) == ownerKey);
      }
   }

   SECTION("the same query, compiled, at /pql: the key's bytes")
   {
      auto                schema = f.schema();
      pql::compiled_query compiled;
      auto                answer = f.pqlAnswer(schema, query, compiled);
      REQUIRE(!answer.empty());
      REQUIRE(answer[0] == 0);
      for (const auto* key : {&ownerKey, &activeKey, &priorKey})
         CHECK(contains(answer, bytesOf(*key)));
      // No armor in the packed answer
      CHECK(!containsText(answer, "PUBLIC KEY"));

      // Member by member, read with an empty table: the wire type's text,
      // which for a list of bytes is their hex.
      psio::pssz_ir::CustomHandlers none;
      auto json = pql::read_answer(schema, compiled, answer, pql::read_options{.handlers = &none});
      INFO((json ? *json : json.error()));
      REQUIRE(json.has_value());
      auto response = parse(*json);
      auto member   = at(response, {"data", "account", "owner", "key"}).as_string();
      REQUIRE(member != nullptr);
      auto der = bytesOf(ownerKey);
      CHECK(unhex(*member) == std::vector<char>(der.begin(), der.end()));
   }
}

// THE SHARED TABLE, psibase::psibase_types(), HAS NO TEXT OF ITS OWN FOR A
// KEY. By it a key is its wire type's text: one string of hex digits (upper
// case) by the I-JSON rule, an array of numbers in plain JSON, and never
// PEM. The PEM of `/graphql` is GraphqlProxy's own handler (the case above)
// and nothing of the shared table.
//
// The shared table has twins that write a key the same way: in Rust
// `psibase::schema_handlers()`, in JavaScript the browser host's table. An
// id is put into all of them together or into none.
// Fails when a handler for `SubjectPublicKeyInfo` is put into the shared
// table alone (to give `/graphql` its PEM there, or for any other reason):
// the key then comes out of it as PEM text and the id is found in it.
TEST_CASE("psibase_types() writes a key as its wire type's text and not as PEM")
{
   const auto shared = psibase::psibase_types();
   CHECK(shared.find("SubjectPublicKeyInfo") == nullptr);

   Fixture f;
   f.store(aliceRow(f.bob));
   const SubjectPublicKeyInfo ownerKey = someKey(0x11, 0x12);
   const auto                 der      = bytesOf(ownerKey);
   auto                       schema   = f.schema();
   pql::compiled_query        compiled;
   auto answer =
       f.pqlAnswer(schema, "query { account(name: \"alice\") { owner { key } } }", compiled);
   REQUIRE(!answer.empty());
   REQUIRE(answer[0] == 0);

   SECTION("by the I-JSON rule: one string of hex digits, upper case")
   {
      auto json =
          pql::read_answer(schema, compiled, answer, pql::read_options{.handlers = &shared});
      INFO((json ? *json : json.error()));
      REQUIRE(json.has_value());
      CHECK(json->find("PUBLIC KEY") == std::string::npos);
      auto response = parse(*json);
      auto member   = at(response, {"data", "account", "owner", "key"}).as_string();
      REQUIRE(member != nullptr);
      CHECK(*member == hex(der, true));
   }

   SECTION("in plain JSON: an array of numbers")
   {
      auto json = pql::read_answer(schema, compiled, answer,
                                   pql::read_options{.handlers = &shared, .plain = true});
      INFO((json ? *json : json.error()));
      REQUIRE(json.has_value());
      CHECK(json->find("PUBLIC KEY") == std::string::npos);
      // [48,89,48,19,...]: each byte as its number
      std::string numbers = "[";
      for (std::size_t i = 0; i < der.size(); ++i)
         numbers += (i ? "," : "") + std::to_string(static_cast<unsigned char>(der[i]));
      numbers += "]";
      CHECK(json->find(numbers) != std::string::npos);
   }
}

// NO READER OF THE TEXT DOOR BREAKS. For a text that does not ask `checker`,
// what `/graphql` answers over HTTP (compiled by the node, asked of `/pql`,
// written by the schema) is what the service's own text door answers, member
// for member: keys as PEM, times, enumerators, names, numbers, nulls. The
// record is paused with a pending change and a replaced owner key, so that
// every kind of member is there. Fails when any member of the record comes
// out of the node's door in another JSON form than the service's own.
TEST_CASE("auth-sig's /graphql over HTTP answers a text as the service's own text door does")
{
   Fixture f;
   auto    row    = aliceRow(f.bob);
   row.state      = AccountState::paused;
   row.stateSince = TimePointSec{Seconds{4102358400}};  // 2099-12-31
   row.stateUntil = TimePointSec{Seconds{4102444800}};  // 2100-01-01: the pause has not ended
   row.pending    = stored::PendingChange{
          .kind      = ChangeKind::ownerKeys,
          .owner     = stored::AuthKey{priorHash, someKey(0x41, 0x42), 4},
          .active    = stored::AuthKey{priorHash, someKey(0x43, 0x44), 5},
          .requested = TimePointSec{Seconds{4102358400}},
   };
   f.store(row);

   const std::string_view query =
       "query { account(name: \"alice\") { account owner { key seq } active { key seq } partner "
       "pauseSeconds freezeSeconds state stateSince stateUntil "
       "pending { kind owner { key seq } active { key seq } partner pauseSeconds freezeSeconds "
       "requested } priorOwners { key seq expires paused } nextRequestId "
       "recoveryRequests { id } } }";

   auto own  = f.ownText(query);
   auto node = f.nodeText(query);
   INFO("the service's own text door: " << text(own));
   INFO("/graphql over HTTP:           " << text(node));
   REQUIRE(node.status == HttpStatus::ok);
   auto ownResponse  = parse(text(own));
   auto nodeResponse = parse(text(node));
   CHECK(!hasErrors(ownResponse));
   CHECK(!hasErrors(nodeResponse));
   // The record is there, at the door this test takes the other's word from
   const auto& ownKey = at(ownResponse, {"data", "account", "owner", "key"});
   REQUIRE(ownKey.as_string() != nullptr);
   CHECK(*ownKey.as_string() == pemOf(someKey(0x11, 0x12)));
   CHECK(psio::to_ijson(at(nodeResponse, {"data"})) == psio::to_ijson(at(ownResponse, {"data"})));
}

TEST_CASE("auth-sig's /graphql over HTTP answers checker as its 64 hex digits, as the own text door does")
{
   Fixture f;
   f.store(aliceRow(f.bob));

   const std::string_view query =
       "query { account(name: \"alice\") { owner { key seq checker } active { checker } "
       "priorOwners { checker } } }";

   auto own  = f.ownText(query);
   auto node = f.nodeText(query);
   INFO("the service's own text door: " << text(own));
   INFO("/graphql over HTTP:           " << text(node));
   REQUIRE(node.status == HttpStatus::ok);
   auto ownResponse  = parse(text(own));
   auto nodeResponse = parse(text(node));
   CHECK(!hasErrors(ownResponse));
   CHECK(!hasErrors(nodeResponse));
   const auto& checker = at(nodeResponse, {"data", "account", "owner", "checker"});
   REQUIRE(checker.as_string() != nullptr);
   CHECK(*checker.as_string() == hex(bytesOf(ownerHash), true));
   CHECK(psio::to_ijson(at(nodeResponse, {"data"})) == psio::to_ijson(at(ownResponse, {"data"})));
}

// Who is signed in is http-server's word, at BOTH doors. Fails when the pql
// door is answered before the rule is applied (a caller that is not
// http-server names a user of its choosing and is believed), when the
// partner's own session is refused at the pql door, or when a request with
// no session is told a partner's accounts there.
//
// WHO IS NOT TOLD IS ANSWERED SO, at both doors: the request is not aborted.
// Its answer has the list's field null and names that one field as failed,
// in the service's words. Fails too when such a request is aborted, when it
// is answered in other words, or when the list is in the answer.
TEST_CASE("auth-sig applies one rule of who is asking in front of both doors")
{
   Fixture f;
   auto    schema = f.schema();
   const std::string query =
       "query { accountsByPartner(partner: \"bob\", first: 10) { edges { node { account } } } }";
   pql::compiled_query compiled;
   auto                body = f.request(schema, query, compiled);
   const std::string   refusal =
       "permission denied: the accounts of the recovery partner 'bob' are answered to 'bob' only, "
       "signed in to auth-sig";

   // What an answer, read as the JSON of a GraphQL response, says where the
   // list was refused: the list's field is null, and one field is named as
   // failed, in the service's words.
   const auto refusedIn = [&](const psio::json_value& response)
   {
      CHECK(at(response, {"data", "accountsByPartner"}).is_null());
      auto errors = at(response, {"errors"}).as_array();
      REQUIRE(errors != nullptr);
      REQUIRE(errors->size() == 1);
      auto message = at((*errors)[0], {"message"}).as_string();
      REQUIRE(message != nullptr);
      CHECK(*message == refusal);
   };

   SECTION("a caller that is not http-server is nobody, whoever it says it is")
   {
      HttpRequest packed{.host        = "auth-sig.psibase.io",
                         .method      = "POST",
                         .target      = "/pql",
                         .contentType = "application/octet-stream",
                         .body        = body};
      HttpRequest asText{.host        = "auth-sig.psibase.io",
                         .method      = "POST",
                         .target      = "/graphql",
                         .contentType = "application/graphql",
                         .body        = {query.begin(), query.end()}};
      for (const auto& request : {packed, asText})
      {
         INFO(request.target);
         // It says it is bob, the partner, and is not believed: the call
         // is answered, and the answer is the refusal.
         auto result = f.t.from(f.asker).to<RAuthSig>().serveSys(
             request, std::optional<std::int32_t>{}, std::optional<AccountNumber>{f.bob});
         REQUIRE(result.succeeded());
         auto reply = result.returnVal();
         REQUIRE(reply.has_value());
         if (request.target == "/pql")
         {
            REQUIRE(!reply->body.empty());
            CHECK(reply->body[0] == 0);
            refusedIn(f.read(schema, compiled, reply->body));
         }
         else
            refusedIn(parse(text(*reply)));
      }
   }
   SECTION("the partner's own session is answered at the pql door")
   {
      auto token = f.t.login(f.bob, AuthService::service);
      auto reply = f.t.post(AuthService::service, "/pql", OctetBody{body}, token);
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(!reply.body.empty());
      CHECK(reply.body[0] == 0);
      auto response = f.read(schema, compiled, reply.body);
      CHECK(!hasErrors(response));
      CHECK(at(response, {"data", "accountsByPartner", "edges"}).as_array() != nullptr);
   }
   SECTION("a request with no session is refused at the pql door, in an answer")
   {
      auto reply = f.t.post(AuthService::service, "/pql", OctetBody{body});
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(reply.contentType == "application/octet-stream");
      REQUIRE(!reply.body.empty());
      CHECK(reply.body[0] == 0);
      refusedIn(f.read(schema, compiled, reply.body));
   }
}

// A QUESTION THE SERVICE DOES NOT ANSWER IS REFUSED IN AN ANSWER, as a list
// asked by another than its partner is: the request is not aborted, the
// field is null and is named as failed, in words. These are the two other
// refusals a query of this service can meet (every other abort a query can
// reach is a fault: bytes of a row that are no row):
//   accWithKey          a text that is no public key
//   requestsForPartner  the null account as the partner
// Fails when either aborts the request, is answered in other words or is
// answered with a list; and when a text that is a public key, of a key no
// account has, is not answered with a list of no account.
TEST_CASE("auth-sig refuses a question it does not answer in an answer, not by aborting")
{
   Fixture f;
   f.store(aliceRow(f.bob));
   auto schema = f.schema();

   // What the service answers `request`, asked by nobody, read as the JSON
   // of a GraphQL response: the request is answered.
   const auto answered = [&](const std::vector<char>&   request,
                             const pql::compiled_query& compiled) -> psio::json_value
   {
      auto reply = f.t.post(AuthService::service, "/pql", OctetBody{request});
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(reply.contentType == "application/octet-stream");
      REQUIRE(!reply.body.empty());
      REQUIRE(reply.body[0] == 0);
      return f.read(schema, compiled, reply.body);
   };
   // `field` is null in `response`, and one field is named as failed, in
   // `words`.
   const auto failedWith = [&](const psio::json_value& response,
                               std::string_view        field,
                               std::string_view        words)
   {
      CHECK(at(response, {"data", field}).is_null());
      auto errors = at(response, {"errors"}).as_array();
      REQUIRE(errors != nullptr);
      REQUIRE(errors->size() == 1);
      auto message = at((*errors)[0], {"message"}).as_string();
      REQUIRE(message != nullptr);
      CHECK(*message == words);
   };

   SECTION("accWithKey: a text that is no public key")
   {
      // `text` as a string of a query's text: in quotes, with a quote, a
      // backslash and the end of a line escaped.
      const auto literal = [](std::string_view text)
      {
         std::string out = "\"";
         for (char c : text)
         {
            if (c == '"' || c == '\\')
            {
               out += '\\';
               out += c;
            }
            else if (c == '\n')
               out += "\\n";
            else
               out += c;
         }
         out += '"';
         return out;
      };
      const auto withKey = [&](std::string_view pem, pql::compiled_query& compiled)
      {
         return f.request(schema,
                          "query { accWithKey(pubkeyPem: " + literal(pem) +
                              ", first: 10) { edges { node { account } } } }",
                          compiled);
      };

      // PEM armor around bytes that are no SubjectPublicKeyInfo
      const std::vector<unsigned char> notAKey{1, 2, 3};
      const std::string                armored = psibase::pemEncode(notAKey, "PUBLIC KEY");
      const std::pair<std::string, std::string_view> refused[] = {
          {"not a key", "Expected public key"},
          {"-----BEGIN PUBLIC KEY-----", "Pem->SPKI: Expected a PEM encoded PUBLIC KEY"},
          {armored, "Pem->SPKI: not a SubjectPublicKeyInfo"},
      };
      for (const auto& [pem, words] : refused)
      {
         INFO(pem);
         pql::compiled_query compiled;
         auto                request = withKey(pem, compiled);
         failedWith(answered(request, compiled), "accWithKey", words);
      }

      // A text that is a public key is answered: of a key no account has,
      // with a list of no account.
      pql::compiled_query compiled;
      auto                request  = withKey(pemOf(someKey(0x77, 0x78)), compiled);
      auto                response = answered(request, compiled);
      CHECK(!hasErrors(response));
      auto edges = at(response, {"data", "accWithKey", "edges"}).as_array();
      REQUIRE(edges != nullptr);
      CHECK(edges->empty());
   }
   SECTION("requestsForPartner: the null account as the partner")
   {
      const std::string query =
          "query ($partner: AccountNumber!, $first: Int!) { requestsForPartner(partner: "
          "$partner, first: $first) { edges { node { account } } } }";
      pql::compiled_query compiled;
      auto                request =
          f.preparedRequest(schema, query, "{\"partner\":\"bob\",\"first\":10}", compiled);
      REQUIRE(compiled.parameters.size() == 2);
      // The request ends with the two values: the partner's number, 8
      // bytes, and the size of a page, 4. The null account is the number
      // 0: the partner's 8 bytes are made 0.
      REQUIRE(request.size() >= 12);
      REQUIRE(hex(std::span<const char>(request).subspan(request.size() - 12, 8)) ==
              hex(numberOf(f.bob)));
      std::fill(request.end() - 12, request.end() - 4, char{0});
      failedWith(answered(request, compiled), "requestsForPartner", "partner required");
   }
}

// The pages that read the record are on another origin (the supervisor's)
// and may have no session. Fails when the schema or an answer of the pql
// door, a refusal there, or the answer to a request the service does not
// take, cannot be read from another origin: a browser then gives the page
// no status and no body, only its own error.
TEST_CASE("auth-sig's pql door can be read from another origin with no session")
{
   Fixture f;
   f.store(aliceRow(f.bob));

   auto plain = f.getSchema();
   CHECK(plain.status == HttpStatus::ok);
   CHECK(header(plain, "Access-Control-Allow-Origin") == "*");
   CHECK(header(plain, "Access-Control-Expose-Headers") == "ETag");
   CHECK(plain.getHeader("Access-Control-Allow-Methods").has_value());
   CHECK(plain.getHeader("Access-Control-Allow-Headers").has_value());

   // The schema is cached by the hash of the code that publishes it
   auto code = f.t.kvGet<CodeRow>(CodeRow::db, codeKey(RAuthSig::service));
   REQUIRE(code.has_value());
   const auto tag = "\"" +
                    hex(std::span<const char>{reinterpret_cast<const char*>(code->codeHash.data()),
                                              code->codeHash.size()}) +
                    "\"";
   CHECK(header(plain, "ETag") == tag);
   auto again = f.getSchema("/pql-schema", {HttpHeader{"If-None-Match", tag}});
   CHECK(again.status == HttpStatus::notModified);
   CHECK(header(again, "Access-Control-Allow-Origin") == "*");

   auto                schema = f.schema();
   pql::compiled_query compiled;
   auto body = f.request(schema, "query { account(name: \"alice\") { owner { checker } } }", compiled);
   auto answered = f.t.post(AuthService::service, "/pql", OctetBody{body});
   CHECK(answered.status == HttpStatus::ok);
   CHECK(header(answered, "Access-Control-Allow-Origin") == "*");

   SECTION("a request that is no query is refused, readably")
   {
      auto refused = f.t.post(AuthService::service, "/pql", OctetBody{{'n', 'o', 't', ' ', 'p', 'q', 'l'}});
      CHECK(refused.status == HttpStatus::ok);
      REQUIRE(!refused.body.empty());
      CHECK(refused.body[0] != 0);
      CHECK(header(refused, "Access-Control-Allow-Origin") == "*");
   }
   SECTION("a path of the door asked the wrong way is not found, readably")
   {
      auto missing = f.t.get(AuthService::service, "/pql");
      CHECK(missing.status == HttpStatus::notFound);
      CHECK(header(missing, "Access-Control-Allow-Origin") == "*");
   }
}

// THE SCHEMA FILE. A page's queries are prepared against it at build time
// (web-apps.cmake, `psibase_page_queries ... SCHEMA <this file>`). Fails
// when the file is not, byte for byte, what the service publishes: a member
// added, renamed or retyped in the query object without the file. A run with
// PSIO_WRITE_FIXTURES=1 writes the file and fails.
TEST_CASE("auth-sig's schema file is the schema the query service publishes")
{
   Fixture f;
   auto    reply = f.getSchema();
   REQUIRE(reply.status == HttpStatus::ok);
   REQUIRE(pql::read_schema(reply.body).has_value());

   if (writing())
   {
      writeFile(schemaPath, reply.body);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << schemaPath << "; run again without it to compare");
   }
   auto file = readFile(schemaPath);
   INFO(schemaPath << " is made by a run of this test with PSIO_WRITE_FIXTURES=1");
   REQUIRE(file.has_value());
   CHECK(hex(*file) == hex(reply.body));
}

// THE VECTOR FILE. For each case: the record in the file's plain members is
// stored as the Rust build stores it, the case's query is compiled against
// the published schema and POSTed, and the request's and the answer's bytes
// are the file's. Fails when a compiled query or an answer changes by one
// byte (a member moved, a type widened, `checker` in another form), when
// the answer does not say what the plain members say, or when the file has
// no bytes for a case. A run with PSIO_WRITE_FIXTURES=1 writes the bytes
// into the file and fails.
//
// EACH CASE HAS A SECOND PAIR, `narrow`: the selection a reader of an
// account's keys asks (`key` and `checker` of the owner key, the active key
// and each replaced owner key), so that such a reader is held to bytes of
// the service and not to its own. Its text names no account. The query is
// prepared once, with the account as its parameter, and the request gives
// the account as its number; it is asked of the same stored record, after
// the case's own query. The second pair fails for what the first fails for,
// and also when its text has the account written into it, when the request
// does not end with the 8 bytes of the account's number, or when a case has
// no `narrow`.
//
// EACH CASE HAS A THIRD PAIR, `prepared`: what the case's own query selects,
// member for member and in its order, in a text that names no account. It
// is the form a reader prepares once, when it is built, and asks for any
// account (the case's own text has the account written into it, so the
// compiled query of each case is another). It is asked of the same stored
// record, after the other two. The third pair fails for what the first
// fails for, and also when its text has the account written into it, when
// the request does not end with the 8 bytes of the account's number, when
// it is compiled for other definitions than the case's own query (the
// selection differs), when its answer is not the first pair's answer byte
// for byte, or when a case has no `prepared`.
TEST_CASE("auth-sig answers the cases of record-pql.json byte for byte")
{
   auto bytes = readFile(vectorPath);
   INFO(vectorPath);
   REQUIRE(bytes.has_value());
   auto file = psio::from_ijson<File>(*bytes);
   // no record; owner and active; prior owner keys; a pending change; a key
   // stored with another hash than its type's default checker holds
   REQUIRE(file.cases.size() == 5);

   Fixture f;
   auto    schema = f.schema();

   for (auto& c : file.cases)
   {
      INFO(c.name);
      if (c.record)
      {
         REQUIRE(c.record->account == c.account);
         f.store(rowOf(*c.record));
      }
      else
         REQUIRE(!f.t.kvGet<stored::AuthRecord>(
                       DbId::service, std::tuple{AuthService::service, std::uint16_t{0},
                                                 std::uint8_t{0}, c.account})
                      .has_value());

      pql::compiled_query compiled;
      auto                request = f.request(schema, c.query, compiled);
      auto                reply   = f.t.post(AuthService::service, "/pql", OctetBody{request});
      REQUIRE(reply.status == HttpStatus::ok);
      const auto& answer = reply.body;
      REQUIRE(!answer.empty());
      REQUIRE(answer[0] == 0);

      // The answer says what the plain members say (whatever the bytes of
      // the file are, and before any are written into it).
      auto response = f.read(schema, compiled, answer);
      CHECK(!hasErrors(response));
      const auto& account = at(response, {"data", "account"});
      CHECK(account.is_null() == !c.record.has_value());
      if (c.record)
      {
         const auto& r = *c.record;
         CHECK(psio::to_ijson(at(account, {"account"})) == "\"" + r.account.str() + "\"");
         auto sameKey = [&](const psio::json_value& shown, const FileKey& key)
         {
            CHECK(psio::to_ijson(at(shown, {"checker"})) == "\"" + upper(key.checker) + "\"");
            CHECK(psio::to_ijson(at(shown, {"seq"})) == std::to_string(key.seq));
            CHECK(contains(answer, unhex(key.checker)));
            CHECK(contains(answer, unhex(key.key)));
         };
         sameKey(at(account, {"owner"}), r.owner);
         sameKey(at(account, {"active"}), r.active);
         auto priors = at(account, {"priorOwners"}).as_array();
         REQUIRE(priors != nullptr);
         REQUIRE(priors->size() == r.priorOwners.size());
         for (std::size_t i = 0; i < r.priorOwners.size(); ++i)
         {
            CHECK(psio::to_ijson(at((*priors)[i], {"checker"})) ==
                  "\"" + upper(r.priorOwners[i].checker) + "\"");
            CHECK(psio::to_ijson(at((*priors)[i], {"paused"})) ==
                  (r.priorOwners[i].paused ? "true" : "false"));
         }
         const auto& pending = at(account, {"pending"});
         CHECK(pending.is_null() == !r.pending.has_value());
         if (r.pending && r.pending->owner)
            sameKey(at(pending, {"owner"}), *r.pending->owner);
         if (r.pending && r.pending->active)
            sameKey(at(pending, {"active"}), *r.pending->active);
      }

      // THE SECOND PAIR, asked of the same record.
      {
         INFO("the case has no `narrow`: its `query` is written by hand (the text a reader of "
              "the account's keys asks, the account its variable `$name`), and its bytes are "
              "made by a run of this test with PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.narrow.has_value());
      }
      auto&               narrow = *c.narrow;
      pql::compiled_query narrowCompiled;
      auto                narrowRequest = f.preparedRequest(
          schema, narrow.query, "{\"name\":\"" + c.account.str() + "\"}", narrowCompiled);
      // The account is the query's one parameter, and it is given as its
      // number: the request ends with the number's 8 bytes.
      REQUIRE(narrowCompiled.parameters.size() == 1);
      std::vector<char> number;
      for (int i = 0; i < 8; ++i)
         number.push_back(static_cast<char>((c.account.value >> (8 * i)) & 0xff));
      REQUIRE(narrowRequest.size() >= number.size());
      CHECK(hex(std::span<const char>(narrowRequest).last(number.size())) == hex(number));

      auto narrowReply = f.t.post(AuthService::service, "/pql", OctetBody{narrowRequest});
      REQUIRE(narrowReply.status == HttpStatus::ok);
      const auto& narrowAnswer = narrowReply.body;
      REQUIRE(!narrowAnswer.empty());
      REQUIRE(narrowAnswer[0] == 0);

      // What the narrow selection can show of the plain members: each key
      // that is stored, with the hash stored with it, and both as their
      // bytes.
      auto narrowResponse = f.read(schema, narrowCompiled, narrowAnswer);
      CHECK(!hasErrors(narrowResponse));
      const auto& narrowAccount = at(narrowResponse, {"data", "account"});
      CHECK(narrowAccount.is_null() == !c.record.has_value());
      if (c.record)
      {
         const auto& r = *c.record;
         // A key is read as its wire type's text: its bytes in hex, upper case
         auto sameNarrowKey = [&](const psio::json_value& shown, const auto& key)
         {
            CHECK(psio::to_ijson(at(shown, {"checker"})) == "\"" + upper(key.checker) + "\"");
            CHECK(psio::to_ijson(at(shown, {"key"})) == "\"" + upper(key.key) + "\"");
            CHECK(contains(narrowAnswer, unhex(key.checker)));
            CHECK(contains(narrowAnswer, unhex(key.key)));
         };
         sameNarrowKey(at(narrowAccount, {"owner"}), r.owner);
         sameNarrowKey(at(narrowAccount, {"active"}), r.active);
         auto priors = at(narrowAccount, {"priorOwners"}).as_array();
         REQUIRE(priors != nullptr);
         REQUIRE(priors->size() == r.priorOwners.size());
         for (std::size_t i = 0; i < r.priorOwners.size(); ++i)
            sameNarrowKey((*priors)[i], r.priorOwners[i]);
      }

      // THE THIRD PAIR, asked of the same record.
      {
         INFO("the case has no `prepared`: its `query` is written by hand (what the case's own "
              "query selects, the account its variable `$name`), and its bytes are made by a "
              "run of this test with PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.prepared.has_value());
      }
      auto&               whole = *c.prepared;
      pql::compiled_query wholeCompiled;
      auto                wholeRequest = f.preparedRequest(
          schema, whole.query, "{\"name\":\"" + c.account.str() + "\"}", wholeCompiled);
      // The account is the query's one parameter, and it is given as its
      // number: the request ends with the number's 8 bytes.
      REQUIRE(wholeCompiled.parameters.size() == 1);
      const auto wholeNumber = numberOf(c.account);
      REQUIRE(wholeRequest.size() >= wholeNumber.size());
      CHECK(hex(std::span<const char>(wholeRequest).last(wholeNumber.size())) == hex(wholeNumber));
      // A request begins with the 8 bytes that say which definitions the
      // query was compiled for. They are those of the case's own query: the
      // two texts select the same members of the same types.
      REQUIRE(request.size() >= 8);
      REQUIRE(wholeRequest.size() >= 8);
      CHECK(hex(std::span<const char>(wholeRequest).first(8)) ==
            hex(std::span<const char>(request).first(8)));

      auto wholeReply = f.t.post(AuthService::service, "/pql", OctetBody{wholeRequest});
      REQUIRE(wholeReply.status == HttpStatus::ok);
      const auto& wholeAnswer = wholeReply.body;
      REQUIRE(!wholeAnswer.empty());
      REQUIRE(wholeAnswer[0] == 0);
      // The same selection of the same record: the same answer, to the byte.
      CHECK(hex(wholeAnswer) == hex(answer));

      if (writing())
      {
         c.request      = hex(request);
         c.answer       = hex(answer);
         narrow.request = hex(narrowRequest);
         narrow.answer  = hex(narrowAnswer);
         whole.request  = hex(wholeRequest);
         whole.answer   = hex(wholeAnswer);
      }
      else
      {
         INFO("the file has no bytes for this case: they are made by a run of this test with "
              "PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.request.has_value());
         REQUIRE(c.answer.has_value());
         CHECK(hex(request) == *c.request);
         CHECK(hex(answer) == *c.answer);
         REQUIRE(narrow.request.has_value());
         REQUIRE(narrow.answer.has_value());
         CHECK(hex(narrowRequest) == *narrow.request);
         CHECK(hex(narrowAnswer) == *narrow.answer);
         REQUIRE(whole.request.has_value());
         REQUIRE(whole.answer.has_value());
         CHECK(hex(wholeRequest) == *whole.request);
         CHECK(hex(wholeAnswer) == *whole.answer);
      }
   }

   if (writing())
   {
      auto laidOut = psio::format_json(psio::to_ijson(file), psio::json_layout{.indent = 1});
      laidOut += '\n';
      writeFile(vectorPath, laidOut);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << vectorPath << "; run again without it to compare");
   }
}

// A RECOVERY PARTNER'S TWO LISTS (`recovery` of the vector file): every
// account whose recovery partner it is (`accountsByPartner`), and those of
// them that wait for it, paused or frozen (`requestsForPartner`). Each
// account comes with its whole record and, while it is frozen, with the
// sets of new keys that wait for the partner (`recoveryRequests`: the id,
// the owner key, the active key and the time, each key with its `checker`).
//
// The records of that part are stored as the Rust build stores them, with
// the rows of the two indexes the lists are read through and the rows of
// the table of recovery requests. A case is one whole read of a list as a
// reader makes it: the query is prepared once, with the partner, the size
// of a page and the place a page starts after as its parameters, and page
// after page is asked with the partner's own session until a page says it
// is the last. The first page is given no place to start after; each later
// one is given the place the page before it ended.
//
// ANYBODY BUT THE PARTNER IS REFUSED, AND THE REFUSAL IS AN ANSWER
// (`refused` of a list): the same first page asked with the session of
// another account, and with no session, is answered (status 200, the
// bytes of an answer) with the list's field null and that one field named
// as failed, in the service's own words. The request does not end in an
// abort: a reader is handed bytes it can read, and reads no host's
// sentence for what it means.
//
// Fails when the request or the answer of a page changes by one byte, when
// a read takes another number of pages than the file has, when the pages
// do not list the accounts the file says, in its order, or do not say of
// an account what its plain members say, when `accounts` of a case is not
// what the records of the file make it, or when a case has no pages. Fails
// when a list asked by another than the partner is answered with the
// list, is not answered at all (the request aborted), is answered in
// other words or with another field named than the file says, or with any
// key of the partner's accounts in the answer; and when a refused case has
// no bytes. A run with PSIO_WRITE_FIXTURES=1 writes the pages and the
// refused cases' bytes into the file and fails.
TEST_CASE("auth-sig answers a recovery partner's lists as record-pql.json has them, byte for byte")
{
   auto bytes = readFile(vectorPath);
   INFO(vectorPath);
   REQUIRE(bytes.has_value());
   auto file = psio::from_ijson<File>(*bytes);
   {
      INFO("the file has no `recovery`: its records, its queries and its cases are written by "
           "hand, and the pages of each case are made by a run of this test with "
           "PSIO_WRITE_FIXTURES=1");
      REQUIRE(file.recovery.has_value());
   }
   auto& part = *file.recovery;
   // the accounts of a partner; those of them that wait for it
   REQUIRE(part.lists.size() == 2);

   Fixture f;
   // A list is answered to the partner's own session: every partner of a
   // case is an account that can sign in. So is every account whose session
   // asks for another's list.
   std::vector<AccountNumber> partners;
   const auto signsIn = [&](AccountNumber account)
   {
      if (account != f.asker && account != f.bob &&
          std::find(partners.begin(), partners.end(), account) == partners.end())
         partners.push_back(account);
   };
   for (const auto& list : part.lists)
   {
      for (const auto& c : list.cases)
         signsIn(c.partner);
      for (const auto& r : list.refused)
         if (r.asker)
            signsIn(*r.asker);
   }
   for (auto partner : partners)
      f.t.addAccount(partner);
   // The tester refuses a write to the chain's state while a block is being
   // built.
   f.t.finishBlock();

   storeAll(f, part);
   auto schema = f.schema();

   // The account of the part that `accounts` of a case names
   const auto heldOf = [&](AccountNumber account) -> const FileHeld&
   {
      auto found = std::find_if(part.records.begin(), part.records.end(),
                                [&](const FileHeld& h) { return h.record.account == account; });
      INFO("`accounts` names " << account.str() << ", which is none of `records`");
      REQUIRE(found != part.records.end());
      return *found;
   };

   for (auto& list : part.lists)
   {
      INFO(list.field);
      const bool waiting = list.field == "requestsForPartner";
      REQUIRE((waiting || list.field == "accountsByPartner"));

      for (auto& c : list.cases)
      {
         INFO(c.name);
         REQUIRE(c.first > 0);

         // `accounts` is what the records of the file make it: those whose
         // partner is the case's (of the waiting: whose state, as it is
         // stored, is not normal), in the order of their numbers.
         std::vector<AccountNumber> made;
         for (const auto& h : part.records)
            if (h.record.partner == c.partner &&
                (!waiting || h.record.state != AccountState::normal))
               made.push_back(h.record.account);
         std::sort(made.begin(), made.end(),
                   [](AccountNumber a, AccountNumber b) { return a.value < b.value; });
         REQUIRE(namesOf(c.accounts) == namesOf(made));

         auto token = f.t.login(c.partner, AuthService::service);

         std::vector<FilePage>      pages;
         std::vector<AccountNumber> expected = c.accounts;
         // The accounts the pages list, each as the answer has it in JSON
         std::vector<std::string> listed;
         // The JSON of the place the next page starts after. Empty: the
         // first page, which is given none.
         std::string after;
         for (;;)
         {
            INFO("page " << pages.size() + 1);
            std::string values =
                "{\"partner\":\"" + c.partner.str() + "\",\"first\":" + std::to_string(c.first);
            if (!after.empty())
               values += ",\"after\":" + after;
            values += "}";

            pql::compiled_query compiled;
            auto                request = f.preparedRequest(schema, list.query, values, compiled);
            // The partner, the size of a page and the place it starts after
            REQUIRE(compiled.parameters.size() == 3);

            auto reply = f.t.post(AuthService::service, "/pql", OctetBody{request}, token);
            REQUIRE(reply.status == HttpStatus::ok);
            const auto& answer = reply.body;
            REQUIRE(!answer.empty());
            REQUIRE(answer[0] == 0);

            // The page says of each account what its plain members say
            // (whatever the bytes of the file are, and before any are
            // written into it).
            auto response = f.read(schema, compiled, answer);
            CHECK(!hasErrors(response));
            const auto& connection = at(response, {"data", list.field});
            auto        edges      = at(connection, {"edges"}).as_array();
            REQUIRE(edges != nullptr);
            CHECK(edges->size() <= c.first);
            for (const auto& edge : *edges)
            {
               const auto& node = at(edge, {"node"});
               if (listed.size() < expected.size())
                  sameAccountAs(node, heldOf(expected[listed.size()]), answer);
               listed.push_back(psio::to_ijson(at(node, {"account"})));
            }
            pages.push_back(FilePage{hex(request), hex(answer)});

            const auto& info = at(connection, {"pageInfo"});
            auto        more = at(info, {"hasNextPage"}).as_bool();
            REQUIRE(more != nullptr);
            if (!*more)
               break;
            // A page with another after it is full, and says where it ends
            CHECK(edges->size() == c.first);
            const auto& end = at(info, {"endCursor"});
            REQUIRE(end.as_string() != nullptr);
            REQUIRE(!end.as_string()->empty());
            after = psio::to_ijson(end);
            // ... and no read has more pages than it has accounts.
            REQUIRE(pages.size() <= expected.size());
         }

         std::vector<std::string> named;
         for (auto account : expected)
            named.push_back("\"" + account.str() + "\"");
         CHECK(listed == named);

         if (writing())
            c.pages = std::move(pages);
         else
         {
            INFO("the file has no pages for this case: they are made by a run of this test "
                 "with PSIO_WRITE_FIXTURES=1");
            REQUIRE(c.pages.has_value());
            REQUIRE(c.pages->size() == pages.size());
            for (std::size_t i = 0; i < pages.size(); ++i)
            {
               INFO("page " << i + 1);
               CHECK(pages[i].request == (*c.pages)[i].request);
               CHECK(pages[i].answer == (*c.pages)[i].answer);
            }
         }
      }

      // The same question from anybody but the partner: the session of
      // another account, and no session.
      REQUIRE(list.refused.size() == 2);
      bool byAnother = false;
      bool byNobody  = false;
      for (auto& r : list.refused)
      {
         INFO(r.name);
         REQUIRE(r.first > 0);
         REQUIRE((!r.asker || *r.asker != r.partner));
         (r.asker ? byAnother : byNobody) = true;
         // The partner has accounts that the list would tell: what is
         // refused is not a list that would have been empty.
         const bool listsSome =
             std::any_of(part.records.begin(), part.records.end(),
                         [&](const FileHeld& h)
                         {
                            return h.record.partner == r.partner &&
                                   (!waiting || h.record.state != AccountState::normal);
                         });
         REQUIRE(listsSome);

         pql::compiled_query compiled;
         auto                request = f.preparedRequest(
             schema, list.query,
             "{\"partner\":\"" + r.partner.str() + "\",\"first\":" + std::to_string(r.first) + "}",
             compiled);
         REQUIRE(compiled.parameters.size() == 3);

         // Kept while the request is posted: `post` takes a view of it
         std::optional<std::string> session;
         if (r.asker)
            session = f.t.login(*r.asker, AuthService::service);
         auto reply = session
                          ? f.t.post(AuthService::service, "/pql", OctetBody{request}, *session)
                          : f.t.post(AuthService::service, "/pql", OctetBody{request});

         // The refusal is an answer: the request is not aborted.
         INFO(text(reply));
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         const auto& answer = reply.body;
         REQUIRE(!answer.empty());
         REQUIRE(answer[0] == 0);

         // The list's field is null, and it is the one field named as
         // failed, in the words the file says (whatever the bytes of the
         // file are, and before any are written into it).
         auto response = f.read(schema, compiled, answer);
         CHECK(at(response, {"data", list.field}).is_null());
         auto errors = at(response, {"errors"}).as_array();
         REQUIRE(errors != nullptr);
         REQUIRE(errors->size() == 1);
         auto message = at((*errors)[0], {"message"}).as_string();
         REQUIRE(message != nullptr);
         CHECK(*message == r.failed.message);
         auto path = at((*errors)[0], {"path"}).as_array();
         REQUIRE(path != nullptr);
         REQUIRE(path->size() == 1);
         auto key = (*path)[0].as_string();
         REQUIRE(key != nullptr);
         CHECK(*key == r.failed.at);
         CHECK(r.failed.at == list.field);
         // "You may not be told" is said in words that begin so: what a
         // reader tells apart from every other refusal.
         CHECK(r.failed.message.starts_with("permission denied"));
         // Nothing of the partner's accounts is told.
         for (const auto& h : part.records)
         {
            INFO(h.record.account.str());
            CHECK(!contains(answer, unhex(h.record.owner.key)));
            CHECK(!contains(answer, unhex(h.record.active.key)));
         }

         if (writing())
         {
            r.request = hex(request);
            r.answer  = hex(answer);
         }
         else
         {
            INFO("the file has no bytes for this case: they are made by a run of this test "
                 "with PSIO_WRITE_FIXTURES=1");
            REQUIRE(r.request.has_value());
            REQUIRE(r.answer.has_value());
            CHECK(hex(request) == *r.request);
            CHECK(hex(answer) == *r.answer);
         }
      }
      CHECK(byAnother);
      CHECK(byNobody);
   }

   if (writing())
   {
      auto laidOut = psio::format_json(psio::to_ijson(file), psio::json_layout{.indent = 1});
      laidOut += '\n';
      writeFile(vectorPath, laidOut);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << vectorPath << "; run again without it to compare");
   }
}

// AN ACCOUNT'S RECOVERY REQUESTS BY THEIR IDS, AND NOTHING ELSE OF THEM,
// in two queries of the vector file:
//   `recovery.requests`            the ids alone: what a reader asks that
//                                  is shown how many sets of new keys wait
//                                  for an account's partner and shows no
//                                  key of them
//   `recovery.recordWithRequests`  the account's whole record and, after
//                                  it, the ids (`whole`): what a reader
//                                  asks that shows the record and that
//                                  number, in ONE request
// The text names no account. A query is prepared once, with the account as
// its parameter, and is asked by nobody (no session) of the accounts of
// `recovery.records`, stored as for the partner's lists.
//
// Fails when the request or the answer of a case changes by one byte, when
// the answer lists other ids than are stored for the account, or in another
// order (two requests whose ids are not in a row: 1 and 3), when an account
// with no record is not answered as none, when `ids` of a case is not what
// `records` say, when the text has an account written into it, or when a
// case has no bytes. With the whole record it fails too when the selection
// is not the one of `prepared` of `cases` with the ids after it, or when
// the answer does not say of the record what its plain members say. A run
// with PSIO_WRITE_FIXTURES=1 writes the bytes into the file and fails.
static void answersRecoveryRequestsByIdAsTheFileHasThem(bool whole)
{
   auto bytes = readFile(vectorPath);
   INFO(vectorPath);
   REQUIRE(bytes.has_value());
   auto file = psio::from_ijson<File>(*bytes);
   {
      INFO("the file has no `recovery." << (whole ? "recordWithRequests" : "requests")
                                        << "`: its query and its cases are written by hand, and "
                                           "their bytes are made by a run of this test with "
                                           "PSIO_WRITE_FIXTURES=1");
      REQUIRE(file.recovery.has_value());
      REQUIRE((whole ? file.recovery->recordWithRequests : file.recovery->requests).has_value());
   }
   auto& part = *file.recovery;
   auto& byId = whole ? *part.recordWithRequests : *part.requests;
   // no record; a record and no request; two requests whose ids are not in
   // a row. With the whole record there is a fourth: a paused account with
   // a change that is pending (and no request), so that what is pending is
   // in the bytes a reader of the record with the ids is held to.
   REQUIRE(byId.cases.size() == (whole ? std::size_t{4} : std::size_t{3}));
   if (whole)
   {
      // The selection is the one of `prepared` of `cases`, member for
      // member and in its order, and after it the ids.
      REQUIRE(!file.cases.empty());
      REQUIRE(file.cases[0].prepared.has_value());
      const std::string      record = file.cases[0].prepared->query;
      const std::string_view end    = " } }";
      REQUIRE(record.ends_with(end));
      CHECK(byId.query ==
            record.substr(0, record.size() - end.size()) + " recoveryRequests { id } } }");
   }

   Fixture f;
   storeAll(f, part);
   auto schema = f.schema();

   for (auto& c : byId.cases)
   {
      INFO(c.name);
      // `ids` is what `records` say of the account.
      auto held = std::find_if(part.records.begin(), part.records.end(),
                               [&](const FileHeld& h) { return h.record.account == c.account; });
      if (held == part.records.end())
      {
         REQUIRE(!c.ids.has_value());
         REQUIRE(!f.t.kvGet<stored::AuthRecord>(
                       DbId::service, std::tuple{AuthService::service, std::uint16_t{0},
                                                 std::uint8_t{0}, c.account})
                      .has_value());
      }
      else
      {
         std::vector<std::uint32_t> kept;
         for (const auto& request : held->recoveryRequests)
            kept.push_back(request.id);
         REQUIRE(c.ids.has_value());
         REQUIRE(*c.ids == kept);
      }

      pql::compiled_query compiled;
      auto                request = f.preparedRequest(
          schema, byId.query, "{\"name\":\"" + c.account.str() + "\"}", compiled);
      // The account is the query's one parameter, and it is given as its
      // number: the request ends with the number's 8 bytes.
      REQUIRE(compiled.parameters.size() == 1);
      const auto number = numberOf(c.account);
      REQUIRE(request.size() >= number.size());
      CHECK(hex(std::span<const char>(request).last(number.size())) == hex(number));

      auto reply = f.t.post(AuthService::service, "/pql", OctetBody{request});
      REQUIRE(reply.status == HttpStatus::ok);
      const auto& answer = reply.body;
      REQUIRE(!answer.empty());
      REQUIRE(answer[0] == 0);

      // The answer lists the ids the file says (whatever the bytes of the
      // file are, and before any are written into it).
      auto response = f.read(schema, compiled, answer);
      CHECK(!hasErrors(response));
      const auto& account = at(response, {"data", "account"});
      CHECK(account.is_null() == !c.ids.has_value());
      if (c.ids && !account.is_null())
      {
         // The record is the one `records` has for the account.
         if (whole)
            sameRecordAs(account, held->record, answer);
         auto requests = at(account, {"recoveryRequests"}).as_array();
         REQUIRE(requests != nullptr);
         std::vector<std::string> listed;
         for (const auto& shown : *requests)
            listed.push_back(psio::to_ijson(at(shown, {"id"})));
         std::vector<std::string> said;
         for (auto id : *c.ids)
            said.push_back(std::to_string(id));
         CHECK(listed == said);
      }

      if (writing())
      {
         c.request = hex(request);
         c.answer  = hex(answer);
      }
      else
      {
         INFO("the file has no bytes for this case: they are made by a run of this test with "
              "PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.request.has_value());
         REQUIRE(c.answer.has_value());
         CHECK(hex(request) == *c.request);
         CHECK(hex(answer) == *c.answer);
      }
   }

   if (writing())
   {
      auto laidOut = psio::format_json(psio::to_ijson(file), psio::json_layout{.indent = 1});
      laidOut += '\n';
      writeFile(vectorPath, laidOut);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << vectorPath << "; run again without it to compare");
   }
}

TEST_CASE("auth-sig answers an account's recovery requests by id as record-pql.json has them")
{
   answersRecoveryRequestsByIdAsTheFileHasThem(false);
}

TEST_CASE("auth-sig answers an account's record with its requests' ids as record-pql.json has them")
{
   answersRecoveryRequestsByIdAsTheFileHasThem(true);
}
