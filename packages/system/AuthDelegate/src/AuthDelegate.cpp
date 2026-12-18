#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthDelegateUi.hpp>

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

   bool AuthDelegate::checkAuthSys(std::uint32_t      flags,
                                   AccountNumber      sender,
                                   ServiceMethod      action,
                                   std::vector<Claim> claims)
   {
      auto owner = checkOwner(sender);

      auto _ = recurse();
      // FORWARDING KEEPS THE LEVEL (gofractally/psibase#2593): the owning
      // account is asked as the transaction service asks an account.
      //
      // Asked as an owner: the owning account's owner, as an owner (its
      // manager, where it set no owner).
      if (flags & AuthInterface::ownerFlag)
      {
         return Actor<AuthInterface>{service, to<Accounts>().getOwnerOf(owner)}.checkAuthSys(
             flags, owner, std::move(action), std::move(claims));
      }
      // Asked as a manager: the owning account's manager; only after its
      // no, the owning account's owner, if it set one, as an owner.
      if (authServiceOf(owner).checkAuthSys(flags, owner, action, claims))
         return true;
      if (auto ownersOwner = to<Accounts>().getOwnerRow(owner))
      {
         return Actor<AuthInterface>{service, *ownersOwner}.checkAuthSys(
             flags | AuthInterface::ownerFlag, owner, std::move(action), std::move(claims));
      }
      return false;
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
                                std::vector<psibase::AccountNumber> authorizers)
   {
      return std::ranges::contains(authorizers, checkOwner(sender));
   }

   bool AuthDelegate::isRejectSys(psibase::AccountNumber              sender,
                                  std::vector<psibase::AccountNumber> rejecters)
   {
      return std::ranges::contains(rejecters, checkOwner(sender));
   }

   void AuthDelegate::setOwner(psibase::AccountNumber owner)
   {
      auto table  = open<AuthDelegateTable>();
      auto record = table.getIndex<0>().get(owner);
      auto sender = getSender();
      if (sender == owner || record && record->owner == sender)
      {
         abortMessage("circular ownership");
      }

      to<Accounts>().incAuthSeq(sender);

      // (read for the event: the owner that sees the account go)
      auto before = table.getIndex<0>().get(sender);
      table.put(AuthDelegateRecord{.account = sender, .owner = owner});
      // (the owner it has already: counted, nobody told)
      if (!before || before->owner != owner)
         emitUi(AuthDelegateUi::OwnerSet{.account = sender, .owner = owner},
                eachOnce({sender, owner, before ? before->owner : AccountNumber{}}));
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

      bool created = to<Accounts>().newAccount(name, AuthDelegate::service, mode);
      if (created)
      {
         table.put(AuthDelegateRecord{.account = name, .owner = owner});
         // (an account that did not exist had no row)
         emitUi(AuthDelegateUi::OwnerSet{.account = name, .owner = owner},
                eachOnce({name, owner}));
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
         auto ownerAuth = to<Accounts>().getAuthOf(owner);
         // A shared account sends what its members approved in a transaction
         // that carries no key of theirs: the question below has no answer there.
         if (ownerAuth == sharedAccounts)
            abortMessage(std::format("{} is owned by the shared account {}; acting for it through "
                                     "a shared account is not built yet",
                                     account.str(), owner.str()));
         // What checkAuthSys asks for a transaction sent as the account.
         if (!Actor<AuthInterface>{service, ownerAuth}.checkAuthSys(
                 0, owner, ServiceMethod{action.service, action.method}, claims))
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
