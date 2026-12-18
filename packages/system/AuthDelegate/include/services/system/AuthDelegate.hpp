#pragma once

#include <cstdint>
#include <optional>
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

   /// The owners above an account under `auth-delg`, nearest first: each is the owner of the
   /// one before, and all but the last are themselves under this service.
   struct OwnerChain
   {
      /// At most `AuthDelegate::maxOwnerSteps`.
      std::vector<psibase::AccountNumber> owners;
      /// The auth service of the last of `owners`, which answers for
      /// `account`; none: there is no such owner (no owner at all, an
      /// owner that is no account, or `more`).
      std::optional<psibase::AccountNumber> authService;
      /// The last of `owners` is itself owned: the chain is longer than
      /// is followed, and nobody answers for `account`.
      bool more = false;
   };
   PSIO_REFLECT(OwnerChain, owners, authService, more)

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
      /// This action forwards verification to the owning account. An owner
      /// that is itself under this service is passed over for its own owner,
      /// at most `maxOwnerSteps` owners in all; the first one under another
      /// auth service is asked, as itself. So the signatures that act for
      /// the account at the top of a chain of owners act for every account
      /// below it, in a transaction whose sender is that account.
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

      /// Returns the owner of `account`, if any
      std::optional<psibase::AccountNumber> getOwner(psibase::AccountNumber owner);

      /// Returns the owner of `account`
      ///
      /// Aborts if the account has no owner.
      psibase::AccountNumber checkOwner(psibase::AccountNumber owner);

      /// The most accounts one `ownedBy` answers.
      static constexpr std::uint16_t maxOwnedAnswered = 64;

      /// The most owners between an account and the one whose own auth
      /// service answers for it: what the Roles query offers a person
      /// (five levels, packages/system/Roles/query-service).
      static constexpr std::size_t maxOwnerSteps = 5;

      /// The chain of owners of `account` (see `OwnerChain`). A read.
      OwnerChain ownerChain(psibase::AccountNumber account);

      /// The most actions one `actAs` holds: what the supervisor carries in
      /// one send (`MAX_ACTIONS`, packages/user/Supervisor/ui/src/host/roles-wire.ts).
      static constexpr std::size_t maxActAsActions = 16;

      /// The owner of `account` (the sender) sends `actions` as `account`, in order.
      ///
      /// Each action must name `account` as its sender. Before each one the
      /// owner's auth service is asked what `checkAuthSys` asks it for a
      /// transaction sent as `account`: the same sender (the owner), the
      /// same action, and the claims of the transaction this runs in. So the
      /// owner's key does through this action what it does by signing a
      /// transaction whose sender is `account`, and no more. If an action
      /// aborts, so does this.
      void actAs(psibase::AccountNumber account, std::vector<psibase::Action> actions);

      /// What `person` may do as `role`: 3 (approve) when `person` owns
      /// `role` and `role`'s auth service is this one now; otherwise 0.
      std::uint8_t mayAct(psibase::AccountNumber role, psibase::AccountNumber person);

      /// The accounts whose row names `owner`, in order of name from `from`
      /// on, at most `most` of them and at most `maxOwnedAnswered`. A row
      /// stays when its account selects another auth service: the caller
      /// asks the accounts service which of them this service still speaks for.
      std::vector<psibase::AccountNumber> ownedBy(psibase::AccountNumber owner,
                                                  psibase::AccountNumber from,
                                                  std::uint16_t          most);

     private:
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
                method(getOwner, owner),
                method(checkOwner, owner),
                method(actAs, account, actions),
                method(ownerChain, account),
                method(mayAct, role, person),
                method(ownedBy, owner, from, most)
                //
   )
   PSIBASE_REFLECT_TABLES(AuthDelegate, AuthDelegate::Tables)

}  // namespace SystemService
