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
      // Who owns the sender here is the sender's owner's to change
      // (gofractally/psibase#2593), in whichever of its slots this
      // service sits.
      requireOwnerAuthority();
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
