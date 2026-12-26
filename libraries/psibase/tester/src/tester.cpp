#include <psibase/tester.hpp>
#include <psibase/testerApi.hpp>

#include <psibase/Actor.hpp>
#include <psibase/block.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/package.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/version.hpp>

#include <cstring>
#include <psio/to_hex.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/XPackages.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>
#include <psibase/verifier.hpp>

#include "TestChainSchemas.hpp"

#include <algorithm>
#include <chrono>
#include <limits>

#include <fcntl.h>

#include <catch2/catch_message.hpp>

namespace psibase::tester::raw
{
   std::optional<std::uint32_t> selectedChain;
   uint32_t                     getSelectedChain()
   {
      check(!!selectedChain, "no chain is selected");
      return *selectedChain;
   }
}  // namespace psibase::tester::raw

namespace
{
   std::uint32_t numPublicChains = 0;
   struct ScopedSelectChain
   {
      ScopedSelectChain(std::uint32_t id) : saved(psibase::tester::raw::selectedChain)
      {
         psibase::tester::raw::selectedChain = id;
      }
      ~ScopedSelectChain() { psibase::tester::raw::selectedChain = saved; }
      std::optional<std::uint32_t> saved;
   };
   __wasi_oflags_t get_wasi_oflags(int flags)
   {
      __wasi_oflags_t result = 0;
      if (flags & O_CREAT)
         result |= __WASI_OFLAGS_CREAT;
      if (flags & O_EXCL)
         result |= __WASI_OFLAGS_EXCL;
      if (flags & O_TRUNC)
         result |= __WASI_OFLAGS_TRUNC;
      return result;
   }
   __wasi_rights_t get_wasi_rights(int flags)
   {
      __wasi_rights_t result = 0;
      if ((flags & O_RDONLY) == O_RDONLY || (flags & O_RDWR) == O_RDWR)
         result |= __WASI_RIGHTS_FD_READ;
      if ((flags & O_WRONLY) == O_WRONLY || (flags & O_RDWR) == O_RDWR)
         result |= __WASI_RIGHTS_FD_WRITE;
      return result;
   }

}  // namespace

using psibase::tester::raw::selectedChain;
using namespace SystemService::AuthSig;

psibase::TransactionTrace psibase::tester::pushTransaction(std::uint32_t            chain,
                                                           const SignedTransaction& signedTrx)
{
   std::vector<char> packed_trx = psio::to_pssz(signedTrx);
   auto size = tester::raw::pushTransaction(chain, packed_trx.data(), packed_trx.size());
   return psio::from_pssz<TransactionTrace>(getResult(size));
}

psibase::TransactionTrace psibase::tester::runAction(std::uint32_t chain,
                                                     RunMode       mode,
                                                     bool          head,
                                                     const Action& act)
{
   auto packedAction = psio::to_pssz(act);
   auto traceSize =
       tester::raw::runAction(chain, mode, head, packedAction.data(), packedAction.size());
   return psio::from_pssz<TransactionTrace>(psibase::getResult(traceSize));
}

psibase::TraceResult::TraceResult(TransactionTrace&& t) : _t(t) {}

bool psibase::TraceResult::succeeded()
{
   bool hasErrObj = (_t.error != std::nullopt);
   bool failed    = hasErrObj && (*_t.error) != "";
   if (failed)
   {
      UNSCOPED_INFO("transaction failed: " << *_t.error << "\n");
   }

   return !failed;
}

bool psibase::TraceResult::failed(std::string_view expected)
{
   bool failed = (_t.error != std::nullopt);
   if (!failed)
   {
      UNSCOPED_INFO("transaction succeeded, but was expected to fail");
      return false;
   }

   bool hasException = (failed && _t.error.has_value());
   if (hasException)
   {
      if (_t.error->find(expected.data()) != std::string::npos)
      {
         return true;
      }
      else
      {
         UNSCOPED_INFO("transaction was expected to fail with: \""
                       << expected << "\", but it failed with: \"" << *_t.error << "\"\n");
      }
   }

   return false;
}

void psibase::expect(TransactionTrace t, const std::string& expected, bool always_show)
{
   std::string error = t.error ? *t.error : "";
   bool bad = (expected.empty() && !error.empty()) || error.find(expected) == std::string::npos;
   if (bad || always_show)
   {
      if (tester::raw::selectedChain)
      {
         auto schemas = TestChainSchemas{};
         std::cout << prettyTrace(t, std::ref(schemas)) << "\n";
      }
      else if (t.error)
      {
         // The schemas are read from the selected chain; without one (a
         // chain that is still booting) there is only the error.
         std::cout << "error: " << *t.error << "\n";
      }
   }
   if (bad)
   {
      if (expected.empty())
         check(false, "transaction failed");
      else
         check(false, "transaction was expected to fail with " + expected);
   }
}

std::string psibase::show(bool include, TransactionTrace t)
{
   if (include || t.error)
   {
      if (tester::raw::selectedChain)
      {
         auto schemas = TestChainSchemas{};
         std::cout << prettyTrace(t, std::ref(schemas)) << "\n";
      }
      else if (t.error)
      {
         // The schemas are read from the selected chain; without one (a
         // chain that is still booting) there is only the error.
         std::cout << "error: " << *t.error << "\n";
      }
   }
   if (t.error)
      return *t.error;
   return {};
}

namespace
{
   void loadLocalServices(psibase::TestChain& self)
   {
      using namespace psibase;
      using namespace LocalService;
      auto prefix = psio::encode(psio::key{}, codePrefix());
      if (self.kvGreaterEqualRaw(DbId::nativeSubjective, prefix, prefix.size()))
         return;
      auto serviceRoot = std::getenv("PSIBASE_DATADIR");
      check(serviceRoot != nullptr, "Cannot find local service directory");
      auto                     packagesDir = std::string{serviceRoot} + "/packages";
      DirectoryRegistry        registry{packagesDir};
      std::vector<std::string> packageNames{"XDefault"};
      auto                     packages = registry.resolve(packageNames, {});
      std::vector<HttpRequest> requests;
      std::vector<HttpRequest> early_requests;
      const std::string        rootHost("", 1);
      tester::raw::checkoutSubjective(self.nativeHandle());
      for (auto& package : packages)
      {
         for (const auto& [account, header, serviceInfo] : package.services)
         {
            auto file = package.archive.getEntry(header);

            std::vector<char> module(file.uncompressedSize());
            file.read({module.data(), module.size()});
            // (the module goes into a stream as it is: the node holds a
            // node-local service's code row to the rule for stored code)
            const auto stated = notCompressed(module);

            auto    codeHash = sha256(stated.code.data(), stated.code.size());
            CodeRow codeRow{
                .codeNum  = account,
                .flags    = serviceInfo.parseFlags(),
                .codeHash = codeHash,
            };
            self.kvPut(DbId::nativeSubjective, codeRow.key(), codeRow);
            CodeByHashRow codeByHashRow{
                .codeHash     = codeHash,
                .inflatedSize = stated.inflatedSize,
                .code         = {stated.code.begin(), stated.code.end()},
            };
            self.kvPut(DbId::nativeSubjective, codeByHashRow.key(), codeByHashRow);

            if (serviceInfo.server)
            {
               HttpRequest         req{.host        = XHttp::service.str() + "." + rootHost,
                                       .method      = "POST",
                                       .target      = "/register_server",
                                       .contentType = "application/json"};
               psio::to_ijson(RegisteredServiceRow{account, *serviceInfo.server}, req.body);
               if (account == XPackages::service)
                  early_requests.push_back(std::move(req));
               else
                  requests.push_back(std::move(req));
            }
         }

         for (const auto& [account, header] : package.data)
         {
            auto file             = package.archive.getEntry(header);
            auto [path, mimeType] = package.dataFileInfo(header.filename);

            requests.push_back(HttpRequest{
                .host        = account.str() + "." + rootHost,
                .method      = "PUT",
                .target      = std::string(path),
                .contentType = std::string(mimeType),
                .body        = file.read(),
            });
         }

         requests.push_back(HttpRequest{
             .host        = XPackages::service.str() + "." + rootHost,
             .method      = "PUT",
             .target      = "/manifest/" + site_files::handleToString(package.handle),
             .contentType = "application/json",
             .body        = package.manifest(),
         });
         HttpRequest postinstall{
             .host        = XPackages::service.str() + "." + rootHost,
             .method      = "POST",
             .target      = "/postinstall",
             .contentType = "application/json",
         };
         psio::to_ijson(
             LocalPackage{
                 .name        = package.meta.name,
                 .version     = package.meta.version,
                 .description = package.meta.description,
                 .depends     = package.meta.depends,
                 .accounts    = package.meta.accounts,
                 .services    = package.meta.services,
                 .handle      = package.handle,
             },
             postinstall.body);
         requests.push_back(std::move(postinstall));
      }
      psibase::check(tester::raw::commitSubjective(self.nativeHandle()),
                     "Failed to commit changes");

      auto checkReply = [](const auto& request, const auto& reply)
      {
         if (reply.status != HttpStatus::ok)
         {
            auto message = std::format("{} {} returned {}", request.method, request.target,
                                       static_cast<std::uint16_t>(reply.status));
            if (reply.contentType.starts_with("text/"))
            {
               message += ": ";
               message.append(reply.body.data(), reply.body.size());
            }
            abortMessage(message);
         }
      };

      for (const auto& request : early_requests)
      {
         checkReply(request, self.http(request));
      }
      for (const auto& request : requests)
      {
         checkReply(request, self.http(request));
      }
   }

   void startSession(psibase::TestChain& self)
   {
      using namespace psibase;
      HostConfigRow row{std::format("psitest-{}.{}.{}", PSIBASE_VERSION_MAJOR,
                                    PSIBASE_VERSION_MINOR, PSIBASE_VERSION_PATCH),
                        R"({"host":{"hosts":["psibase.io"]}})"};

      tester::raw::checkoutSubjective(self.nativeHandle());
      self.kvPut(row.db, row.key(), row);
      psibase::check(tester::raw::commitSubjective(self.nativeHandle()),
                     "Failed to commit changes");
      transactor<LocalService::XHttp> xhttp{AccountNumber{}, LocalService::XHttp::service};
      expect(tester::runAction(self.nativeHandle(), RunMode::rpc, true, xhttp.startSession()));
   }

   psibase::SignedTransaction makeStartBlock(psibase::TimePointSec expiration)
   {
      return {.transaction{{
          .tapos   = {.expiration = expiration},
          .actions = {{
              .sender  = {},
              .service = psibase::transactionServiceNum,
              .method  = psibase::MethodNumber("startBlock"),
              .rawData = psio::to_pssz(std::tuple()),
          }},
      }}};
   }

}  // namespace

psibase::TestChain::TestChain(uint32_t chain_id, bool clone, bool pub, bool init, bool writable)
    : id{clone ? tester::raw::cloneChain(chain_id) : chain_id}, isPublicChain(pub)
{
   if (pub && numPublicChains++ == 0)
      psibase::tester::raw::selectedChain = id;
   if (init)
   {
      loadLocalServices(*this);
   }
   if (writable)
   {
      startSession(*this);
   }
}

void psibase::TestChain::unlockVault()
{
   tester::raw::testerVault(id, 1);
}

void psibase::TestChain::lockVault()
{
   tester::raw::testerVault(id, 2);
}

void psibase::TestChain::setVaultSecret(std::string_view label, std::string_view value)
{
   tester::raw::testerVaultSecret(id, label.data(), label.size(), value.data(), value.size());
}

psibase::TestChain::TestChain(const TestChain& other, bool pub)
    : TestChain{other.id, true, pub, false}
{
   status = other.status;
}

psibase::TestChain::TestChain(const DatabaseConfig& dbconfig, bool pub)
    : TestChain{tester::raw::createChain(dbconfig.hotBytes,
                                         dbconfig.warmBytes,
                                         dbconfig.coolBytes,
                                         dbconfig.coldBytes),
                false, pub}
{
}

psibase::TestChain::TestChain(uint64_t hot_bytes,
                              uint64_t warm_bytes,
                              uint64_t cool_bytes,
                              uint64_t cold_bytes)
    : TestChain(DatabaseConfig{hot_bytes, warm_bytes, cool_bytes, cold_bytes})
{
}

psibase::TestChain::TestChain(std::string_view path, int flags, const DatabaseConfig& cfg, bool pub)
    : TestChain(tester::raw::openChain(path.data(),
                                       path.size(),
                                       get_wasi_oflags(flags),
                                       get_wasi_rights(flags),
                                       &cfg),
                false,
                pub,
                (flags & (O_CREAT | O_TRUNC)) != 0,
                (get_wasi_rights(flags) & __WASI_RIGHTS_FD_WRITE) != 0)
{
}

psibase::TestChain::~TestChain()
{
   if (isPublicChain)
      --numPublicChains;
   tester::raw::destroyChain(id);
   if (selectedChain && *selectedChain == id)
      selectedChain.reset();
}

void psibase::TestChain::setAutoBlockStart(bool enable)
{
   isAutoBlockStart = enable;
}

void psibase::TestChain::setAutoRun(bool enable)
{
   isAutoRun = enable;
}

void psibase::TestChain::startBlock(int64_t skip_miliseconds)
{
   if (producing)
      finishBlock();
   // The skip is in milliseconds, as it always was, and is a whole number
   // of seconds: a block's time has no part of a second (issues 2580, 2581).
   // A part is refused here, with the rule's text, and not rounded.
   check(skip_miliseconds % 1000 == 0, "a block's time must be a whole number of seconds");
   auto time = status ? status->head->header.time : BlockTime{};
   startBlock(blockTimeFromSeconds(secondsOf(time) + 1 + skip_miliseconds / 1000));
}

void psibase::TestChain::startBlock(std::string_view time)
{
   // Read in microseconds, so that a part of a second is refused with the
   // rule's own text (and not as a text that is no time at all).
   auto tp = psio::from_rfc3339<TimePointUSec>(time);
   if (!tp)
      abortMessage("bad time");
   auto us = tp->time_since_epoch().count();
   check(us % 1'000'000 == 0, "a block's time must be a whole number of seconds");
   startBlock(blockTimeFromSeconds(us / 1'000'000));
}

void psibase::TestChain::startBlock(TimePointSec tp)
{
   startBlock(blockTimeFrom(tp));
}

void psibase::TestChain::startBlock(BlockTime tp)
{
   if (producing)
      finishBlock();

   auto producer = AccountNumber{"firstprod"};
   if (status)
   {
      auto getFirstProducer = [&](const auto& c)
      {
         if (!c.producers.empty())
         {
            producer = c.producers.front().name;
         }
      };
      if (status->consensus.next)
         std::visit(getFirstProducer, status->consensus.next->consensus.data);
      if (!status->consensus.next || status->current.commitNum < status->consensus.next->blockNum)
         std::visit(getFirstProducer, status->consensus.current.data);
   }

   auto term      = status ? status->current.term : 0;
   auto commitNum = status ? status->head.value().header.blockNum : 0;

   // Guarantee that there is a recent block for fillTapos to use.
   // (sums and differences of block times in 64 bits: the type's own are
   // unsigned)
   const std::int64_t seconds = secondsOf(tp);
   if (status && secondsOf(status->head->header.time) + 1 < seconds)
   {
      tester::raw::startBlock(id, static_cast<std::uint32_t>(seconds - 1), producer.value, term,
                              commitNum);
      expect(tester::pushTransaction(id, makeStartBlock(TimePointSec{Seconds{seconds}})));
      finishBlock();
      commitNum = status->head.value().header.blockNum;
   }
   tester::raw::startBlock(id, static_cast<std::uint32_t>(seconds), producer.value, term,
                           commitNum);
   status = kvGet<psibase::StatusRow>(psibase::StatusRow::db, psibase::statusKey());
   if (status && status->head)
   {
      expect(tester::pushTransaction(id, makeStartBlock(TimePointSec{Seconds{seconds + 1}})));
   }
   producing = true;
}

std::vector<psibase::EmittedEvent> psibase::TestChain::takeEvents()
{
   auto size = tester::raw::takeEvents(id);
   return psio::from_pssz<std::vector<EmittedEvent>>(getResult(size));
}

psibase::Checksum256 psibase::TestChain::pushStoredBlock(std::span<const char> row)
{
   auto size = tester::raw::pushStoredBlock(id, row.data(), row.size());
   auto bytes = getResult(size);
   check(bytes.size() == sizeof(Checksum256), "pushStoredBlock: the id is not 32 bytes");
   Checksum256 result;
   std::memcpy(result.data(), bytes.data(), result.size());
   status    = kvGet<StatusRow>(StatusRow::db, statusKey());
   producing = false;
   return result;
}

void psibase::TestChain::finishBlock()
{
   tester::raw::finishBlock(id);
   status    = kvGet<StatusRow>(StatusRow::db, statusKey());
   producing = false;
   if (isAutoRun)
      runAll();
}

void psibase::TestChain::setSignature(BlockNum blockNum, std::vector<char> sig)
{
   kvPut(DbId::blockProof, blockNum, std::move(sig));
   tester::raw::commitState(id);
}

namespace
{
   // The head a signer reads, refused unless it holds together (a chain
   // with no block yet has none, and names nothing)
   psibase::SigningHead checkedHead()
   {
      const auto head = SystemService::signingHead();
      psibase::check(head.headNum < psibase::firstBlock || head.namesItsBlock(),
                     "the head a signer reads does not name its block");
      return head;
   }
}  // namespace

void psibase::TestChain::fillTapos(Transaction& t, uint32_t expire_sec) const
{
   ScopedSelectChain s{id};
   t.tapos.expiration =
       (status ? std::chrono::time_point_cast<Seconds>(status->current.time) : TimePointSec{}) +
       Seconds(expire_sec);
   // The block to name, as a signer reads it from a node (SigningHead)
   t.tapos.refBlockIndex = checkedHead().refBlockIndex;
}

void psibase::TestChain::fillTaposSequenced(Transaction& t, uint32_t sequence) const
{
   ScopedSelectChain s{id};
   t.tapos.expiration    = TimePointSec{Seconds{sequence}};
   t.tapos.flags        |= Tapos::sequenced_flag;
   t.tapos.refBlockIndex = checkedHead().refBlockIndex;
}

uint32_t psibase::TestChain::nextSequence(AccountNumber account)
{
   constexpr std::int64_t most = std::numeric_limits<uint32_t>::max();
   const std::int64_t     time =
       status ? std::chrono::floor<Seconds>(status->current.time).time_since_epoch().count() : 0;
   const auto fromBlock = static_cast<uint32_t>(std::clamp<std::int64_t>(time, 1, most));
   auto&      last      = sequences[account];
   last                 = std::max(fromBlock, last == most ? last : last + 1);
   return last;
}

psibase::Transaction psibase::TestChain::makeTransaction(std::vector<Action>&& actions,
                                                         uint32_t              expire_sec) const
{
   Transaction t;
   fillTapos(t, expire_sec);
   t.actions = std::move(actions);
   return t;
}

std::optional<psibase::CodeId> psibase::TestChain::codeIdOf(AccountNumber account)
{
   const auto code = kvGet<CodeRow>(CodeRow::db, codeKey(account));
   if (!code || code->codeHash == Checksum256{})
      return std::nullopt;
   return codeId(code->codeHash);
}

psibase::Claim psibase::TestChain::keyClaim(std::span<const unsigned char> key)
{
   const AccountNumber checker = requireVerifierFor(key);
   const auto          id      = codeIdOf(checker);
   check(id.has_value(),
         "`" + checker.str() + "` holds no code on this chain: no claim is formed for its keys");
   // The id's 8 bytes where an account's number was, the first the lowest
   // (psibase/checker.hpp, `keyClaim`, for a service)
   std::uint64_t number = 0;
   for (std::size_t i = 0; i < id->size(); ++i)
      number |= std::uint64_t{(*id)[i]} << (8 * i);
   return Claim{AccountNumber{number}, std::vector<char>(key.begin(), key.end())};
}

psibase::Claim psibase::TestChain::keyClaim(std::span<const char> key)
{
   return keyClaim(std::span<const unsigned char>{
       reinterpret_cast<const unsigned char*>(key.data()), key.size()});
}

psibase::SignedTransaction psibase::TestChain::signTransaction(Transaction trx, const KeyList& keys)
{
   for (auto& [pub, priv] : keys)
      trx.claims.push_back(keyClaim(pub.data));
   // The budget for its proofs: one check of a signature for each claim,
   // in the default pair (the chain keeps none of its own yet)
   if (!trx.claims.empty())
   {
      const std::vector<std::uint64_t> needs(trx.claims.size(), claim_gas::signatureCheck);
      const auto budget = claim_gas::budget(claim_gas::defaultPair, needs);
      check(budget.has_value(), "the limit for proofs does not cover the transaction's claims");
      trx.tapos.claimBudget = *budget;
   }
   SignedTransaction signedTrx;
   signedTrx.transaction = psio::shared_pssz<Transaction>{trx};
   if (!keys.empty())
   {
      const auto hash = hashToSign(signedTrx);
      for (auto& [pub, priv] : keys)
      {
         auto proof = sign(priv, hash);
         signedTrx.proofs.push_back({proof.begin(), proof.end()});
      }
   }
   return signedTrx;
}

psibase::Checksum256 psibase::TestChain::hashToSign(const SignedTransaction& trx)
{
   const auto         id   = sha256(trx.transaction.data(), trx.transaction.size());
   const std::uint8_t slot = trx.transaction->tapos().refBlockIndex();
   const auto named        = kvGet<RecentBlockRow>(RecentBlockRow::db, recentBlockKey(slot));
   return signedHash(named ? named->blockId : noBlockId, id);
}

psibase::SignedTransaction psibase::TestChain::signLogin(Transaction trx, const KeyList& keys)
{
   for (auto& [pub, priv] : keys)
      trx.claims.push_back(keyClaim(pub.data));
   // (a sign-in reads the head for the pair only)
   if (!trx.claims.empty())
   {
      const std::vector<std::uint64_t> needs(trx.claims.size(), claim_gas::signatureCheck);
      const auto budget = claim_gas::budget(claim_gas::defaultPair, needs);
      check(budget.has_value(), "the limit for proofs does not cover the sign-in's claims");
      trx.tapos.claimBudget = *budget;
   }
   SignedTransaction signedTrx;
   signedTrx.transaction = psio::shared_pssz<Transaction>{trx};
   const auto hash =
       signedHash(noBlockId, sha256(signedTrx.transaction.data(), signedTrx.transaction.size()));
   for (auto& [pub, priv] : keys)
   {
      auto proof = sign(priv, hash);
      signedTrx.proofs.push_back({proof.begin(), proof.end()});
   }
   return signedTrx;
}

namespace
{
   struct RunTokenData
   {
      bool                 success;
      psibase::RunMode     mode;
      psibase::Action      action;
      psibase::Checksum256 context;
      PSIO_REFLECT(RunTokenData, success, mode, action, context)
   };

   psibase::Checksum256 makeRunContext(psibase::TestChain&                      chain,
                                       psibase::RunMode                         mode,
                                       const std::optional<psibase::StatusRow>& status)
   {
      using namespace psibase;
      if (mode == RunMode::verify)
      {
         std::vector<BlockHeaderAuthAccount> result;
         if (status)
         {
            auto& consensus = status->consensus.next ? status->consensus.next->consensus
                                                     : status->consensus.current;
            for (auto service : consensus.services)
            {
               // Only whether the row exists matters. Reading it through kvGet
               // would copy the verifier's whole wasm into this module.
               auto key = psio::encode(
                   psio::key{},
                   codeByHashKey(service.codeHash, service.vmType, service.vmVersion));
               if (tester::raw::kvGet(chain.nativeHandle(), CodeByHashRow::db, key.data(),
                                      key.size()) != -1)
               {
                  result.push_back(service);
               }
            }
         }
         return sha256(result);
      }
      else
      {
         return Checksum256{};
      }
   }

   std::vector<std::optional<RunTokenData>> getRunTokens(psibase::TestChain&               chain,
                                                         const psibase::SignedTransaction& trx)
   {
      using namespace psibase;
      std::vector<std::optional<RunTokenData>> tokens;
      if (trx.proofs.empty())
         return tokens;
      if (auto row = chain.kvGet<NotifyRow>(DbId::nativeSubjective,
                                            notifyKey(NotifyType::preverifyTransaction)))
      {
         for (auto& act : row->actions)
         {
            check(act.sender == AccountNumber{} && act.rawData.empty(),
                  "Invalid preverifyTransaction callback");
            act.rawData = psio::to_pssz(std::tuple(trx));
            auto trace  = tester::runAction(chain.nativeHandle(), RunMode::callback, false, act);
            if (trace.error)
               abortMessage("preverify failed: " + *trace.error);
            check(trace.actionTraces.size() == 1, "Wrong number of action traces");
            if (auto result = psio::from_pssz<std::optional<std::vector<std::optional<RunToken>>>>(
                    trace.actionTraces.front().rawRetval))
            {
               for (const auto& token : *result)
               {
                  if (token)
                  {
                     tokens.push_back(psio::from_pssz<RunTokenData>(*token));
                  }
                  else
                  {
                     tokens.emplace_back();
                  }
               }
               break;
            }
         }
      }
      tokens.resize(trx.proofs.size());
      return tokens;
   }

   void callRejectTransaction(psibase::TestChain&              chain,
                              const psibase::Checksum256&      id,
                              const psibase::TransactionTrace& trace)
   {
      using namespace psibase;
      if (auto row = chain.kvGet<NotifyRow>(DbId::native, notifyKey(NotifyType::rejectTransaction)))
      {
         for (auto& act : row->actions)
         {
            check(act.sender == AccountNumber{} && act.rawData.empty(),
                  "Invalid rejectTransaction callback");
            act.rawData = psio::to_pssz(std::tie(id, trace));
            auto trace  = tester::runAction(chain.nativeHandle(), RunMode::callback, false, act);
            if (trace.error)
               abortMessage("onTransaction failed: " + *trace.error);
         }
      }
   }

   psibase::TransactionTrace verifySignatures(psibase::TestChain&                      chain,
                                              const std::optional<psibase::StatusRow>& status,
                                              const psibase::SignedTransaction&        trx)
   {
      using namespace psibase;
      auto trxId  = sha256(trx.transaction.data(), trx.transaction.size());
      auto claims = trx.transaction->claims();
      if (trx.proofs.size() != claims.size())
      {
         return TransactionTrace{.error = "proofs and claims must have same size"};
      }
      // What verify code is handed, as a node hands it
      // (BlockContext::signedHashOf): the hash with the id of the block
      // at the transaction's slot of the record of recent blocks. No row
      // there: refused, with the node's text.
      Checksum256 handed{};
      if (claims.size() != 0)
      {
         const std::uint8_t slot  = trx.transaction->tapos().refBlockIndex();
         const auto         named = chain.kvGet<RecentBlockRow>(RecentBlockRow::db,
                                                               recentBlockKey(slot));
         if (!named)
            return TransactionTrace{.error = std::string{namesNoBlock}};
         handed = signedHash(named->blockId, trxId);
      }
      auto tokens        = getRunTokens(chain, trx);
      // Computed on first use: it looks up every verify service's code, and a
      // transaction without a matching token (or without claims) never needs it.
      std::optional<Checksum256> verifyContext;
      auto                       matchesContext = [&](const Checksum256& context)
      {
         if (!verifyContext)
            verifyContext = makeRunContext(chain, RunMode::verify, status);
         return context == *verifyContext;
      };
      for (auto&& [claim, proof, token] : std::views::zip(claims, trx.proofs, tokens))
      {
         VerifyArgs args{handed, claim.unpack(), proof};
         Action     act{.sender  = AccountNumber{},
                        .service = claim.service(),
                        .method  = MethodNumber("verifySys"),
                        .rawData = psio::to_pssz(args)};
         if (token && token->success && token->mode == RunMode::verify && token->action == act &&
             matchesContext(token->context))
         {
            // skip execution
         }
         else
         {
            auto trace = tester::runAction(chain.nativeHandle(), RunMode::verify, true, act);
            if (trace.error)
            {
               // We're not running pushTransaction, so we need
               // to run the failure callback ourselves.
               callRejectTransaction(chain, trxId, trace);
               return trace;
            }
         }
      }
      return {};
   }
}  // namespace

[[nodiscard]] psibase::TransactionTrace psibase::TestChain::pushTransaction(
    const SignedTransaction& signedTrx)
{
   if (!producing)
      startBlock();
   if (auto trace = verifySignatures(*this, status, signedTrx); trace.error)
   {
      return trace;
   }
   return tester::pushTransaction(id, signedTrx);
}

[[nodiscard]] psibase::TransactionTrace psibase::TestChain::pushTransaction(Transaction    trx,
                                                                            const KeyList& keys)
{
   return pushTransaction(signTransaction(std::move(trx), keys));
}

void psibase::TestChain::pushBlock(const SignedBlock& block)
{
   auto& header = block.block.header;
   tester::raw::getFork(id, block.block.header.previous);
   tester::raw::startBlock(id, static_cast<std::uint32_t>(secondsOf(header.time)),
                           header.producer.value, header.term, header.commitNum);
   status    = kvGet<psibase::StatusRow>(psibase::StatusRow::db, psibase::statusKey());
   producing = true;
   for (std::size_t i = 0; i < block.block.transactions.size(); ++i)
   {
      expect(pushTransaction(block.block.signedTransaction(i)));
   }
   finishBlock();
   BlockInfo info{header};
   if (info.blockId != status->head->blockId)
   {
      abortMessage(std::format("block header does not match: {} != {}", psio::to_ijson(info.header),
                               psio::to_ijson(status->head->header)));
   }
}

std::optional<psibase::TransactionTrace> psibase::TestChain::pushNextTransaction()
{
   if (auto row = kvGet<NotifyRow>(DbId::nativeSubjective, notifyKey(NotifyType::nextTransaction)))
   {
      for (auto& act : row->actions)
      {
         check(act.sender == AccountNumber{} && act.rawData.empty(),
               "Invalid nextTransaction callback");
         act.rawData = psio::to_pssz(std::tuple());
         auto trace  = tester::runAction(id, RunMode::callback, false, act);
         if (trace.error)
            abortMessage("nextTransaction failed:\n" + prettyTrace(trace));
         check(trace.actionTraces.size() == 1, "Wrong number of action traces");
         if (auto tx = psio::from_pssz<std::optional<SignedTransaction>>(
                 trace.actionTraces.front().rawRetval))
         {
            return pushTransaction(*tx);
         }
      }
   }
   return {};
}

bool psibase::TestChain::runQueueItem()
{
   if (auto row = kvGreaterEqual<RunRow>(RunRow::db, runPrefix(), psio::key_size(runPrefix())))
   {
      auto trace = tester::runAction(id, row->mode, true, row->action);
      auto token = psio::to_pssz(RunTokenData{!trace.error, row->mode, row->action,
                                              makeRunContext(*this, row->mode, status)});
      // The continuation takes an optional token (RTransact::onVerify), as
      // psinode packs it (BlockContext::callRun).
      auto continuationArgs = psio::to_pssz(
          std::tuple(row->id, std::move(trace), std::optional<RunToken>{std::move(token)}));
      auto continuation      = Action{.service = row->continuation.service,
                                      .method  = row->continuation.method,
                                      .rawData = std::move(continuationArgs)};
      auto continuationTrace = tester::runAction(id, RunMode::rpc, true, continuation);
      if (continuationTrace.error)
         abortMessage("Continuation failed: " + *continuationTrace.error);
      return true;
   }
   else
   {
      return false;
   }
}

void psibase::TestChain::runAll()
{
   while (pushNextTransaction() || runQueueItem())
   {
   }
}

psibase::AsyncHttpReply psibase::TestChain::asyncHttp(const HttpRequest& request)
{
   if (producing && isAutoBlockStart)
      finishBlock();

   std::vector<char> packed_request = psio::to_pssz(request);
   auto fd = tester::raw::httpRequest(id, packed_request.data(), packed_request.size());
   if (isAutoRun)
      runAll();

   return AsyncHttpReply{fd};
}

std::optional<psibase::HttpReply> psibase::AsyncHttpReply::poll()
{
   std::size_t size;
   if (auto err = tester::raw::socketRecv(fd, &size))
   {
      if (err == EAGAIN)
      {
         return {};
      }
      else
      {
         abortMessage("Could not read response: " + std::to_string(err));
      }
   }

   fd = -1;
   return psio::from_pssz<HttpReply>(getResult(size));
}

psibase::HttpReply psibase::TestChain::http(const HttpRequest& request)
{
   return asyncHttp(request).get();
}

psibase::HttpClient psibase::TestChain::http(AccountNumber account, std::vector<HttpHeader> headers)
{
   return {*this, account, std::move(headers)};
}
psibase::HttpClient psibase::TestChain::http(std::vector<HttpHeader> headers)
{
   return {*this, {}, std::move(headers)};
}

namespace
{
   struct LoginInterface
   {
      void loginSys(std::string rootHost, std::uint32_t nonce) {}
   };
   PSIO_REFLECT(LoginInterface, method(loginSys, rootHost, nonce))
}  // namespace

std::string psibase::TestChain::login(AccountNumber user, AccountNumber service)
{
   transactor<LoginInterface> loginTransactor{user, service};
   Tapos             tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                             std::chrono::system_clock::now()) +
                                         std::chrono::seconds(10),
                           .flags      = Tapos::do_not_broadcast_flag};
   // (the number tells two sign-ins of one second apart)
   static std::uint32_t nonce = 0;
   Transaction trx{.tapos = tapos, .actions = {loginTransactor.loginSys("psibase.io", ++nonce)}};
   SignedTransaction strx{psio::shared_pssz<Transaction>{trx}};
   auto reply = post<SystemService::LoginReply>(SystemService::Transact::service, "/login",
                                                PsszBody{std::move(strx)});
   return reply.access_token;
}

std::optional<std::vector<char>> psibase::TestChain::kvGetRaw(psibase::DbId      db,
                                                              std::span<const char> key)
{
   auto size = tester::raw::kvGet(id, db, key.data(), key.size());
   if (size == -1)
      return std::nullopt;
   return psibase::getResult(size);
}

// For tester programs (psibase/storedCode.hpp): the tester is asked, and
// answers with the one decoder. The outcome is the native function's.
std::uint32_t psibase::inflatedSizeOfHeaderCode(std::span<const std::uint8_t> code)
{
   const auto size = tester::raw::testerCodeInflatedSize(reinterpret_cast<const char*>(code.data()),
                                                   code.size());
   if (size < 0)
   {
      // (the tester left the text for why)
      char       text[256];
      const auto length = tester::raw::getResult(text, sizeof(text), 0);
      check(false, "Wrong code: " + std::string{text, std::min<std::size_t>(length, sizeof(text))});
   }
   return static_cast<std::uint32_t>(size);
}

// The same, with nothing where the code is not code: the tester's -1.
std::optional<std::uint32_t> psibase::inflatedSizeOfHeaderCodeOrNone(
    std::span<const std::uint8_t> code)
{
   const auto size = tester::raw::testerCodeInflatedSize(reinterpret_cast<const char*>(code.data()),
                                                   code.size());
   if (size < 0)
      return std::nullopt;
   return static_cast<std::uint32_t>(size);
}

std::optional<std::vector<char>> psibase::TestChain::kvGreaterEqualRaw(DbId               db,
                                                                       std::span<const char> key,
                                                                       uint32_t matchKeySize)
{
   auto size = tester::raw::kvGreaterEqual(id, db, key.data(), key.size(), matchKeySize);
   if (size == -1)
      return std::nullopt;
   return psibase::getResult(size);
}

void psibase::TestChain::kvPutRaw(DbId db, std::span<const char> key, std::span<const char> value)
{
   tester::raw::kvPut(id, db, key.data(), key.size(), value.data(), value.size());
}
