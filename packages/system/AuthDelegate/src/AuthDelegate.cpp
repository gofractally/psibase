// TODO(cpp-catch-up): this C++ form lacks what the Rust form
// (../service-rs/src/lib.rs) has: where it asks the auth service of an
// account's owner for a decision (`checkAuthSys`, `isAuthSys`, `actAs`) it
// asks `Accounts::getAuthOf`, where the Rust form asks who decides for the
// owner (`accounts::decider`, which is `accounts` itself while the owner is
// held).
#include <services/system/AuthDelegate.hpp>

#include <algorithm>
#include <format>
#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/StagedTx.hpp>
#include "services/system/Transact.hpp"

using namespace psibase;

namespace SystemService
{
   namespace
   {
      // The auth service of shared accounts (packages/system/MultiAuth).
      constexpr auto sharedAccounts = psibase::AccountNumber("auth-multi");
   }  // namespace

   bool AuthDelegate::checkAuthSys(std::uint32_t                flags,
                                   AccountNumber                sender,
                                   ServiceMethod                action,
                                   std::vector<Claim>           claims,
                                   std::optional<AccountNumber> signedIn)
   {
      auto owner = checkOwner(sender);

      auto _ = recurse();
      // The owner's service decides, with what a node's gateway added to
      // the question as it came: `flags` whole and the sign-in.
      return authServiceOf(owner).checkAuthSys(flags, owner, std::move(action), std::move(claims),
                                               signedIn);
   }

   void AuthDelegate::canAuthUserSys(psibase::AccountNumber user)
   {
      checkOwner(user);
   }

   std::vector<AccountNumber> AuthDelegate::getDlgsSys(psibase::AccountNumber sender)
   {
      return {checkOwner(sender)};
   }

   bool AuthDelegate::isAuthSys(psibase::AccountNumber              sender,
                                std::vector<psibase::AccountNumber> authorizers,
                                std::optional<ServiceMethod>        method)
   {
      auto owner = checkOwner(sender);
      if (std::ranges::contains(authorizers, owner))
         return true;
      // The account itself stands behind the question (it accepted a
      // staged transaction): whatever it sends is its owner's, so its
      // acceptance is its owner's acceptance, and the owner's service says
      // whether that is enough for this action
      // (gofractally/psibase#2666).
      if (!std::ranges::contains(authorizers, sender))
         return false;
      auto _ = recurse();
      return authServiceOf(owner).isAuthSys(owner, std::vector{owner}, std::move(method));
   }

   bool AuthDelegate::isRejectSys(psibase::AccountNumber              sender,
                                  std::vector<psibase::AccountNumber> rejecters)
   {
      return std::ranges::contains(rejecters, checkOwner(sender));
   }

   void AuthDelegate::setOwner(psibase::AccountNumber owner)
   {
      auto table  = open<AuthDelegateTable>();
      auto sender = getSender();
      // No ring of owners, of any length: follow the owners from `owner`;
      // the sender must not be among them. (A chain here has no ring in
      // it, since none is ever let in, so the walk ends.)
      for (auto next = std::optional{owner}; next;)
      {
         if (*next == sender)
            abortMessage("circular ownership");
         auto record = table.getIndex<0>().get(*next);
         next        = record ? std::optional{record->owner} : std::nullopt;
      }

      to<Accounts>().incAuthSeq(sender);

      table.put(AuthDelegateRecord{.account = getSender(), .owner = owner});
   }

   std::optional<psibase::AccountNumber> AuthDelegate::getOwner(psibase::AccountNumber owner)
   {
      if (auto row = open<AuthDelegateTable>(KvMode::read).getIndex<0>().get(owner))
         return row->owner;
      return std::nullopt;
   }

   psibase::AccountNumber AuthDelegate::checkOwner(psibase::AccountNumber owner)
   {
      auto result = getOwner(owner);
      check(result.has_value(), "account does not have an owning account");
      return *result;
   }

   Actor<AuthInterface> AuthDelegate::authServiceOf(psibase::AccountNumber account)
   {
      // TODO(cpp-catch-up): asks `accounts::decider`
      return Actor<AuthInterface>{service, to<Accounts>().getAuthOf(account)};
   }

   // cases to consider:
   // - the account does not exist
   // - the account exists and uses AuthDelegate with another owner
   // - the account exists and uses a different auth service
   // - the account exists and uses a different auth service but there is a record in auth delegate
   bool AuthDelegate::newAccount(psibase::AccountNumber name,
                                 psibase::AccountNumber owner,
                                 NewAccountMode         mode)
   {
      return createAccount(name, std::nullopt, owner, mode);
   }

   bool AuthDelegate::newNamed(std::string name, psibase::AccountNumber owner, NewAccountMode mode)
   {
      auto id = AccountNumber{name};
      check(isAccountName(name) && id.isHashed(), "expected a hashed account name");
      return createAccount(id, std::move(name), owner, mode);
   }

   bool AuthDelegate::createAccount(psibase::AccountNumber     name,
                                    std::optional<std::string> spelling,
                                    psibase::AccountNumber     owner,
                                    NewAccountMode             mode)
   {
      auto table = open<AuthDelegateTable>();
      if (mode == NewAccountMode::matchExisting)
      {
         auto record = table.getIndex<0>().get(name);
         if (record && record->owner != owner)
         {
            abortMessage(std::format("{} is owned by {}", name.str(), record->owner.str()));
         }
      }

      check(to<Accounts>().exists(owner), "owner account does not exist");

      bool created = spelling ? to<Accounts>().newNamed(*spelling, AuthDelegate::service, mode)
                              : to<Accounts>().newAccount(name, AuthDelegate::service, mode);
      if (created)
      {
         // A numbered name is its base's to make: Accounts asks that the
         // sender be the base (or that the base approved the name before),
         // and the sender it saw just now is this service. So a numbered
         // name of this service's own was made for whoever asked. It is
         // nobody's to make here: the account is undone with everything
         // else. (This service cannot see an approval, so an approved one
         // is refused too.)
         if (name.subaccount() && name.base() == AuthDelegate::service)
            abortMessage("Subaccounts can only be created by the primary account");
         // No ring of owners (an account may have named `name` its owner
         // before it existed).
         for (auto next = std::optional{owner}; next;)
         {
            if (*next == name)
               abortMessage("circular ownership");
            auto record = table.getIndex<0>().get(*next);
            next        = record ? std::optional{record->owner} : std::nullopt;
         }
         table.put(AuthDelegateRecord{.account = name, .owner = owner});
      }
      return created;
   }

   void AuthDelegate::actAs(psibase::AccountNumber account, std::vector<psibase::Action> actions)
   {
      auto sender = getSender();
      check(!actions.empty(), "nothing to send");
      if (actions.size() > maxActAsActions)
         abortMessage(std::format("too many actions (at most {})", maxActAsActions));
      for (const auto& action : actions)
      {
         if (action.sender != account)
            abortMessage(std::format("every action must be sent as {}", account.str()));
      }
      check(to<Transact>().isTransaction(), "this action must be part of a signed transaction");
      std::vector<Claim> claims = to<Transact>().getTransaction().claims;

      // An action sent as the account may come back to this service (its
      // owner may itself be owned; it may give the account away).
      auto _ = recurse();
      for (auto& action : actions)
      {
         // Read for each action: one before it may have changed any of it.
         auto owner = checkOwner(account);
         if (sender != owner)
            abortMessage(std::format("{} is owned by {}", account.str(), owner.str()));
         if (to<Accounts>().getAuthOf(account) != service)
            abortMessage(std::format("{} is no longer an owned account", account.str()));
         // TODO(cpp-catch-up): asks `accounts::decider`
         auto ownerAuth = to<Accounts>().getAuthOf(owner);
         // A shared account sends what its members approved in a transaction
         // that carries no key of theirs: the question below has no answer there.
         if (ownerAuth == sharedAccounts)
            abortMessage(std::format("{} is owned by the shared account {}; acting for it through "
                                     "a shared account is not built yet",
                                     account.str(), owner.str()));
         // What checkAuthSys asks for a transaction sent as the account. No
         // gateway asks here and no sign-in is passed on: the sender of
         // this action is the owner, whose own service was asked with them
         // when the transaction came in.
         if (!Actor<AuthInterface>{service, ownerAuth}.checkAuthSys(
                 0, owner, ServiceMethod{action.service, action.method}, claims, std::nullopt))
            abortMessage(std::format("the owner's authorization does not cover {}::{}",
                                     action.service.str(), action.method.str()));
         to<Transact>().runAs(std::move(action), std::vector<ServiceMethod>{});
      }
   }

   std::uint8_t AuthDelegate::mayAct(psibase::AccountNumber role, psibase::AccountNumber person)
   {
      auto owner = getOwner(role);
      if (!owner || *owner != person)
         return 0;
      if (!to<Accounts>().exists(role) || to<Accounts>().getAuthOf(role) != service)
         return 0;
      return 3;
   }

   std::vector<psibase::AccountNumber> AuthDelegate::ownedBy(psibase::AccountNumber owner,
                                                             psibase::AccountNumber from,
                                                             std::uint16_t          most)
   {
      std::vector<psibase::AccountNumber> result;
      auto limit = std::min<std::size_t>(most, maxOwnedAnswered);
      auto index =
          open<AuthDelegateTable>(KvMode::read).getIndex<1>().subindex<AccountNumber>(owner);
      for (auto it = index.lower_bound(from); it != index.end() && result.size() < limit; ++it)
         result.push_back((*it).account);
      return result;
   }

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::AuthDelegate)
