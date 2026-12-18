#include <services/system/AuthSig.hpp>
#include <services/system/AuthSigUi.hpp>

#include <algorithm>
#include <concepts>
#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/verifier.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/Spki.hpp>
#include <services/system/StagedTx.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>

using namespace psibase;

// How authorization is decided
// ----------------------------
// Two places decide, and both must agree for a control action to happen.
//
// 1. checkAuthSys, which transact calls before each action of a transaction
//    with the transaction's claims. It decides from the strongest key the
//    claims count for, the state of the account, and the action.
//
// 2. The control actions themselves. Each looks at the claims of the
//    transaction it is running in and requires the key it needs (authority,
//    below). checkAuthSys is not the only way an action of this service can
//    come to run with an account as its sender: transact::runAs, a staged
//    transaction, or a privileged service can call it without checkAuthSys
//    having seen that action. Whatever the route, the control action runs
//    only if the transaction around it was signed with the owner key (or, for
//    pause, freeze and proposeRecovery, a replaced owner key).
//
// Indirect routes that were traced, and how each is closed:
// - transact::runAs sent by the account itself needs no further
//   authorization in transact, and could name any action. checkAuthSys
//   therefore counts transact::runAs as a control action: the active key
//   cannot send it. A service other than the account cannot runAs an
//   auth-sig account at all unless such an outer runAs allowed it, because
//   isAuthSys is false for a service that is not the account.
// - staged-tx executes an accepted transaction's actions as their senders
//   when isAuthSys says the accepters suffice. isAuthSys is false for every
//   control action (and for transact::runAs and accounts::setManager), so a
//   transaction staged and accepted with the active key cannot perform one.
// - accounts::setManager is not an action of this service, so rule 2 cannot
//   apply to it; rule 1 and isAuthSys cover the three routes above.
//
// Open
// ----
// - accounts::setManager needs the owner key but is immediate: one
//   owner-level action can move the account to another auth service and so
//   out of reach of pause and freeze. Making it a pending change means
//   accounts asking the current auth service before it changes; that is a
//   change to accounts and is not made here.

namespace SystemService
{
   namespace AuthSig
   {
      namespace
      {
         TimePointSec currentTime()
         {
            return std::chrono::time_point_cast<Seconds>(getStatus().current.time);
         }

         // The name of a key type in the words of a refusal
         const char* keyTypeName(KeyType type)
         {
            switch (type)
            {
               case KeyType::secp256k1:
                  return "secp256k1";
               case KeyType::secp256r1:
                  return "P-256";
               case KeyType::secp384r1:
                  return "P-384";
            }
            return "";
         }

         // A key is stored only with a verifier that accepts it, and only
         // if that verifier is a verify service of this chain; otherwise
         // nothing could ever authorize with it. The table of verifiers
         // (psibase/verifier.hpp) says which services may verify a type of
         // key; which of them a chain has is the chain's choice of packages.
         AuthKey resolve(KeySpec spec)
         {
            auto defaultVerifier = verifierFor(spec.key.data);
            check(defaultVerifier.has_value(), "unsupported public key");
            auto verifier = spec.verifier.value_or(*defaultVerifier);
            check(isAllowedVerifier(verifier, spec.key.data),
                  "verifier is not allowed for this type of key");
            auto code = Native::tables(KvMode::read).open<CodeTable>().get(verifier);
            if (!code || code->codeHash == Checksum256{} || !(code->flags & CodeRow::isVerify))
               abortMessage("this chain has no " + verifier.str() + " service: " +
                            keyTypeName(*verifiedKeyType(verifier)) +
                            " keys cannot be used here");
            return AuthKey{.verifier = verifier, .key = std::move(spec.key), .seq = spec.seq};
         }

         constexpr MethodNumber setActiveMethod{"setActive"};
         constexpr MethodNumber requestOwnerChangeMethod{"requestOwnerChange"};
         constexpr MethodNumber requestPartnerChangeMethod{"requestPartnerChange"};
         constexpr MethodNumber requestDelaysMethod{"requestDelays"};
         constexpr MethodNumber setKeysMethod{"setKeys"};
         constexpr MethodNumber pauseMethod{"pause"};
         constexpr MethodNumber freezeMethod{"freeze"};
         constexpr MethodNumber proposeRecoveryMethod{"proposeRecovery"};

         // The actions that change who controls the account, or could be used
         // to reach one that does. Only the owner key authorizes them (pause,
         // freeze and proposeRecovery also accept a replaced owner key).
         bool isControlAction(const ServiceMethod& action)
         {
            if (action.service == AuthSig::service)
               return action.method == setActiveMethod ||
                      action.method == requestOwnerChangeMethod ||
                      action.method == requestPartnerChangeMethod ||
                      action.method == requestDelaysMethod || action.method == setKeysMethod ||
                      action.method == pauseMethod || action.method == freezeMethod ||
                      action.method == proposeRecoveryMethod;
            if (action.service == Accounts::service)
               return action.method == MethodNumber{"setManager"} ||
                      action.method == MethodNumber{"setOwner"};
            if (action.service == Transact::service)
               return action.method == MethodNumber{"runAs"};
            // The account's code speaks as the account: setting it,
            // consenting to it and staging it are the owner key's.
            if (action.service == SetCode::service)
               return true;
            return false;
         }

         bool isMethod(const ServiceMethod& action, MethodNumber method)
         {
            return action.service == AuthSig::service && action.method == method;
         }

         enum class Role
         {
            none,
            active,
            // A replaced owner key still in the record
            prior,
            owner,
         };
         struct Authority
         {
            Role        role  = Role::none;
            std::size_t prior = 0;  // index in priorOwners, if role == prior
         };

         template <typename Key, typename Claims>
         bool claimed(const Key& key, const Claims& claims)
         {
            for (const auto& claim : claims)
            {
               AccountNumber service = claim.service;
               if (service != key.verifier)
                  continue;
               const auto& raw = claim.rawData;
               if (raw.size() == key.key.data.size() &&
                   std::memcmp(raw.data(), key.key.data.data(), raw.size()) == 0)
                  return true;
            }
            return false;
         }

         // The strongest key of the account that the claims count for. A
         // claim counts for a key only if it carries exactly that key and
         // names the verifier stored with it.
         template <typename Claims>
         Authority authority(const AuthRecord& r, const Claims& claims)
         {
            if (claimed(r.owner, claims))
               return {Role::owner, 0};
            for (std::size_t i = 0; i < r.priorOwners.size(); ++i)
               if (claimed(r.priorOwners[i], claims))
                  return {Role::prior, i};
            if (claimed(r.active, claims))
               return {Role::active, 0};
            return {};
         }

         // The claims of the transaction that the current action is part of.
         // An action that needs a particular key has none outside a transaction.
         std::vector<Claim> transactionClaims()
         {
            Actor<Transact> transact{AuthSig::service, Transact::service};
            check(transact.isTransaction(), "this action must be part of a signed transaction");
            return transact.getTransaction().claims;
         }

         // Who is told of a record's changes besides its account: its
         // recovery partner and the partner a pending change names (the
         // null account: none)
         struct Told
         {
            AccountNumber partner;
            AccountNumber pending;
         };
         Told toldOf(const AuthRecord& r)
         {
            Told result{r.partner.value_or(AccountNumber{}), AccountNumber{}};
            if (r.pending && r.pending->kind == ChangeKind::partner)
               result.pending = r.pending->partner.value_or(AccountNumber{});
            return result;
         }

         struct Loaded
         {
            AuthSig::AuthTable table;
            AuthRecord         record;  // as of now
            TimePointSec       now;
            Told               before;  // of the record as it was loaded
         };

         Loaded load(AccountNumber account, const char* missing = "account has no keys")
         {
            auto table = AuthSig{}.open<AuthSig::AuthTable>(KvMode::readWrite);
            auto row   = table.getIndex<0>().get(account);
            check(row.has_value(), missing);
            auto now = currentTime();
            Loaded result{std::move(table), effective(std::move(*row), now), now, {}};
            result.before = toldOf(result.record);
            return result;
         }

         // The sender's record and the key the transaction was signed with
         struct Own : Loaded
         {
            Authority authority;
         };
         // The record of the sender, for an action that changes it: THE
         // OWNER'S TO DO (gofractally/psibase#2593), in whichever of the
         // account's slots this service sits.
         Own loadOwn()
         {
            requireOwnerAuthority();
            Own result{load(getSender())};
            result.authority = authority(result.record, transactionClaims());
            return result;
         }

         void requireOwner(const Own& own)
         {
            check(own.authority.role == Role::owner, "this action requires the owner key");
         }
         void requireNormal(const AuthRecord& r)
         {
            check(r.state != AccountState::paused, "account is paused");
            check(r.state != AccountState::frozen, "account is frozen");
         }
         void requirePartner(const AuthRecord& r)
         {
            check(r.partner.has_value() && *r.partner == getSender(),
                  "sender is not the recovery partner of this account");
         }

         void eraseRecoveryRequests(AccountNumber account)
         {
            auto table = AuthSig{}.open<AuthSig::RecoveryTable>(KvMode::readWrite);
            std::vector<RecoveryRequest> rows;
            for (auto row : table.getIndex<0>().subindex(account))
               rows.push_back(std::move(row));
            for (auto& row : rows)
               table.remove(row);
         }

         // The UI event (gofractally/psibase#2593): an action changed the
         // record of `account`. Told to the account and to its recovery
         // partner, the one before the action and the one after it (each
         // once). Called after the rows were written.
         void changed(const AuthRecord&              r,
                      TimePointSec                   now,
                      Told                           before,
                      Change                         what,
                      std::optional<Ui::RequestNote> request = std::nullopt)
         {
            auto after = toldOf(r);
            emitUi(Ui::Changed{.account = r.account,
                               .what    = what,
                               .now     = Ui::snapshot(r, now, request)},
                   eachOnce({r.account, after.partner, after.pending, before.partner,
                             before.pending}));
         }
         void changed(const Loaded&                  a,
                      Change                         what,
                      std::optional<Ui::RequestNote> request = std::nullopt)
         {
            changed(a.record, a.now, a.before, what, request);
         }

         // A pending change pauses the account.
         void request(Own& own, PendingChange change)
         {
            requireOwner(own);
            requireNormal(own.record);
            change.requested = own.now;
            auto what        = Change::ownerChangeRequested;
            switch (change.kind)
            {
               case ChangeKind::ownerKeys:
                  break;
               case ChangeKind::partner:
                  what = Change::partnerChangeRequested;
                  break;
               case ChangeKind::delays:
                  what = Change::delaysRequested;
                  break;
            }
            own.record.pending = std::move(change);
            beginPause(own.record, own.now);
            own.table.put(own.record);
            changed(own, what);
         }

         void install(Loaded& account, AuthKey owner, AuthKey active)
         {
            auto& r  = account.record;
            r.owner  = std::move(owner);
            r.active = std::move(active);
            r.priorOwners.clear();
            r.pending.reset();
            r.state = AccountState::normal;
            r.stateSince.reset();
            r.stateUntil.reset();
            account.table.put(r);
            eraseRecoveryRequests(r.account);
            changed(account, Change::unfrozen);
         }
      }  // namespace

      bool AuthSig::checkAuthSys(uint32_t                    flags,
                                 psibase::AccountNumber      sender,
                                 ServiceMethod               action,
                                 std::vector<psibase::Claim> claims)
      {
         auto row = open<AuthTable>(KvMode::read).getIndex<0>().get(sender);
         check(row.has_value(), "sender does not have a public key");

         auto r   = effective(std::move(*row), currentTime());
         auto key = authority(r, claims);
         // An owner key, current or replaced
         bool anyOwner = key.role == Role::owner || key.role == Role::prior;

         switch (r.state)
         {
            case AccountState::normal:
               switch (key.role)
               {
                  case Role::owner:
                     return true;
                  case Role::active:
                     return !isControlAction(action);
                  case Role::prior:
                     return isMethod(action, freezeMethod) ||
                            (isMethod(action, pauseMethod) && !r.priorOwners[key.prior].paused);
                  case Role::none:
                     return false;
               }
               return false;
            case AccountState::paused:
               return anyOwner && isMethod(action, freezeMethod);
            case AccountState::frozen:
               return anyOwner && isMethod(action, proposeRecoveryMethod);
         }
         return false;
      }

      void AuthSig::canAuthUserSys(psibase::AccountNumber user)
      {
         // Anyone with keys in the AuthTable may use AuthSig
         auto row = open<AuthTable>(KvMode::read).getIndex<0>().get(user);
         check(row.has_value(), "sender does not have a public key");
      }

      void AuthSig::newAccount(psibase::AccountNumber                name,
                               KeySpec                               owner,
                               KeySpec                               active,
                               std::optional<psibase::AccountNumber> partner)
      {
         // The partner is who the caller names: the rules of requestPartnerChange.
         if (partner)
         {
            check(*partner != name, "an account cannot be its own recovery partner");
            check(to<Accounts>().exists(*partner), "recovery partner does not exist");
         }
         auto       authTable = open<AuthTable>(KvMode::readWrite);
         AuthRecord record{
             .account = name,
             .owner   = resolve(std::move(owner)),
             .active  = resolve(std::move(active)),
             .partner = partner,
         };
         authTable.put(record);
         // Aborts, and with it the record above, if the account exists.
         to<Accounts>().newAccount(name, AuthSig::service, NewAccountMode::requireNew);
         eraseRecoveryRequests(name);
         changed(record, currentTime(), Told{}, Change::keys);
      }

      void AuthSig::setKeys(KeySpec owner, KeySpec active)
      {
         auto sender = getSender();
         // The owner's to do (gofractally/psibase#2593)
         requireOwnerAuthority();
         // An account that uses this service, as its manager or as its
         // owner, changes its keys through the owner key and the pending
         // path, never by overwriting the record.
         check(to<Accounts>().getAuthOf(sender) != AuthSig::service &&
                   to<Accounts>().getOwnerOf(sender) != AuthSig::service,
               "account already uses auth-sig: use setActive or requestOwnerChange");
         auto authTable = open<AuthTable>(KvMode::readWrite);
         // (read for the event: a record that is replaced had a partner,
         // who sees the account go)
         auto now = currentTime();
         Told before;
         if (auto old = authTable.getIndex<0>().get(sender))
            before = toldOf(effective(std::move(*old), now));
         AuthRecord record{
             .account = sender,
             .owner   = resolve(std::move(owner)),
             .active  = resolve(std::move(active)),
         };
         authTable.put(record);
         eraseRecoveryRequests(sender);
         changed(record, now, before, Change::keys);
      }

      void AuthSig::setActive(KeySpec active)
      {
         auto own = loadOwn();
         requireOwner(own);
         requireNormal(own.record);
         auto next = resolve(std::move(active));
         // (the key that is there already: written, nobody told)
         bool same         = next == own.record.active;
         own.record.active = std::move(next);
         own.table.put(own.record);
         if (!same)
            changed(own, Change::active);
      }

      void AuthSig::requestOwnerChange(KeySpec owner, KeySpec active)
      {
         auto own = loadOwn();
         requireOwner(own);
         requireNormal(own.record);
         // Each change that takes effect unconfirmed leaves a replaced key
         // with a freeze window; see PROVISIONAL DEFAULTS in the header.
         check(own.record.priorOwners.size() < AuthRecord::maxPriorOwners,
               "too many owner key changes within the freeze window");
         request(own, PendingChange{
                          .kind   = ChangeKind::ownerKeys,
                          .owner  = resolve(std::move(owner)),
                          .active = resolve(std::move(active)),
                      });
      }

      void AuthSig::requestPartnerChange(std::optional<psibase::AccountNumber> partner)
      {
         auto own = loadOwn();
         if (partner)
         {
            check(*partner != own.record.account, "an account cannot be its own recovery partner");
            check(to<Accounts>().exists(*partner), "recovery partner does not exist");
         }
         request(own, PendingChange{.kind = ChangeKind::partner, .partner = partner});
      }

      void AuthSig::requestDelays(std::uint32_t pauseSeconds, std::uint32_t freezeSeconds)
      {
         auto own = loadOwn();
         check(pauseSeconds >= AuthRecord::minPauseSeconds &&
                   pauseSeconds <= AuthRecord::maxDelaySeconds,
               "pause length out of range");
         check(freezeSeconds >= AuthRecord::minFreezeSeconds &&
                   freezeSeconds <= AuthRecord::maxDelaySeconds,
               "freeze window out of range");
         request(own, PendingChange{.kind          = ChangeKind::delays,
                                    .pauseSeconds  = pauseSeconds,
                                    .freezeSeconds = freezeSeconds});
      }

      void AuthSig::pause()
      {
         auto own = loadOwn();
         requireNormal(own.record);
         if (own.authority.role == Role::prior)
         {
            auto& prior = own.record.priorOwners[own.authority.prior];
            check(!prior.paused, "a replaced owner key may pause only once");
            prior.paused = true;
         }
         else
            requireOwner(own);
         beginPause(own.record, own.now);
         own.table.put(own.record);
         changed(own, Change::paused);
      }

      void AuthSig::freeze()
      {
         auto own = loadOwn();
         check(own.authority.role == Role::owner || own.authority.role == Role::prior,
               "this action requires an owner key");
         auto& r = own.record;
         check(r.state != AccountState::frozen, "account is frozen");
         // Whatever was pending must not take effect: the freeze may be the
         // owner's answer to exactly that request.
         r.pending.reset();
         r.state      = AccountState::frozen;
         r.stateSince = own.now;
         r.stateUntil.reset();
         own.table.put(r);
         changed(own, Change::frozen);
      }

      std::uint32_t AuthSig::proposeRecovery(KeySpec owner, KeySpec active)
      {
         auto own = loadOwn();
         check(own.authority.role == Role::owner || own.authority.role == Role::prior,
               "this action requires an owner key");
         auto& r = own.record;
         check(r.state == AccountState::frozen, "account is not frozen");

         AuthKey signedBy = r.owner;
         if (own.authority.role == Role::prior)
         {
            auto& prior = r.priorOwners[own.authority.prior];
            signedBy    = AuthKey{prior.verifier, prior.key, prior.seq};
         }

         auto requests = open<RecoveryTable>(KvMode::readWrite);
         // Bounded: the oldest give way.
         std::vector<RecoveryRequest> existing;
         for (auto row : requests.getIndex<0>().subindex(r.account))
            existing.push_back(std::move(row));
         for (std::size_t i = 0; i + maxRecoveryRequests <= existing.size(); ++i)
            requests.remove(existing[i]);

         auto id = r.nextRequestId++;
         Ui::RequestNote made{id, own.now};
         requests.put(RecoveryRequest{
             .account  = r.account,
             .id       = id,
             .owner    = resolve(std::move(owner)),
             .active   = resolve(std::move(active)),
             .signedBy = std::move(signedBy),
             .time     = own.now,
         });
         own.table.put(r);
         changed(own, Change::recoveryProposed, made);
         return id;
      }

      void AuthSig::confirm(psibase::AccountNumber account)
      {
         auto a = load(account);
         requirePartner(a.record);
         check(a.record.state == AccountState::paused && a.record.pending.has_value(),
               "account has no pending change");
         applyPending(a.record, a.now, true);
         endPauseAt(a.record, a.now);
         a.table.put(a.record);
         changed(a, Change::changeConfirmed);
      }

      void AuthSig::reject(psibase::AccountNumber account)
      {
         auto a = load(account);
         requirePartner(a.record);
         check(a.record.state == AccountState::paused && a.record.pending.has_value(),
               "account has no pending change");
         a.record.pending.reset();
         endPauseAt(a.record, a.now);
         a.table.put(a.record);
         changed(a, Change::changeRejected);
      }

      void AuthSig::endPause(psibase::AccountNumber account)
      {
         auto a = load(account);
         requirePartner(a.record);
         check(a.record.state == AccountState::paused, "account is not paused");
         check(!a.record.pending.has_value(),
               "account has a pending change: confirm or reject it");
         endPauseAt(a.record, a.now);
         a.table.put(a.record);
         changed(a, Change::pauseEnded);
      }

      void AuthSig::unfreeze(psibase::AccountNumber account, std::uint32_t requestId)
      {
         auto a = load(account);
         requirePartner(a.record);
         check(a.record.state == AccountState::frozen, "account is not frozen");
         auto request =
             open<RecoveryTable>(KvMode::read).getIndex<0>().get(std::tuple(account, requestId));
         check(request.has_value(), "recovery request not found");
         install(a, std::move(request->owner), std::move(request->active));
      }

      void AuthSig::rejectRecovery(psibase::AccountNumber account, std::uint32_t requestId)
      {
         auto a = load(account);
         requirePartner(a.record);
         auto requests = open<RecoveryTable>(KvMode::readWrite);
         auto request  = requests.getIndex<0>().get(std::tuple(account, requestId));
         check(request.has_value(), "recovery request not found");
         requests.remove(*request);
         changed(a, Change::recoveryRejected, Ui::RequestNote{request->id, request->time});
      }

      void AuthSig::unfreezeWith(psibase::AccountNumber account, KeySpec owner, KeySpec active)
      {
         auto a = load(account);
         requirePartner(a.record);
         check(a.record.state == AccountState::frozen, "account is not frozen");
         install(a, resolve(std::move(owner)), resolve(std::move(active)));
      }

      void AuthSig::refresh(psibase::AccountNumber account)
      {
         auto a = load(account);
         a.table.put(a.record);
      }

      std::optional<AuthRecord> AuthSig::getRecord(psibase::AccountNumber account)
      {
         auto row = open<AuthTable>(KvMode::read).getIndex<0>().get(account);
         if (!row)
            return std::nullopt;
         return effective(std::move(*row), currentTime());
      }

      std::vector<psibase::AccountNumber> AuthSig::getDlgsSys(psibase::AccountNumber       sender,
                                                              std::optional<ServiceMethod> method)
      {
         return {};
      }

      bool AuthSig::isAuthSys(psibase::AccountNumber              sender,
                              std::vector<psibase::AccountNumber> authorizers,
                              std::optional<ServiceMethod>        method)
      {
         if (!std::ranges::contains(authorizers, sender))
            return false;
         // The sender approved, but through a route that does not say with
         // which key. That is enough for what the active key may do, and for
         // nothing else.
         if (method && isControlAction(*method))
            return false;
         auto row = open<AuthTable>(KvMode::read).getIndex<0>().get(sender);
         if (!row)
            return false;
         return effective(std::move(*row), currentTime()).state == AccountState::normal;
      }

      bool AuthSig::isRejectSys(psibase::AccountNumber              sender,
                                std::vector<psibase::AccountNumber> rejecters,
                                std::optional<ServiceMethod>        method)
      {
         return std::ranges::contains(rejecters, sender);
      }
   }  // namespace AuthSig
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::AuthSig::AuthSig)
