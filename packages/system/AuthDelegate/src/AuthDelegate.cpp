#include <services/system/AuthDelegate.hpp>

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
      return authServiceOf(owner).checkAuthSys(flags, owner, std::move(action), std::move(claims));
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
         table.put(AuthDelegateRecord{.account = name, .owner = owner});
      return created;
   }

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::AuthDelegate)
