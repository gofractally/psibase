#pragma once
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/name.hpp>
#include <psibase/nativeTables.hpp>
#include <psio/ext_int.hpp>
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
      /// A name, packed (`psibase::packAccountName`). Of a primary account:
      /// the name it was registered with, also where its number encodes
      /// the name itself. Of a sub-account: its own name, the label its
      /// primary gave it (`setSubName`), and 0 while it has none. A
      /// sub-account's row does not hold its primary's name: that is in
      /// the primary's row, where [numberedName] reads it
      /// (gofractally/psibase#3612).
      psio::uint128 fullName = 0;
      /// Bit 0 (`held`): the account is held by administration (`freeze`
      /// sets it and `unfreeze` clears it). Nothing can be done as the
      /// account while it is set; its auth service, its `authSequence` and
      /// its sign-ins stay. Bit 1: the sub-account acts as its primary
      /// account. Bit 2 (`ownerFrozen`): the account's owner froze it
      /// (`ownerFreeze`). The other bits are reserved and 0.
      std::uint8_t state = 0;

      static constexpr std::uint8_t held        = 1;
      static constexpr std::uint8_t ownerFrozen = 4;
   };
   PSIO_REFLECT(Account, accountNum, authService, authSequence, txSequence, fullName, state)
   using AccountTable = psibase::Table<Account, &Account::accountNum>;

   /// THE NAME AN ACCOUNT'S NUMBER IS WRITTEN AS, which is the text the
   /// account is shown and found by: a primary account's registered name,
   /// and for a sub-account its primary's name and `+N`. Read back as an
   /// account it is this account's number, whatever label a sub-account
   /// has (gofractally/psibase#3612).
   ///
   /// `primary` is the row of the account's primary account; for a primary
   /// account that is `row` itself. A sub-account's row does not hold the
   /// name, so no form of this takes that row alone, and a `primary` that
   /// is not the row of the account's primary is refused.
   ///
   /// The rule is written once more, as `numbered_name` of the service's
   /// Rust wrapper (rust/psibase/src/services/accounts.rs). Both are held
   /// to the cases of doc/consensus/vectors/sub-accounts.json (`labels`,
   /// the member `numbered`).
   inline std::string numberedName(const Account& row, const Account& primary)
   {
      psibase::check(primary.accountNum == row.accountNum.base(),
                     "not the row of the account's primary account");
      auto result = psibase::unpackAccountName(primary.fullName);
      if (auto sub = row.accountNum.subaccount())
         result += "+" + std::to_string(sub);
      return result;
   }

   /// UI EVENT: `account`'s `authSequence` MOVED (gofractally/psibase#3381).
   /// Emitted once by each write that moves it (the account's auth service
   /// is set; that service says the account's authority changed), in the
   /// transaction that moves it, to the account alone.
   ///
   /// A sign-in is held to the number as it was when the sign-in was made
   /// (r-transact, `authorityUnchanged`), so this is the moment at which
   /// every sign-in of the account made before it ends. The node's event
   /// service holds its sockets to it: a socket bound under a token of
   /// the account before this event is closed when the event's block is
   /// the head (x-events; the node needs no look for it).
   ///
   /// It names the account and carries nothing else: whoever wants the
   /// number reads the row at the event's block.
   struct AuthSeqMoved
   {
      /// The event bit of this event among the service's: bit 3 (bits 0
      /// to 2 are left to the events of gofractally/psibase#2593)
      static constexpr std::uint64_t eventBit = std::uint64_t{1} << 3;

      psibase::AccountNumber account;
      PSIO_REFLECT(AuthSeqMoved, account)
   };
   PSIO_REFLECT_TYPENAME(AccountTable)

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

   // TODO(cpp-catch-up): the service that is packed (service-rs) has no
   // FrozenTable: a hold is bit 0 of `Account::state`. This table is what
   // Accounts.cpp alone still writes.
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
   /// Any account may create a new account, within the naming restrictions: a subaccount
   /// is created by its primary account, and a primary name created by an account other
   /// than the Accounts service itself has at least 8 characters and no "x-" prefix.
   /// `preapproveAcc` waives the restrictions for one name within a transaction.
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

      using Tables = psibase::ServiceTables<AccountsStatusTable, AccountTable, FrozenTable>;

      /// Only called once during chain initialization
      ///
      /// Creates accounts for other system services.
      void init();

      /// Preapprove an account of any length to be created within this transaction.
      /// If an account is preapproved, it will bypass naming restrictions.
      ///
      /// The `Accounts` service must authorize this action: no other account has that right
      /// by its name. A subaccount's name is preapproved by its primary account instead.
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

      /// Register a primary account with its full spelling. Required for a
      /// hashed ID. Numbered subaccounts inherit their parent's spelling.
      bool newNamed(std::string name, psibase::AccountNumber authService, NewAccountMode mode);

      /// Makes `authService` the auth service of the sender. In this
      /// order: `setAuthServ` refuses a sender that has no row; then
      /// refuses `accounts` as the auth service; then refuses an auth
      /// service that has no row ("unknown auth service"), before that
      /// service is asked anything; then asks it (`canAuthUserSys`).
      ///
      /// That is the service that is packed (service-rs). Accounts.cpp
      /// lacks the second and the third refusal: TODO(cpp-catch-up) there.
      void setAuthServ(psibase::AccountNumber authService);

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

      /// Signs the sender out everywhere
      ///
      /// Moves the sender's own `authSequence` by one and says so to the
      /// account ([AuthSeqMoved], as every write of the number does). A
      /// sign-in's token is held to the number, so every sign-in of the
      /// account made before this ends, on every node that has the block.
      /// Aborts if the sender is not an account.
      void signOut();

      /// Holds each account: sets `Account::held` in its row. Nothing is
      /// sent as a held account until it is released (code the account
      /// runs is not stopped: it runs when it is called); its auth service
      /// and its `authSequence` are left as they are.
      /// Sender must be the accounts service.
      void freeze(std::vector<psibase::AccountNumber> accounts, std::optional<std::string> memo);

      /// Releases each account that is held.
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
      bool createAccount(psibase::AccountNumber name, psibase::AccountNumber authService,
                         NewAccountMode mode, std::string strName);
      void assignAuth(psibase::AccountNumber name, psibase::AccountNumber authService);
   };

   PSIO_REFLECT(Accounts,
                method(init),
                method(preapproveAcc, name),
                method(newAccount, name, authService, mode),
                method(newNamed, attr(name, utf8), authService, mode),
                method(setAuthServ, authService),
                method(getAccount, name),
                method(getAuthOf, account),
                method(useTxSeq, account, sequence),
                method(exists, name),
                method(incAuthSeq, name),
                method(signOut),
                method(freeze, accounts, attr(memo, utf8)),
                method(unfreeze, accounts, attr(memo, utf8)),
                //
   )

   PSIBASE_REFLECT_TABLES(Accounts, Accounts::Tables)
   PSIBASE_REFLECT_HISTORY_EVENTS(Accounts,  //
                                  method(froze, account, attr(memo, utf8)),
                                  method(unfroze, account, attr(memo, utf8)))

   /// [numberedName] of an account, asked of the accounts service: the
   /// account's row, and its primary's where it is a sub-account. None
   /// where one of the two is not there. For a service; two calls at most.
   inline std::optional<std::string> numberedName(psibase::AccountNumber account)
   {
      auto row = psibase::to<Accounts>().getAccount(account);
      if (!row)
         return std::nullopt;
      if (!account.subaccount())
         return numberedName(*row, *row);
      auto primary = psibase::to<Accounts>().getAccount(account.base());
      if (!primary)
         return std::nullopt;
      return numberedName(*row, *primary);
   }

   /// What `recoveryOf` answers: the terms an account's owner is changed
   /// and recovered under, the delays in seconds, and whether its owner
   /// froze it (`ownerFreeze`).
   ///
   /// MIRROR of `Recovery` in rust/psibase/src/services/accounts.rs, member
   /// for member in this order: an answer is read as the bytes the service
   /// packed. Accounts-recovery-test.cpp holds this declaration to what the
   /// service answers.
   struct Recovery
   {
      psibase::AccountNumber                account;
      std::optional<psibase::AccountNumber> partner;
      std::uint32_t                         changeDelay       = 0;
      std::uint32_t                         noticeDelay       = 0;
      std::uint32_t                         frozenNoticeDelay = 0;
      bool                                  frozen            = false;
   };
   PSIO_REFLECT(Recovery, account, partner, changeDelay, noticeDelay, frozenNoticeDelay, frozen)

   /// The accounts service's read of an account's owner terms, for a caller
   /// in C++ (`psibase::to<AccountOwnerReads>()`).
   struct AccountOwnerReads
   {
      static constexpr auto service = Accounts::service;

      /// The terms `account` is changed and recovered under, and whether
      /// its owner froze it. Answered for any name.
      Recovery recoveryOf(psibase::AccountNumber account);
   };
   PSIO_REFLECT(AccountOwnerReads, method(recoveryOf, account))

   /// Whether the owner of `account` froze it, asked of the accounts
   /// service (`recoveryOf`): its answer reaches a sub-account of a
   /// frozen account, which the bit of the sub-account's own row does
   /// not. For a service of a chain that has booted; one call.
   inline bool frozenByItsOwner(psibase::AccountNumber account)
   {
      return psibase::to<AccountOwnerReads>().recoveryOf(account).frozen;
   }
}  // namespace SystemService
