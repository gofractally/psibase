#pragma once
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/name.hpp>
#include <psibase/nativeTables.hpp>
#include <chrono>

#include <optional>
#include <string>
#include <vector>

namespace SystemService
{
   /// Shows statistics accross accounts
   ///
   /// `totalAccounts` holds the total number of accounts on chain
   struct AccountsStatus
   {
      uint32_t totalAccounts = 0;
   };
   PSIO_REFLECT(AccountsStatus, totalAccounts)
   using AccountsStatusTable = psibase::Table<AccountsStatus, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AccountsStatusTable)

   /// Structure of an account
   ///
   /// `accountNum` is the name of the account
   /// `authService` is the service used to verify the transaction claims when `accountNum` is the sender
   struct Account
   {
      psibase::AccountNumber accountNum;
      psibase::AccountNumber authService;
      /// authSequence is used to prevent authorization for actions
      /// from carrying over when an account's authorization is changed.
      /// Services such as staged-tx that remember approvals should
      /// also record the current authSequence when the approval was
      /// given and invalidate the approval if the authSequence
      /// has changed. The sequence is 64 bits, to make cycling it
      /// infeasible.
      std::uint64_t authSequence;
      /// The sequence number of the last sequenced transaction applied
      /// with this account as the sender of its first action
      /// (gofractally/psibase#2512): the next one must carry a greater
      /// number. 0: none yet. It is not `authSequence` and nothing but
      /// [Accounts::useTxSeq] changes it. The row has this field from the
      /// account's creation, so storing a sequence rewrites the row at the
      /// size it has.
      std::uint32_t txSequence = 0;
   };
   PSIO_REFLECT(Account, accountNum, authService, authSequence, txSequence)
   using AccountTable = psibase::Table<Account, &Account::accountNum>;
   PSIO_REFLECT_TYPENAME(AccountTable)

   /// THE OWNER OF AN ACCOUNT, where one is set (gofractally/psibase#2593).
   ///
   /// An account has one auth service, its MANAGER ([Account::authService]),
   /// and the manager does everything as the account. One thing it cannot
   /// do where an owner is set: change the owner. The owner is whoever
   /// HOLDS the account's ownership, another account, and acts as ITSELF,
   /// with its own account's authority: it may hand the ownership on
   /// ([Accounts::offerOwner]) and replace the account's manager
   /// ([Accounts::setManagerOf]). It does not act as the account: having
   /// replaced the manager with a service it controls, it acts through it.
   ///
   /// A row only for an account that has an owner; an account with none is
   /// its manager's in full, and its manager may name its first owner.
   struct Ownership
   {
      psibase::AccountNumber account;
      /// The account that holds the ownership
      psibase::AccountNumber holder;
   };
   PSIO_REFLECT(Ownership, account, holder)
   using OwnershipTable = psibase::Table<Ownership, &Ownership::account>;
   PSIO_REFLECT_TYPENAME(OwnershipTable)

   /// An ownership on offer: it moves only when `to` accepts it
   /// ([Accounts::acceptOwner]). One offer per account; a new one replaces
   /// the one that stood.
   ///
   /// An offer is kept with its giver (the owner, or the account itself
   /// where it had none) and the giver's authSequence when it was made. It
   /// is void once that has changed (the giver's keys or its auth service
   /// were replaced, it was frozen), as a response to a staged transaction
   /// is: whoever could send as the giver once leaves nothing to be taken
   /// later.
   struct OwnerOffer
   {
      psibase::AccountNumber account;
      psibase::AccountNumber to;
      psibase::AccountNumber giver;
      std::uint64_t          giverSequence = 0;
   };
   PSIO_REFLECT(OwnerOffer, account, to, giver, giverSequence)
   using OwnerOfferTable = psibase::Table<OwnerOffer, &OwnerOffer::account>;
   PSIO_REFLECT_TYPENAME(OwnerOfferTable)

   /// UI event: the ownership of `account` was offered by `holder` to `to`.
   /// Sent to the three of them.
   struct OwnerOffered
   {
      static constexpr std::uint64_t eventBit = std::uint64_t{1} << 2;
      psibase::AccountNumber         account;
      psibase::AccountNumber         holder;
      psibase::AccountNumber         to;
   };
   PSIO_REFLECT(OwnerOffered, account, holder, to)

   /// UI event: `holder` now holds the ownership of `account`, which
   /// `previous` held. Where `holder` is the account itself it has no owner
   /// any more. Sent to the three of them.
   struct OwnerSet
   {
      static constexpr std::uint64_t eventBit = std::uint64_t{1} << 3;
      psibase::AccountNumber         account;
      psibase::AccountNumber         previous;
      psibase::AccountNumber         holder;
   };
   PSIO_REFLECT(OwnerSet, account, previous, holder)

   /// What a sequenced transaction is refused with when its sequence is not
   /// above its account's last (gofractally/psibase#2512)
   inline std::string txSequenceUsed(psibase::AccountNumber account,
                                     std::uint64_t          sequence,
                                     std::uint32_t          last)
   {
      return "transaction sequence " + std::to_string(sequence) + " is not above the last of " +
             account.str() + ", " + std::to_string(last) +
             ": this or a later transaction of the account was applied";
   }

   /// An account that is currently frozen.
   /// `authService` is the auth service to restore on unfreeze.
   struct FrozenAccount
   {
      psibase::AccountNumber account;
      psibase::AccountNumber authService;
   };
   PSIO_REFLECT(FrozenAccount, account, authService)
   using FrozenTable = psibase::Table<FrozenAccount, &FrozenAccount::account>;
   PSIO_REFLECT_TYPENAME(FrozenTable)

   /// Determines the behavior of `newAccount` when the
   /// requested account already exists
   enum class NewAccountMode : std::uint8_t
   {
      /// An existing account will be unchanged.
      keepExisting,
      /// If the account already exists, it must match
      /// the parameters that are passed to `newAccount`.
      /// This should be used when idempotent account
      /// creation is needed.
      matchExisting,
      /// The account must not already exist.
      requireNew,
   };

   PSIO_REFLECT_ENUM(NewAccountMode, keepExisting, matchExisting, requireNew)

   /// A `NewAccountMode` is one of its three enumerators: any other value
   /// is refused wherever one is read or written.
   inline psio::codec_status newAccountModeInRange(const NewAccountMode& mode) noexcept
   {
      if (static_cast<std::uint8_t>(mode) <= static_cast<std::uint8_t>(NewAccountMode::requireNew))
         return psio::codec_ok();
      return psio::codec_fail("mode out of range", 0, "NewAccountMode");
   }
}  // namespace SystemService

PSIO_INVARIANT(SystemService::NewAccountMode, SystemService::newAccountModeInRange)

namespace SystemService
{
   /// This service facilitates the creation of new accounts
   ///
   /// Only the Accounts service itself and the `inviteService` may create new accounts.
   /// Other services may also use this service to check if an account exists.
   // TODO: account deletion, with an index to prevent reusing IDs
   class Accounts : public psibase::Service
   {
     public:
      /// "accounts"
      static constexpr auto service = psibase::AccountNumber("accounts");
      /// "invite"
      static constexpr auto inviteService = psibase::AccountNumber("invite");
      /// "auth-none"
      static constexpr auto authNoneService = psibase::AccountNumber("auth-none");
      /// AccountNumber 0 is reserved for the null account
      static constexpr psibase::AccountNumber nullAccount = psibase::AccountNumber(0);

      using Tables = psibase::ServiceTables<AccountsStatusTable,
                                            AccountTable,
                                            FrozenTable,
                                            OwnershipTable,
                                            OwnerOfferTable>;

      /// Only called once during chain initialization
      ///
      /// Creates accounts for other system services.
      void init();

      /// Preapprove an account of any length to be created within this transaction.
      /// If an account is preapproved, it will bypass naming restrictions.
      ///
      /// The `Accounts` or `NameMarket` service must authorize this action.
      /// Names with an "x-" prefix must be preapproved by the `Accounts` service specifically.
      ///
      /// The preapproval only lasts for the duration of the transaction context, after
      /// which the preapproval is cleared.
      void preapproveAcc(psibase::AccountNumber name);

      /// Used to create a new account with a specified auth service
      ///
      /// The behavior if the account already exists is determined by `mode`
      ///
      /// Returns true if an account was created
      bool newAccount(psibase::AccountNumber name,
                      psibase::AccountNumber authService,
                      NewAccountMode         mode);

      /// Used to update the auth service used by an account
      void setAuthServ(psibase::AccountNumber authService);

      /// Offers the ownership of `account` to `to`. Nothing changes until
      /// `to` accepts ([acceptOwner]).
      ///
      /// The sender must be the account's owner: the account that holds its
      /// ownership or, where it has no owner, the account itself (its
      /// manager names its first owner). Where an owner is set the account
      /// itself is refused: this is the one thing a manager cannot do.
      ///
      /// Offering it to the account itself is how an owner gives the
      /// ownership up: when the account accepts, it has no owner.
      void offerOwner(psibase::AccountNumber account, psibase::AccountNumber to);

      /// Takes the ownership of `account` that was offered to the sender.
      /// The sender holds it from now on (or, if the sender is the account
      /// itself, the account has no owner).
      void acceptOwner(psibase::AccountNumber account);

      /// Turns down the ownership of `account` that was offered to the sender.
      void declineOwner(psibase::AccountNumber account);

      /// Takes back the offer of the ownership of `account`. The sender
      /// must be who may offer it ([offerOwner]).
      void withdrawOffer(psibase::AccountNumber account);

      /// Replaces the manager (the auth service) of `account`. The sender
      /// must hold the account's ownership. This is how an owner takes an
      /// account back from a manager that is lost or hostile; whatever
      /// else an owner wants done as the account, it does through the
      /// manager it sets.
      ///
      /// `authService` must accept the account, as for [setAuthServ], and
      /// the account's `authSequence` is raised. Refused for a frozen
      /// account.
      void setManagerOf(psibase::AccountNumber account, psibase::AccountNumber authService);

      /// The account that holds the ownership of `account`; none if it has
      /// no owner. (An account that does not exist has none.)
      std::optional<psibase::AccountNumber> getOwner(psibase::AccountNumber account);

      /// The account the ownership of `account` is on offer to, if any
      std::optional<psibase::AccountNumber> getOwnerOffer(psibase::AccountNumber account);

      /// Returns data about an account from the accounts table
      std::optional<Account> getAccount(psibase::AccountNumber name);

      /// Returns the auth service of the specified account
      ///
      /// Aborts if the account does not exist
      psibase::AccountNumber getAuthOf(psibase::AccountNumber account);

      /// Records `sequence` as the last sequence of `account` and returns
      /// the account's auth service: what [Transact] calls, in place of
      /// `getAuthOf`, for the sender of the first action of a sequenced
      /// transaction (gofractally/psibase#2512). One read and one write, at
      /// the same size, of the row `getAuthOf` reads.
      ///
      /// Aborts if the account does not exist, or if `sequence` is not
      /// greater than the account's last: the transaction, or a later one
      /// of the account, was applied. How far ahead a sequence may be is
      /// Transact's rule, not checked here.
      ///
      /// Only the Transact service may call this.
      psibase::AccountNumber useTxSeq(psibase::AccountNumber account, std::uint32_t sequence);

      /// Return value indicates whether the account `name` exists
      bool exists(psibase::AccountNumber name);

      /// An auth service should call this whenever an account's
      /// auth rules change. Has no effect if the sender is not
      /// the account's auth service.
      void incAuthSeq(psibase::AccountNumber name);

      /// Freeze each account. Records its auth service and switches it to `auth-none`.
      /// Sender must be the accounts service.
      void freeze(std::vector<psibase::AccountNumber> accounts, std::optional<std::string> memo);

      /// Unfreeze each account. Restores the auth service recorded by `freeze`.
      /// Sender must be the accounts service.
      void unfreeze(std::vector<psibase::AccountNumber> accounts, std::optional<std::string> memo);

      struct Events
      {
         struct History
         {
            void froze(psibase::AccountNumber account, std::optional<std::string> memo) {}
            void unfroze(psibase::AccountNumber account, std::optional<std::string> memo) {}
         };
      };

     private:
      void assignAuth(psibase::AccountNumber name, psibase::AccountNumber authService);
   };

   PSIO_REFLECT(Accounts,
                method(init),
                method(preapproveAcc, name),
                method(newAccount, name, authService, mode),
                method(setAuthServ, authService),
                method(offerOwner, account, to),
                method(acceptOwner, account),
                method(declineOwner, account),
                method(withdrawOffer, account),
                method(setManagerOf, account, authService),
                method(getOwner, account),
                method(getOwnerOffer, account),
                method(getAccount, name),
                method(getAuthOf, account),
                method(useTxSeq, account, sequence),
                method(exists, name),
                method(incAuthSeq, name),
                method(freeze, accounts, attr(memo, utf8)),
                method(unfreeze, accounts, attr(memo, utf8)),
                //
   )

   PSIBASE_REFLECT_TABLES(Accounts, Accounts::Tables)
   PSIBASE_REFLECT_HISTORY_EVENTS(Accounts,  //
                                  method(froze, account, attr(memo, utf8)),
                                  method(unfroze, account, attr(memo, utf8)))
}  // namespace SystemService
