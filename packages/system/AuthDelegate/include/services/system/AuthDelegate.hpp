#pragma once

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/block.hpp>
#include <psio/reflect.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/Transact.hpp>
#include <vector>

namespace SystemService
{

   struct AuthDelegateRecord
   {
      psibase::AccountNumber account;
      psibase::AccountNumber owner;

      using Secondary =
          psibase::CompositeKey<&AuthDelegateRecord::owner, &AuthDelegateRecord::account>;
   };
   PSIO_REFLECT(AuthDelegateRecord, account, owner)
   using AuthDelegateTable = psibase::
       Table<AuthDelegateRecord, &AuthDelegateRecord::account, AuthDelegateRecord::Secondary{}>;
   PSIO_REFLECT_TYPENAME(AuthDelegateTable)

   /// The `auth-delegate` service is an auth service that can be used to authenticate actions for accounts.
   ///
   /// Any account using this auth service must store in this service the name of
   /// the other account that owns it.
   class AuthDelegate : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("auth-delg");
      using Tables                  = psibase::ServiceTables<AuthDelegateTable>;

      /// This is an implementation of the standard auth service interface defined in [SystemService::AuthInterface]
      ///
      /// This action is automatically called by `transact` when an account using this auth service submits a
      /// transaction.
      ///
      /// This action forwards verification to the owning account
      bool checkAuthSys(std::uint32_t               flags,
                        psibase::AccountNumber      sender,
                        ServiceMethod               action,
                        std::vector<psibase::Claim> claims);

      /// This is an implementation of the standard auth service interface defined in [SystemService::AuthInterface]
      ///
      /// This action is automatically called by `accounts` when an account is configured to use this auth service.
      ///
      /// Verifies that a particular user is allowed to use a particular auth service.
      ///
      /// This action allows any user who has already set an owning account with `AuthDelegate::setOwner`.
      void canAuthUserSys(psibase::AccountNumber user);

      /// Get the accounts this auth service delegates authority to for a sender.
      std::vector<psibase::AccountNumber> getDlgsSys(psibase::AccountNumber sender);

      /// Check whether a specified set of authorizer accounts are sufficient to authorize sending a
      /// transaction from a specified sender.
      ///
      /// * `sender`: The sender account for the transaction potentially being authorized.
      /// * `authorizers`: The set of accounts that have already authorized the execution of the transaction.
      ///
      /// Returns:
      /// * `true`: If the sender's owner is among the authorizers
      /// * `false`: Otherwise
      bool isAuthSys(psibase::AccountNumber              sender,
                     std::vector<psibase::AccountNumber> authorizers);

      /// Check whether a specified set of rejecter accounts are sufficient to reject (cancel) a
      /// transaction from a specified sender.
      ///
      /// * `sender`: The sender account for the transaction potentially being rejected.
      /// * `rejecters`: The set of accounts that have already authorized the rejection of the
      ///               transaction.
      ///
      /// Returns:
      /// * `true`: If the sender's owner is among the rejecters
      /// * `false`: Otherwise
      bool isRejectSys(psibase::AccountNumber              sender,
                       std::vector<psibase::AccountNumber> rejecters);

      /// Set the owner of the sender account
      ///
      /// Whenever a sender using this auth service submits a transaction, authorization
      /// for the owned account will check authorization for the owner instead.
      void setOwner(psibase::AccountNumber owner);

      /// Create a new account with the specified name, owned by the specified `owner` account.
      ///
      /// The behavior if the account already exists is determined by `mode`
      ///
      /// Returns true if an account was created
      bool newAccount(psibase::AccountNumber name,
                      psibase::AccountNumber owner,
                      NewAccountMode         mode);

      /// Create a hash-backed primary account with its full spelling.
      bool newNamed(std::string name, psibase::AccountNumber owner, NewAccountMode mode);

      /// Returns the owner of `account`, if any
      std::optional<psibase::AccountNumber> getOwner(psibase::AccountNumber owner);

      /// Returns the owner of `account`
      ///
      /// Aborts if the account has no owner.
      psibase::AccountNumber checkOwner(psibase::AccountNumber owner);

     private:
      bool createAccount(psibase::AccountNumber     name,
                         std::optional<std::string> spelling,
                         psibase::AccountNumber     owner,
                         NewAccountMode             mode);
      psibase::Actor<AuthInterface> authServiceOf(psibase::AccountNumber account);
   };
   PSIO_REFLECT(AuthDelegate,  //
                method(checkAuthSys, flags, sender, action, claims),
                method(canAuthUserSys, user),
                method(getDlgsSys, sender),
                method(isAuthSys, sender, authorizers),
                method(isRejectSys, sender, rejecters),
                method(setOwner, owner),
                method(newAccount, name, owner, mode),
                method(newNamed, attr(name, utf8), owner, mode),
                method(getOwner, owner),
                method(checkOwner, owner)
                //
   )
   PSIBASE_REFLECT_TABLES(AuthDelegate, AuthDelegate::Tables)

}  // namespace SystemService
