// TODO(cpp-catch-up): this C++ form lacks what the Rust form
// (../service-rs/src/lib.rs) has: `accounts::claimOwner` is a control
// action beside `accounts::setAuthServ` (isControlPattern below). Only the
// owner key sends it, and a pattern that can match it is a control pattern.
#include <services/system/AuthSig.hpp>

#include <algorithm>
#include <concepts>
#include <psibase/Table.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/verifier.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/Spki.hpp>
#include <services/system/StagedTx.hpp>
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
//   control action (and for transact::runAs and accounts::setAuthServ), so a
//   transaction staged and accepted with the active key cannot perform one.
// - accounts::setAuthServ is not an action of this service, so rule 2 cannot
//   apply to it; rule 1 and isAuthSys cover the three routes above.
//
// Open
// ----
// - accounts::setAuthServ needs the owner key but is immediate: one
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
         //
         // What is asked about may be a PATTERN (a consent: the
         // allowedActions of transact::runAs), in which no service is any
         // service and no method any method. A pattern that can match a
         // control action is one (gofractally/psibase#2666).
         //
         // (A pattern is put to isAuthSys only. checkAuthSys is asked about
         // an action that is sent, or, for a login, about no action at
         // all: that is not a pattern.)
         bool isControlPattern(const ServiceMethod& action)
         {
            if (action.service == AccountNumber{})
               return true;
            const bool any = action.method == MethodNumber{};
            if (action.service == AuthSig::service)
               return any || action.method == setActiveMethod ||
                      action.method == requestOwnerChangeMethod ||
                      action.method == requestPartnerChangeMethod ||
                      action.method == requestDelaysMethod || action.method == setKeysMethod ||
                      action.method == pauseMethod || action.method == freezeMethod ||
                      action.method == proposeRecoveryMethod;
            // TODO(cpp-catch-up): the Rust form (../service-rs/src/lib.rs,
            // `is_control_pattern`) has `setActAs` here too
            // (gofractally/psibase#3612): by it a primary account lets a
            // sub-account act as it, and who may act as the account is who
            // controls it. Only the owner key sends it there, and a staged
            // transaction the account accepted does not.
            // TODO(cpp-catch-up): and `claimOwner`
            if (action.service == Accounts::service)
               return any || action.method == MethodNumber{"setAuthServ"};
            if (action.service == Transact::service)
               return any || action.method == MethodNumber{"runAs"};
            // Who owns an account under auth-delg: sent as an account this
            // one owns, it is put to this account.
            if (action.service == AccountNumber{"auth-delg"})
               return any || action.method == MethodNumber{"setOwner"};
            // TODO(cpp-catch-up): the Rust form has three names more here
            // (gofractally/psibase#3661): `auth-multi`'s `setRecord` and
            // `setDefiner` and `auth-dyn`'s `set_mgmt`. An action by which
            // an auth service takes or replaces, on the sender's word
            // alone, the record it will go by for an account that is not
            // under it, is a control action in every other auth service's
            // list. Only the owner key sends them there.
            return false;
         }

         bool isControlAction(const ServiceMethod& action)
         {
            return action.service != AccountNumber{} && action.method != MethodNumber{} &&
                   isControlPattern(action);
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

         struct Loaded
         {
            AuthSig::AuthTable table;
            AuthRecord         record;  // as of now
            TimePointSec       now;
            // What was stored when the action began
            AuthRecord stored;
            // A pause had run out by then and no action had written it:
            // what was stored still said paused
            bool ended = false;
         };

         // A KEY OF THE ACCOUNT WAS REPLACED, or will be without another
         // action (gofractally/psibase#2671): what was approved with the
         // account's authority before does not carry over. Services that
         // remember approvals (staged-tx) count one only while the
         // account's authSequence is what it was. Accounts acts on this only
         // for an account whose auth service this is; for any other it does
         // nothing, and the change of the keys goes on.
         //
         // A SIGN-IN IS KEPT THE SAME WAY (gofractally/psibase#2817): a
         // sign-in token is the account only while the account's
         // authSequence is what it was when the token was made. So this is
         // also called where no key is replaced and the account stops
         // signing anybody in: at a freeze, and where a pause begins
         // (`pause`, and the request of any change). What makes a new
         // sign-in refused ends the ones made before.
         void keysChanged(AccountNumber account)
         {
            to<Accounts>().incAuthSeq(account);
         }
         bool sameKeys(const AuthRecord& a, const AuthRecord& b)
         {
            return a.owner == b.owner && a.active == b.active;
         }

         Loaded load(AccountNumber account, const char* missing = "account has no keys")
         {
            auto table = AuthSig{}.open<AuthSig::AuthTable>(KvMode::readWrite);
            auto row   = table.getIndex<0>().get(account);
            check(row.has_value(), missing);
            auto now    = currentTime();
            auto record = effective(*row, now);
            // An owner key change took effect by time, and this is the
            // first action to see it: it is written here, and counted.
            if (!sameKeys(*row, record))
            {
               table.put(record);
               keysChanged(account);
            }
            const bool ended = row->state != record.state;
            return Loaded{std::move(table), std::move(record), now, std::move(*row), ended};
         }

         // The sender's record and the key the transaction was signed with
         struct Own : Loaded
         {
            Authority authority;
         };
         Own loadOwn()
         {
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

         // A pending change pauses the account.
         void request(Own& own, PendingChange change)
         {
            requireOwner(own);
            requireNormal(own.record);
            change.requested   = own.now;
            own.record.pending = std::move(change);
            beginPause(own.record, own.now);
            own.table.put(own.record);
            // The account is paused from here and signs nobody in while
            // the pause lasts: what was given under its keys before ends
            // here, whatever the change is. For a change of the owner key
            // this is also the count of the new key: the owner key decided
            // the change now, and no action runs when it takes effect.
            keysChanged(own.record.account);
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
            keysChanged(r.account);
         }

         // WHAT IS STORED OF AN ACCOUNT CHANGED, AND WHO IS TOLD (the UI
         // event `Changed`, gofractally/psibase#2712). The account always.
         // Its recovery partner wherever the action changes something the
         // partner's two lists show (the accounts that name it, and those
         // of them that wait for it; an account is listed with its whole
         // record, and both lists are read by what is STORED) or what the
         // partner may act on:
         //
         //   newAccount, newNamed     the partner it names, if it names one
         //   setKeys                  the partner of a record it replaces,
         //                            if that had one (the account leaves
         //                            its list)
         //   setActive, requestOwnerChange, requestPartnerChange,
         //   requestDelays, pause, freeze, proposeRecovery, reject, endPause,
         //   unfreeze, rejectRecovery, unfreezeWith
         //                            the partner
         //   confirm                  the partner; where it made another
         //                            account the partner, that account and
         //                            then the partner before, once
         //   refresh                  nobody at all where what is stored is
         //                            as it was; else nobody else
         //   any of them that is the first to see that a pause ran out
         //                            the partner now, and the partner as
         //                            it was stored if that is another
         //                            account
         //
         // "The partner" is the one in the record as the action leaves it:
         // a partner that is only asked for (`requestPartnerChange`) is
         // told nothing until it is the partner. One event, and its readers
         // in this order: the account, the partner now, the partner before.
         //
         // `setActive` is the account's own business and tells the partner
         // all the same: the partner's list shows the account's active key,
         // and a list that shows a key which is no longer the account's is
         // a wrong fact on a page about keys. `refresh` that only writes
         // away a replaced owner key that expired tells the account alone:
         // no list showed that key any more, an answer leaves an expired
         // one out.
         //
         // `partners`: whether the partners are told. `was`, `is`: the
         // partner in what was stored when the action began, and in what
         // it leaves.
         void changed(AccountNumber                account,
                      std::optional<AccountNumber> was,
                      std::optional<AccountNumber> is,
                      bool                         partners)
         {
            std::vector<AccountNumber> told{account};
            if (partners)
            {
               if (is)
                  told.push_back(*is);
               if (was && was != is)
                  told.push_back(*was);
            }
            auto data = psio::to_pssz(Changed{.account = account});
            emitUiEvent(Changed::eventBit, told, data);
         }

         // `changed` for an account that was loaded. Whatever the action,
         // the partners are told when it is the first to see that a pause
         // ran out: with its write the account leaves the list of those
         // that wait, and a partner that was pending is the partner.
         void changed(const Loaded& a, bool partners)
         {
            changed(a.record.account, a.stored.partner, a.record.partner, partners || a.ended);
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
         createAccount(name, std::nullopt, std::move(owner), std::move(active), partner);
      }

      void AuthSig::newNamed(std::string                           name,
                             KeySpec                               owner,
                             KeySpec                               active,
                             std::optional<psibase::AccountNumber> partner)
      {
         auto id = AccountNumber{name};
         check(isAccountName(name) && id.isHashed(), "expected a hashed account name");
         createAccount(id, std::move(name), std::move(owner), std::move(active), partner);
      }

      void AuthSig::createAccount(psibase::AccountNumber                name,
                                  std::optional<std::string>             spelling,
                                  KeySpec                               owner,
                                  KeySpec                               active,
                                  std::optional<psibase::AccountNumber> partner)
      {
         // A numbered name is its base's to make: Accounts asks that the
         // sender be the base, and the sender it sees here is this service.
         // So a numbered name of this service's own would be made for
         // whoever asks. It is nobody's to make here.
         if (name.subaccount() && name.base() == AuthSig::service)
            abortMessage("Subaccounts can only be created by the primary account");
         // The partner is who the caller names: the rules of requestPartnerChange.
         if (partner)
         {
            check(*partner != name, "an account cannot be its own recovery partner");
            check(to<Accounts>().exists(*partner), "recovery partner does not exist");
         }
         auto authTable = open<AuthTable>(KvMode::readWrite);
         authTable.put(AuthRecord{
             .account = name,
             .owner   = resolve(std::move(owner)),
             .active  = resolve(std::move(active)),
             .partner = partner,
         });
         // Aborts, and with it the record above, if the account exists.
         if (spelling)
            to<Accounts>().newNamed(*spelling, AuthSig::service, NewAccountMode::requireNew);
         else
            to<Accounts>().newAccount(name, AuthSig::service, NewAccountMode::requireNew);
         eraseRecoveryRequests(name);
         changed(name, std::nullopt, partner, true);
      }

      void AuthSig::setKeys(KeySpec owner, KeySpec active)
      {
         auto sender = getSender();
         // An account that uses this service changes its keys through the
         // owner key and the pending path, never by overwriting the record.
         check(to<Accounts>().getAuthOf(sender) != AuthSig::service,
               "account already uses auth-sig: use setActive or requestOwnerChange");
         auto authTable = open<AuthTable>(KvMode::readWrite);
         // The partner of a record this replaces: one the account left
         // here when it went to another auth service.
         std::optional<AccountNumber> was;
         if (auto row = authTable.getIndex<0>().get(sender))
            was = row->partner;
         authTable.put(AuthRecord{
             .account = sender,
             .owner   = resolve(std::move(owner)),
             .active  = resolve(std::move(active)),
         });
         eraseRecoveryRequests(sender);
         changed(sender, was, std::nullopt, true);
      }

      void AuthSig::setActive(KeySpec active)
      {
         auto own = loadOwn();
         requireOwner(own);
         requireNormal(own.record);
         own.record.active = resolve(std::move(active));
         own.table.put(own.record);
         keysChanged(own.record.account);
         changed(own, true);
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
         changed(own, true);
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
         changed(own, true);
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
         changed(own, true);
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
         changed(own, true);
         beginPause(own.record, own.now);
         own.table.put(own.record);
         // A paused account signs nobody in: the sign-ins made before the
         // pause end with it, as what was approved before does.
         keysChanged(own.record.account);
      }

      void AuthSig::freeze()
      {
         auto own = loadOwn();
         check(own.authority.role == Role::owner || own.authority.role == Role::prior,
               "this action requires an owner key");
         auto& r = own.record;
         check(r.state != AccountState::frozen, "account is frozen");
         changed(own, true);
         // Whatever was pending must not take effect: the freeze may be the
         // owner's answer to exactly that request.
         r.pending.reset();
         r.state      = AccountState::frozen;
         r.stateSince = own.now;
         r.stateUntil.reset();
         own.table.put(r);
         // A frozen account signs nobody in: the sign-ins made before the
         // freeze end with it, as what was approved before does.
         keysChanged(r.account);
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
         requests.put(RecoveryRequest{
             .account  = r.account,
             .id       = id,
             .owner    = resolve(std::move(owner)),
             .active   = resolve(std::move(active)),
             .signedBy = std::move(signedBy),
             .time     = own.now,
         });
         own.table.put(r);
         changed(own, true);
         return id;
      }

      void AuthSig::confirm(psibase::AccountNumber account)
      {
         auto a = load(account);
         requirePartner(a.record);
         check(a.record.state == AccountState::paused && a.record.pending.has_value(),
               "account has no pending change");
         const auto before = a.record;
         applyPending(a.record, a.now, true);
         endPauseAt(a.record, a.now);
         a.table.put(a.record);
         if (!sameKeys(before, a.record))
            keysChanged(account);
         changed(a, true);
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
         changed(a, true);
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
         changed(a, true);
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
         changed(a, true);
      }

      void AuthSig::rejectRecovery(psibase::AccountNumber account, std::uint32_t requestId)
      {
         auto a = load(account);
         requirePartner(a.record);
         auto requests = open<RecoveryTable>(KvMode::readWrite);
         auto request  = requests.getIndex<0>().get(std::tuple(account, requestId));
         check(request.has_value(), "recovery request not found");
         requests.remove(*request);
         changed(a, true);
      }

      void AuthSig::unfreezeWith(psibase::AccountNumber account, KeySpec owner, KeySpec active)
      {
         auto a = load(account);
         requirePartner(a.record);
         check(a.record.state == AccountState::frozen, "account is not frozen");
         install(a, resolve(std::move(owner)), resolve(std::move(active)));
         changed(a, true);
      }

      void AuthSig::refresh(psibase::AccountNumber account)
      {
         auto a = load(account);
         a.table.put(a.record);
         // Nothing is said where what is stored is as it was.
         if (psio::to_pssz(a.stored) != psio::to_pssz(a.record))
            changed(a, false);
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
         if (method && isControlPattern(*method))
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
