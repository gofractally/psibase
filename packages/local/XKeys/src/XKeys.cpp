#include <services/local/XKeys.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/trace.hpp>
#include <psibase/verifier.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/Spki.hpp>
#include <services/system/Transact.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;
using namespace SystemService::AuthSig;

namespace
{
   bool isLocal(AccountNumber sender)
   {
      PSIBASE_SUBJECTIVE_TX
      {
         return Native::subjective(KvMode::read).open<CodeTable>().get(sender).has_value();
      }
      __builtin_unreachable();
   }

   using KeyList = std::vector<std::pair<Claim, PrivateKeyInfo>>;
   std::vector<Claim> getClaims(const KeyList& keyList, auto... skip)
   {
      std::vector<Claim> result;
      result.reserve(keyList.size() - sizeof...(skip));
      for (auto iter = keyList.begin(), end = keyList.end(); iter != end; ++iter)
      {
         if (((iter != skip) && ...))
         {
            result.push_back(iter->first);
         }
      }
      return result;
   }

   struct AuthItem
   {
      psibase::AccountNumber sender;
      psibase::ServiceMethod action;
      psibase::AccountNumber authService;
   };

   struct AuthChecker
   {
      AuthChecker(const std::vector<Action>& actions)
      {
         items.reserve(actions.size());
         for (const auto& action : actions)
         {
            items.push_back({action.sender,
                             {action.service, action.method},
                             to<Accounts>().getAuthOf(action.sender)});
         }
         // TODO: unique
      }
      bool checkAuth(const std::vector<Claim>& claims)
      {
         return std::ranges::all_of(items,
                                    [&](const auto& item)
                                    {
                                       return to<AuthInterface>(item.authService)
                                           .checkAuthSys(AuthInterface::readOnlyFlag, item.sender,
                                                         item.action, claims);
                                    });
      }
      std::vector<AuthItem> items;
   };
}  // namespace

SubjectPublicKeyInfo XKeys::newKey()
{
   auto sender = getSender();
   check(isLocal(sender), "service may not create keys");
   auto priv  = PrivateKeyInfo::create();
   auto pub   = getSubjectPublicKeyInfo(priv);
   auto table = open<KeyTable>();
   auto row   = KeyRow{
       .id = sha256(pub.data.data(), pub.data.size()), .owner = sender, .key = std::move(priv)};
   PSIBASE_SUBJECTIVE_TX
   {
      table.put(row);
   }
   return pub;
}

void XKeys::deleteKey(SubjectPublicKeyInfo key)
{
   auto id    = psibase::sha256(key.data.data(), key.data.size());
   auto table = open<KeyTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      auto row = table.get({getSender(), id});
      check(row && row->owner == getSender(), "Key not found");
      table.remove(*row);
   }
}

SignedTransaction XKeys::signTx(std::vector<psibase::Action> actions)
{
   return signTxFor(std::move(actions), 3);
}

SignedTransaction XKeys::signTxFor(std::vector<psibase::Action> actions, std::uint32_t seconds)
{
   check(seconds >= 1 && seconds <= hashSignAhead.count(),
         "transaction lifetime must be 1 to " + std::to_string(hashSignAhead.count()) +
             " seconds after the head block's time");
   auto sender = getSender();

   // Get available keys
   std::vector<std::pair<Claim, PrivateKeyInfo>> keys;
   PSIBASE_SUBJECTIVE_TX
   {
      keys.clear();
      for (auto row : open<KeyTable>().getIndex<0>().subindex(sender))
      {
         auto pub = getSubjectPublicKeyInfo(row.key);
         auto claim =
             Claim{.service = requireVerifierFor(pub.data),
                   .rawData = {pub.data.begin(), pub.data.end()}};
         keys.push_back({std::move(claim), std::move(row.key)});
      }
   }
   // Determine which keys are needed
   {
      auto checker = AuthChecker{actions};
      check(checker.checkAuth(getClaims(keys)), "Failed to sign transaction");
      for (auto iter = keys.begin(); iter != keys.end();)
      {
         if (checker.checkAuth(getClaims(keys, iter)))
         {
            iter = keys.erase(iter);
         }
         else
         {
            ++iter;
         }
      }
   }

   // Construct and sign transaction. Its expiration is counted from the
   // time of the HEAD block, which is also its reference block: the
   // chain's time, never this computer's clock. Transact accepts an
   // expiration at most `hashWindow` after the time of the block that
   // takes the transaction (gofractally/psibase#2512), so a clock that is
   // a few seconds off, or a chain whose blocks are behind the clock,
   // would otherwise be refused.
   auto head                            = to<Transact>().headBlock();
   auto [refBlockIndex, refBlockSuffix] = to<Transact>().headTapos();
   Transaction trx{.tapos   = {.expiration     = hashExpiration(head.time, Seconds{seconds}),
                               .refBlockSuffix = refBlockSuffix,
                               .refBlockIndex  = refBlockIndex},
                   .actions = std::move(actions),
                   .claims  = getClaims(keys)};

   SignedTransaction signedTrx{.transaction{trx}};
   auto              hash = sha256(signedTrx.transaction.data(), signedTrx.transaction.size());
   for (const auto& [_, key] : keys)
   {
      auto proof = sign(key, hash);
      signedTrx.proofs.push_back({proof.begin(), proof.end()});
   }

   return signedTrx;
}

std::vector<char> XKeys::askAs(psibase::Action action)
{
   auto sender = getSender();
   check(isLocal(sender), "only a service of this node asks as an account");
   // The keys the caller holds, as claims
   std::vector<Claim> claims;
   PSIBASE_SUBJECTIVE_TX
   {
      claims.clear();
      for (auto row : open<KeyTable>().getIndex<0>().subindex(sender))
      {
         auto pub = getSubjectPublicKeyInfo(row.key);
         claims.push_back(Claim{.service = requireVerifierFor(pub.data),
                                .rawData = {pub.data.begin(), pub.data.end()}});
      }
   }
   // An account whose auth service asks for no key is not the caller's by
   // holding none: there must be a key, and it must be the account's.
   check(!claims.empty() && AuthChecker{{action}}.checkAuth(claims),
         "the caller does not hold the keys of " + action.sender.str());
   return psibase::call(action);
}

PSIBASE_DISPATCH(XKeys)
