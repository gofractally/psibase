// TODO(cpp-catch-up): this C++ form lacks what the Rust form
// (../service-rs/src/lib.rs) has of gofractally/psibase#3612:
// - the action `setCodeByHash(service, codeHash, vmType, vmVersion)`: an
//   account takes code that is stored, named by its hash and by the
//   version it is stored under, exactly;
// - the telling of `accounts` (`codeChanged`) after every change of the
//   code an account runs, by `setCode` and `setCodeStaged`, which moves
//   the account's `authSequence`.
// And of the pull request by which an owner's freeze reaches sub-accounts:
// - the action `removeAllCode()`: the sender, which is no sub-account,
//   has the code it runs and the code each of its sub-accounts `+1` to
//   `+255` runs removed, row of `accounts` or none, each as `setCode`
//   with no code removes it, in one pass over the native code rows; no
//   code under any of the names is no error. Case C21 of
//   doc/consensus/vectors/owner-change.json is the least this form is
//   held to for it.
// And of the rule that a sub-account's code needs its primary account:
// - `authCode` is taken from the primary account alone (its own code,
//   or that of one of its sub-accounts), and `setCode` and
//   `setCodeStaged` for a sub-account are taken where its primary
//   account sends or consented to exactly that code. This form still
//   takes a sub-account's own send and its own consent.
#include <psibase/UiEvent.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>

using namespace psibase;

namespace SystemService
{

   namespace
   {
      constexpr const char* removalStatesNoSize   = "removing code states no size";
      constexpr const char* storedWithAnotherSize =
          "the code is stored with another size than was stated";

      // Code that is already stored was stored with a size the node
      // checked. No row is written for it again, so the size stated now is
      // held to that one here.
      void checkStatedSize(CodeRefCountTable& refsTable,
                           const Checksum256& codeHash,
                           std::uint8_t       vmType,
                           std::uint8_t       vmVersion,
                           std::uint32_t      inflatedSize)
      {
         if (auto count = refsTable.get(std::tuple(codeHash, vmType, vmVersion)))
            check(count->inflatedSize == inflatedSize, storedWithAnotherSize);
      }

      // Whether the code was already there. `inflatedSize`: what the code
      // is stored with, or what is stated for code that is new.
      bool incrementRefCount(CodeRefCountTable& refsTable,
                             const Checksum256& codeHash,
                             std::uint8_t       vmType,
                             std::uint8_t       vmVersion,
                             std::uint32_t      inflatedSize)
      {
         auto count = CodeRefCountRow{codeHash, vmType, vmVersion, inflatedSize, 0};
         if (auto row = refsTable.get(count.key()))
         {
            count = *row;
         }
         check(count.inflatedSize == inflatedSize, storedWithAnotherSize);
         ++count.numRefs;
         check(count.numRefs != 0, "Integer overflow");
         refsTable.put(count);
         return count.numRefs > 1;
      }

      void decrementRefCount(CodeRefCountTable& refsTable,
                             CodeByHashTable&   codeTable,
                             const Checksum256& codeHash,
                             std::uint8_t       vmType,
                             std::uint8_t       vmVersion)
      {
         auto prevCount = refsTable.get(std::tuple(codeHash, vmType, vmVersion));
         check(prevCount.has_value(), "Missing reference count");
         if (--prevCount->numRefs)
            refsTable.put(*prevCount);
         else
         {
            refsTable.remove(*prevCount);
            codeTable.erase(std::tuple(codeHash, vmType, vmVersion));
         }
      }

      void incrementVerifySeq(std::uint64_t flags)
      {
         if (flags & CodeRow::isVerify)
         {
            auto status = getStatus();
            if (status.consensus.next && status.consensus.next->blockNum != status.current.blockNum)
               abortMessage("Cannot update verify services while a consensus update is pending");
            auto verifySeq = SetCode{}.open<VerifySequenceTable>();
            auto row       = verifySeq.get({}).value_or(VerifySequenceRow{});
            ++row.seq;
            verifySeq.put(row);
         }
      }

      // The version to record for a deployment. Version 0 in a request means
      // "whatever this chain's default is": every existing client sends 0.
      std::uint8_t resolveVersion(std::uint8_t vmType, std::uint8_t requested)
      {
         check(vmType == 0, "unsupported type or version");
         if (requested == 0)
            return SetCode{}
                .open<DefaultVmVersionTable>()
                .get({})
                .value_or(DefaultVmVersionRow{})
                .vmVersion;
         check(requested <= vmVersionPerformance, "unsupported type or version");
         return requested;
      }
   }  // namespace

   std::uint8_t SetCode::defaultVmVersion()
   {
      return resolveVersion(0, 0);
   }

   void SetCode::setDefaultVmVersion(std::uint8_t vmVersion)
   {
      check(getSender() == getReceiver(), "only setcode may set the default version");
      check(vmVersion <= vmVersionPerformance, "unsupported type or version");
      open<DefaultVmVersionTable>().put(DefaultVmVersionRow{vmVersion});
   }

   void SetCode::init()
   {
      auto refsTable   = Tables{}.open<CodeRefCountTable>();
      auto codeTable   = Native::tables().open<CodeTable>();
      auto stagedTable = Tables{}.open<StagedCodeTable>();
      // clear ref counts table
      for (auto row : refsTable.getIndex<0>())
      {
         refsTable.remove(row);
      }
      // One more holder of code that is stored: the size is the one in the
      // code's own row (0 where the hash names no stored code: an account
      // that has flags and no code).
      // (the size is read, not the code: storedCodeSize)
      auto native      = Native::tables(KvMode::read);
      auto countStored = [&](const Checksum256& codeHash, std::uint8_t vmType,
                             std::uint8_t vmVersion)
      {
         std::uint32_t size = 0;
         if (auto count = refsTable.get(std::tuple(codeHash, vmType, vmVersion)))
            size = count->inflatedSize;
         else if (auto stored = storedCodeSize(native, codeHash, vmType, vmVersion))
            size = *stored;
         incrementRefCount(refsTable, codeHash, vmType, vmVersion, size);
      };
      // scan code table and increment ref counts
      for (auto row : codeTable.getIndex<0>())
      {
         countStored(row.codeHash, row.vmType, row.vmVersion);
      }
      // scan staged code
      for (auto row : stagedTable.getIndex<0>())
      {
         countStored(row.codeHash, row.vmType, row.vmVersion);
      }
   }

   namespace
   {
      void codeChanged(const CodeRow& row)
      {
         auto data = psio::to_pssz(CodeChanged{.service   = row.codeNum,
                                                       .codeHash  = row.codeHash,
                                                       .vmType    = row.vmType,
                                                       .vmVersion = row.vmVersion});
         emitPublicUiEvent(CodeChanged::eventBit, data);
      }

      // The two structs below declare actions of other services and never
      // define them: Actor<> reads the signatures and nothing calls them,
      // which the compiler cannot know of functions in an unnamed namespace.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wundefined-internal"
      // The `merkle` service's one action used here (packages/user/Merkle,
      // INTERFACE.md). Declared here, not included: `merkle` is a user
      // package, installed after this one, and may be absent.
      struct MerkleService
      {
         std::uint32_t emit(std::uint8_t      thread,
                            std::vector<char> key,
                            std::vector<char> value,
                            std::uint16_t     days);
      };
      PSIO_REFLECT(MerkleService, method(emit, thread, key, value, days))

      // The `events` service holds the tree of the block's merkle events
      // from its init or its first block on. Before that (the transactions
      // of a boot, which install it and everything else) an emit fails:
      // it says whether one can be made.
      struct EventsService
      {
         bool merkleOpen();
      };
      PSIO_REFLECT(EventsService, method(merkleOpen))
#pragma clang diagnostic pop
      bool merkleEventsOpen()
      {
         return Actor<EventsService>{SetCode::service, AccountNumber{"events"}}.merkleOpen();
      }

      // The number of a table among a service's tables
      template <typename T, typename Tables>
      struct TableNumber;
      template <typename T, DbId Db, typename... Ts>
      struct TableNumber<T, DbTables<Db, Ts...>>
          : boost::mp11::mp_find<boost::mp11::mp_list<Ts...>, T>
      {
      };

      // WHETHER THE ACCOUNT `events` IS THE CHAIN'S EVENT SERVICE: it is
      // the event indexer `transact` has registered
      // (`Transact::regEvIdx`, which only `transact`'s own authority
      // calls), the service `transact` itself calls at every block's start
      // and after every transaction. One row read.
      //
      // The row is `transact`'s. The db service gives a service the rows
      // of its own account only, so the node opens it: this service is
      // privileged.
      bool eventsIsTheChains()
      {
         UniqueKvHandle    base{kvOpen(DbId::service, std::span<const char>{}, KvMode::read)};
         EventIndexerTable table{
             static_cast<KvHandle>(base),
             tablePrefix(Transact::service,
                         TableNumber<EventIndexerTable, Transact::Tables>::value),
             KvMode::read};
         auto indexer = table.get({});
         return indexer && indexer->service == AccountNumber{"events"};
      }

      // The merkle event of a change of code. Called after the code row AND
      // the code itself are written: the change may be of `merkle`'s or
      // `events`' own code, which the call below then runs.
      //
      // NOT for the code of `merkle` and `events` themselves: the emit runs
      // through both, so it would run the very code being set, and code
      // that fails there could then never be replaced. Left out, a broken
      // `merkle` stops every other change of code until it is set right,
      // and can always be set right.
      //
      // WHOSE CODE THIS RUNS. Both services are called by their account
      // names, inside every change of code:
      //   `events`  only if it is the chain's event indexer
      //             (`eventsIsTheChains`). Otherwise nothing is emitted and
      //             neither account is called.
      //   `merkle`  by its account name, once `events` is the chain's.
      void proveCode(const CodeRow& row)
      {
         if (row.codeNum == AccountNumber{"merkle"} || row.codeNum == AccountNumber{"events"})
            return;
         auto codeTable = Native::tables(KvMode::read).open<CodeTable>();
         auto installed = [&](AccountNumber service)
         {
            auto code = codeTable.get(service);
            return code && code->codeHash != Checksum256{};
         };
         if (!installed(AccountNumber{"merkle"}) || !installed(AccountNumber{"events"}) ||
             !eventsIsTheChains() || !merkleEventsOpen())
            return;
         Actor<MerkleService>{SetCode::service, AccountNumber{"merkle"}}.emit(
             std::uint8_t{0}, codeSetKey(row.codeNum),
             psio::to_pssz(CodeSet{.account   = row.codeNum,
                                   .codeHash  = row.codeHash,
                                   .vmType    = row.vmType,
                                   .vmVersion = row.vmVersion}),
             codeSetDays);
      }
   }  // namespace

   namespace
   {
      // The consents given with authCode in this transaction that no setCode
      // has used yet. In memory only: a service's instance lives for one
      // transaction (TransactionContext owns it), and a transaction in which
      // any call fails is undone whole, so this needs no undoing of its own.
      // Accounts::preapproveAcc keeps its list the same way.
      //
      // A consent is for exactly the code that will run: the account, the
      // hash of the code as it is stored (the compressed bytes), and the
      // VM type and execution policy version
      // it is set under, the version as it is recorded (0 resolved to the
      // chain's default).
      struct CodeAuth
      {
         AccountNumber service;
         Checksum256   codeHash;
         std::uint8_t  vmType;
         std::uint8_t  vmVersion;
      };
      // RELIED ON: one instance of this service for a whole transaction,
      // and a new one for the next (a consent must reach the setCode after
      // it, and no later transaction).
      std::vector<CodeAuth> authorizedCode = {};

      // Uses up the consent for exactly this code, if there is one.
      bool takeCodeAuth(AccountNumber      service,
                        const Checksum256& codeHash,
                        std::uint8_t       vmType,
                        std::uint8_t       vmVersion)
      {
         for (auto it = authorizedCode.begin(); it != authorizedCode.end(); ++it)
         {
            if (it->service == service && it->codeHash == codeHash && it->vmType == vmType &&
                it->vmVersion == vmVersion)
            {
               authorizedCode.erase(it);
               return true;
            }
         }
         return false;
      }
   }  // namespace

   void SetCode::authCode(AccountNumber service,
                          Checksum256   codeHash,
                          uint8_t       vmType,
                          uint8_t       vmVersion)
   {
      auto sender = getSender();
      // TODO(cpp-catch-up): the sender is the primary account of `service`;
      // a sub-account's own consent is refused
      check(sender == service || (service.subaccount() != 0 && sender == service.base()),
            "only the account itself, or the primary account of a sub-account, may "
            "authorise its code");
      check(codeHash != Checksum256{}, "authCode names the hash of the code to be set");
      authorizedCode.push_back({service, codeHash, vmType, resolveVersion(vmType, vmVersion)});
   }

   void SetCode::setCode(AccountNumber     service,
                         uint8_t           vmType,
                         uint8_t           vmVersion,
                         std::uint32_t     inflatedSize,
                         std::vector<char> code)
   {
      auto refsTable       = Tables{}.open<CodeRefCountTable>();
      auto native          = Native::tables();
      auto codeTable       = native.open<CodeTable>();
      auto codeByHashTable = native.open<CodeByHashTable>();
      Checksum256 codeHash = {};
      if (!code.empty())
         codeHash = sha256(code.data(), code.size());
      vmVersion = resolveVersion(vmType, vmVersion);
      // `code` is the module compressed, and `inflatedSize` what it
      // inflates to. No bytes remove the account's code, and state no
      // size. (The limit for a module, and that the bytes are one stream
      // of that size, are the node's to hold when the code's row is
      // written: this service inflates nothing.)
      if (code.empty())
         check(inflatedSize == 0, removalStatesNoSize);
      // The account itself, or anyone the account gave its consent to for
      // exactly this code under exactly this VM type and version
      // (authCode): the consent is used up here.
      // TODO(cpp-catch-up): a sub-account's own send is refused, in words of
      // its own: its primary account sends, or consented
      if (getSender() != service)
         check(takeCodeAuth(service, codeHash, vmType, vmVersion),
               "sender must match service account, or the account must have authorised "
               "this code, with this vmType and vmVersion, (authCode) in this transaction");

      if (!code.empty())
         checkStatedSize(refsTable, codeHash, vmType, vmVersion, inflatedSize);

      auto account = codeTable.get(service);
      if (!account)
      {
         account.emplace();
         account->codeNum = service;
      }

      if (vmType == account->vmType && vmVersion == account->vmVersion &&
          codeHash == account->codeHash)
         return;

      // decrement old reference count
      if (account->codeHash != Checksum256{})
      {
         decrementRefCount(refsTable, codeByHashTable, account->codeHash, account->vmType,
                           account->vmVersion);
      }

      incrementVerifySeq(account->flags);

      account->codeHash  = codeHash;
      account->vmType    = vmType;
      account->vmVersion = vmVersion;
      if (account->codeHash != Checksum256{} || account->flags)
         codeTable.put(*account);
      else
         codeTable.remove(*account);
      codeChanged(*account);

      if (!code.empty())
      {
         if (!incrementRefCount(refsTable, codeHash, vmType, vmVersion, inflatedSize))
         {
            CodeByHashRow code_obj{.codeHash     = account->codeHash,
                                   .vmType       = account->vmType,
                                   .vmVersion    = account->vmVersion,
                                   .inflatedSize = inflatedSize,
                                   .code{code.begin(), code.end()}};
            codeByHashTable.put(code_obj);
         }
      }
      proveCode(*account);
   }  // setCode

   void SetCode::stageCode(psibase::AccountNumber service,
                           std::uint64_t          id,
                           uint8_t                vmType,
                           uint8_t                vmVersion,
                           std::uint32_t          inflatedSize,
                           std::vector<char>      code)
   {
      auto sender     = getSender();
      auto tables     = Tables{};
      auto refsTable  = tables.open<CodeRefCountTable>();
      auto stagedCode = tables.open<StagedCodeTable>();

      check(!code.empty(), "Cannot stage empty code");
      vmVersion = resolveVersion(vmType, vmVersion);

      Checksum256 codeHash = sha256(code.data(), code.size());

      auto row = StagedCodeRow{
          .from      = sender,
          .service   = service,
          .id        = id,
          .codeHash  = codeHash,
          .vmType    = vmType,
          .vmVersion = vmVersion,
      };
      check(!stagedCode.get(row.key()), "staged code id must be unique");

      if (!incrementRefCount(refsTable, codeHash, vmType, vmVersion, inflatedSize))
      {
         auto          native          = Native::tables();
         auto          codeByHashTable = native.open<CodeByHashTable>();
         CodeByHashRow code_obj{.codeHash     = codeHash,
                                .vmType       = vmType,
                                .vmVersion    = vmVersion,
                                .inflatedSize = inflatedSize,
                                .code{code.begin(), code.end()}};
         codeByHashTable.put(code_obj);
      }
      stagedCode.put(row);
   }

   void SetCode::unstageCode(psibase::AccountNumber service, std::uint64_t id)
   {
      auto sender     = getSender();
      auto tables     = Tables{};
      auto refsTable  = tables.open<CodeRefCountTable>();
      auto stagedCode = tables.open<StagedCodeTable>();

      auto row = stagedCode.get(std::tuple(sender, id, service));
      check(row.has_value(), "staged code does not exist");

      auto native          = Native::tables();
      auto codeByHashTable = native.open<CodeByHashTable>();
      decrementRefCount(refsTable, codeByHashTable, row->codeHash, row->vmType, row->vmVersion);
      stagedCode.remove(*row);
   }

   void SetCode::setCodeStaged(psibase::AccountNumber from,
                               std::uint64_t          id,
                               uint8_t                vmType,
                               uint8_t                vmVersion,
                               psibase::Checksum256   codeHash)
   {
      auto sender     = getSender();
      auto service    = sender;
      auto tables     = Tables{};
      auto refsTable  = tables.open<CodeRefCountTable>();
      auto stagedCode = tables.open<StagedCodeTable>();
      auto native     = Native::tables();
      auto codeTable  = native.open<CodeTable>();

      check(vmType == 0, "unsupported type or version");

      // Verify and remove the staged code record
      auto staged = stagedCode.get(std::tuple(from, id, service));
      check(staged.has_value(), "staged code does not exist");
      // The version was settled when the code was staged. 0 here accepts it;
      // anything else must name it.
      check(staged->codeHash == codeHash && staged->vmType == vmType &&
                (vmVersion == 0 || staged->vmVersion == vmVersion),
            "staged code does not match");
      vmVersion = staged->vmVersion;
      // TODO(cpp-catch-up): a sub-account needs its primary account's consent
      // to exactly this code (authCode), which is used up here
      stagedCode.remove(*staged);

      auto account = codeTable.get(service);
      if (!account)
      {
         account.emplace();
         account->codeNum = service;
      }

      if (vmType == account->vmType && vmVersion == account->vmVersion &&
          codeHash == account->codeHash)
      {
         // The account runs this code already: the staged row's hold on it
         // goes with the staged row. The account's own hold remains, so
         // nothing is erased here (gofractally/psibase#3296).
         auto codeByHashTable = native.open<CodeByHashTable>();
         decrementRefCount(refsTable, codeByHashTable, codeHash, vmType, vmVersion);
         return;
      }

      // decrement old reference count
      if (account->codeHash != Checksum256{})
      {
         auto codeByHashTable = native.open<CodeByHashTable>();
         decrementRefCount(refsTable, codeByHashTable, account->codeHash, account->vmType,
                           account->vmVersion);
      }

      incrementVerifySeq(account->flags);

      account->codeHash  = codeHash;
      account->vmType    = vmType;
      account->vmVersion = vmVersion;
      codeTable.put(*account);
      codeChanged(*account);
      proveCode(*account);
   }

   void SetCode::setFlags(psibase::AccountNumber service, uint64_t flags)
   {
      check(getSender() == getReceiver(), "incorrect sender");
      auto native    = Native::tables();
      auto codeTable = native.open<CodeTable>();
      auto account   = codeTable.get(service);
      if (!account)
      {
         account.emplace();
         account->codeNum = service;
      }
      incrementVerifySeq(account->flags ^ flags);

      account->flags = flags;
      if (account->codeHash != Checksum256{} || account->flags)
         codeTable.put(*account);
      else
         codeTable.remove(*account);
   }

   std::uint64_t SetCode::verifySeq()
   {
      return open<VerifySequenceTable>(KvMode::read).get({}).value_or(VerifySequenceRow{}).seq;
   }

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::SetCode)
