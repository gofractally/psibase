#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/StagedTx.hpp>
#include <services/system/Transact.hpp>

#include <psibase/dispatch.hpp>

#include <algorithm>
#include <cstdio>
#include <string>

static constexpr bool enable_print = false;

using namespace psibase;

namespace SystemService
{
   namespace
   {
      // Refuses more host data than an account has
      void checkSize(const std::vector<char>& data)
      {
         if (data.size() > AuthAny::maxHostData)
            abortMessage("host data is at most " + std::to_string(AuthAny::maxHostData) +
                         " bytes");
      }
   }  // namespace

   bool AuthAny::checkAuthSys(uint32_t                     flags,
                              AccountNumber                sender,
                              ServiceMethod                action,
                              std::vector<Claim>           claims,
                              std::optional<AccountNumber> signedIn)
   {
      if (enable_print)
         std::printf("checkAuthSys\n");
      // A block, a transaction received from another node: yes, and
      // nothing is read.
      if (!(flags & AuthInterface::gatewayFlag))
         return true;
      // The one read: an account with no host data is open, as before.
      if (!open<HostTable>(KvMode::read).getIndex<0>().get(sender))
         return true;
      // A node's gateway asks about an account that is left to its host:
      // only the account's own sign-in. No sign-in and another account's
      // are a no.
      return signedIn == sender;
   }

   void AuthAny::canAuthUserSys(AccountNumber user)
   {
      if (enable_print)
         std::printf("canAuthUserSys\n");
   }

   std::vector<AccountNumber> AuthAny::getDlgsSys(AccountNumber sender)
   {
      if (enable_print)
         std::printf("getDlgsSys\n");
      return {};
   }

   bool AuthAny::isAuthSys(AccountNumber sender, std::vector<AccountNumber> authorizers)
   {
      if (enable_print)
         std::printf("isAuthSys\n");

      return std::ranges::contains(authorizers, sender);
   }

   bool AuthAny::isRejectSys(AccountNumber sender, std::vector<AccountNumber> rejecters)
   {
      if (enable_print)
         std::printf("isRejectSys\n");

      return std::ranges::contains(rejecters, sender);
   }

   void AuthAny::setHost(std::vector<char> data)
   {
      auto sender = getSender();
      checkSize(data);
      auto table = open<HostTable>();
      if (data.empty())
         table.erase(sender);
      else
         table.put(HostRecord{.account = sender, .data = std::move(data)});
      // On every call that is not refused, also one that changed nothing:
      // the account's number moves, as it does when a key is replaced, and
      // a sign-in made before is no longer the account. Accounts acts on
      // this only for an account whose auth service this is.
      to<Accounts>().incAuthSeq(sender);
   }

   void AuthAny::newAccount(AccountNumber name, std::vector<char> data)
   {
      createAccount(name, std::nullopt, std::move(data));
   }

   void AuthAny::newNamed(std::string name, std::vector<char> data)
   {
      // (the number first, zero for a spelling that cannot be read, then
      // the one check of the spelling: the order of the Rust form)
      auto id = AccountNumber{name};
      check(isAccountName(name) && id.isHashed(), "expected a hashed account name");
      createAccount(id, std::move(name), std::move(data));
   }

   void AuthAny::createAccount(AccountNumber              name,
                               std::optional<std::string> spelling,
                               std::vector<char>          data)
   {
      // A numbered name is its base's to make: Accounts asks that the
      // sender be the base, and the sender it sees here is this service.
      // So a numbered name of this service's own would be made for whoever
      // asks. It is nobody's to make here.
      if (name.subaccount() && name.base() == AuthAny::service)
         abortMessage("Subaccounts can only be created by the primary account");
      if (data.empty())
         abortMessage("no host data: an account made here is left to its host");
      checkSize(data);
      open<HostTable>().put(HostRecord{.account = name, .data = std::move(data)});
      // Aborts, and with it the row above, if the account exists.
      if (spelling)
         to<Accounts>().newNamed(*spelling, AuthAny::service, NewAccountMode::requireNew);
      else
         to<Accounts>().newAccount(name, AuthAny::service, NewAccountMode::requireNew);
   }

   std::optional<std::vector<char>> AuthAny::getHost(AccountNumber account)
   {
      if (auto row = open<HostTable>(KvMode::read).getIndex<0>().get(account))
         return std::move(row->data);
      return std::nullopt;
   }
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::AuthAny)
