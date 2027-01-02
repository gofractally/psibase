#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace SystemService
{
   struct CodeRefCountRow
   {
      psibase::Checksum256 codeHash  = {};
      std::uint8_t         vmType    = 0;
      std::uint8_t         vmVersion = 0;
      // What the code inflates to, as it was stated (and checked by the
      // node) when its row was stored
      std::uint32_t        inflatedSize = 0;
      // The number of code rows and staged-code rows that name this code.
      // It is part of the stored row: the code is erased from the native
      // code-by-hash table when it drops to zero.
      std::uint32_t        numRefs   = 0;

      using Key = psibase::CompositeKey<&CodeRefCountRow::codeHash,
                                        &CodeRefCountRow::vmType,
                                        &CodeRefCountRow::vmVersion>;
      auto key() const { return Key{}(*this); }
      PSIO_REFLECT(CodeRefCountRow, codeHash, vmType, vmVersion, inflatedSize, numRefs)
   };
   using CodeRefCountTable = psibase::Table<CodeRefCountRow, CodeRefCountRow::Key{}>;
   PSIO_REFLECT_TYPENAME(CodeRefCountTable)

   struct StagedCodeRow
   {
      psibase::AccountNumber from;
      psibase::AccountNumber service;
      std::uint64_t          id;
      psibase::Checksum256   codeHash;
      std::uint8_t           vmType    = 0;
      std::uint8_t           vmVersion = 0;

      using Key =
          psibase::CompositeKey<&StagedCodeRow::from, &StagedCodeRow::id, &StagedCodeRow::service>;
      auto key() const { return Key{}(*this); }
      PSIO_REFLECT(StagedCodeRow, from, service, id, codeHash, vmType, vmVersion)
   };
   using StagedCodeTable = psibase::Table<StagedCodeRow, StagedCodeRow::Key{}>;
   PSIO_REFLECT_TYPENAME(StagedCodeTable)

   struct VerifySequenceRow
   {
      std::uint64_t seq;
      PSIO_REFLECT(VerifySequenceRow, seq)
   };
   using VerifySequenceTable = psibase::Table<VerifySequenceRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(VerifySequenceTable)

   /// The execution policy version stamped on code that is deployed without
   /// asking for one. Absent until the chain sets it; then
   /// psibase::defaultVmVersion applies.
   struct DefaultVmVersionRow
   {
      std::uint8_t vmVersion = psibase::defaultVmVersion;
      PSIO_REFLECT(DefaultVmVersionRow, vmVersion)
   };
   using DefaultVmVersionTable = psibase::Table<DefaultVmVersionRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(DefaultVmVersionTable)

   /// The public UI event the service emits (gofractally/psibase#2311) when
   /// the code an account runs changes. It says what the service's query
   /// already tells anybody who asks.
   struct CodeChanged
   {
      /// The event bit of this event among the service's
      static constexpr std::uint64_t eventBit = 1;

      psibase::AccountNumber service;
      /// All zeros: the account no longer has code
      psibase::Checksum256 codeHash  = {};
      std::uint8_t         vmType    = 0;
      std::uint8_t         vmVersion = 0;
      PSIO_REFLECT(CodeChanged, service, codeHash, vmType, vmVersion)
   };

   /// THE MERKLE EVENT OF A CHANGE OF CODE (gofractally/psibase#2482): its
   /// value, packed. Emitted by this service through the `merkle` service
   /// every time the code an account runs changes, whichever action changed
   /// it (`setCode`, by the account's primary account or with that primary's
   /// consent; `setCodeStaged`), so nothing that sets code goes round it.
   /// Code that is set to what the account already runs is no change and
   /// emits nothing.
   ///
   /// The leaf is (emitter `setcode`, key, value): the key is the account,
   /// 8 bytes, little-endian (`codeSetKey`), so the latest event of an
   /// account is asked of `merkle+1` by that key; its proof is kept
   /// `codeSetDays` days.
   ///
   /// Code is content-addressed: `codeHash` is the SHA256 of the module's
   /// bytes as `setCode` was given them. Whoever holds a proof of this event
   /// can check a wasm it is served for the account against it.
   ///
   /// `vmType` and `vmVersion` are what the code row records: the version is
   /// the execution policy the code runs under (a `setCode` that asked for
   /// 0 got the chain's default, and that is what is here).
   ///
   /// Emitted only where a merkle event can be: the `merkle` and `events`
   /// services are installed (they are user packages, installed after this
   /// one), `events` is the event indexer the chain has registered
   /// (`Transact::regEvIdx`) and `events` has opened its tree
   /// (`events.merkleOpen`). So the
   /// code a boot sets before that, and code on a chain without them, has
   /// no merkle event. Nor has a change of the code of `merkle` and `events`
   /// themselves: the emit would run the code being set, and a faulty one
   /// could never be replaced.
   struct CodeSet
   {
      psibase::AccountNumber account;
      /// All zeros: the account no longer has code
      psibase::Checksum256 codeHash  = {};
      std::uint8_t         vmType    = 0;
      std::uint8_t         vmVersion = 0;
      PSIO_REFLECT(CodeSet, definitionWillNotChange(), account, codeHash, vmType, vmVersion)
   };
   /// How long the proof of a CodeSet event is kept: the most `merkle` keeps one.
   inline constexpr std::uint16_t codeSetDays = 30;
   inline std::vector<char>       codeSetKey(psibase::AccountNumber account)
   {
      std::vector<char> key(sizeof(account.value));
      for (std::size_t i = 0; i < key.size(); ++i)
         key[i] = static_cast<char>(account.value >> (8 * i));
      return key;
   }

   /// All compiled code is uploaded to the chain through this service
   struct SetCode : psibase::Service
   {
      /// "setcode"
      static constexpr auto service = psibase::AccountNumber("setcode");

      /// Flags this service must run with
      static constexpr uint64_t serviceFlags = psibase::CodeRow::isPrivileged;

      using Tables = psibase::ServiceTables<CodeRefCountTable,
                                            StagedCodeTable,
                                            VerifySequenceTable,
                                            DefaultVmVersionTable>;

      void init();

      /// This action is called in order to upload compiled service code to the chain
      ///
      /// THE CODE OF A SUB-ACCOUNT IS SET BY ITS PRIMARY ACCOUNT: the primary
      /// sends, or it consented to exactly that code in the same transaction
      /// (`authCode`). That is the rule chains run, in the service's Rust form,
      /// the one that is built. This C++ form does not hold it yet: it still
      /// takes a sub-account's own send and its own consent
      /// (`TODO(cpp-catch-up)` in `SetCode.cpp`).
      ///
      /// * `service`   - The account the code is for. The sender is its primary
      ///                 account (the account itself, unless it is a numbered
      ///                 sub-account: `app` for `app+1`), or that primary
      ///                 pre-authorised exactly this code, VM type and version in
      ///                 this transaction (`authCode`); the authorisation is used
      ///                 up. A sub-account's own send is not enough.
      /// * `vmType`    - Specifies the type of the WebAssembly VM. Currently must be equal to 0.
      /// * `vmVersion` - The execution policy version the code runs under until it is next
      ///                 deployed. 0 asks for the chain's default (see `defaultVmVersion`),
      ///                 which is what gets recorded. Otherwise a version this chain supports.
      /// * `inflatedSize` - The number of bytes `code` inflates to. The node holds the
      ///                 code's row to it when the row is written. 0 where `code` is empty.
      /// * `code`      - The compiled module, compressed: one complete Brotli stream
      ///                 (doc/consensus/claims.md, section 5). No bytes remove the
      ///                 account's code.
      void setCode(psibase::AccountNumber service,
                   uint8_t                vmType,
                   uint8_t                vmVersion,
                   std::uint32_t          inflatedSize,
                   std::vector<char>      code);

      /// A primary account's consent, for the rest of this transaction, to ONE `setCode`
      /// of `service` by any sender, with code whose SHA256 is `codeHash`, under
      /// exactly this `vmType` and `vmVersion` (gofractally/psibase#2482). The
      /// `setCode` that uses it removes it.
      ///
      /// The version is compared as it is recorded: 0 here is the chain's
      /// default (`defaultVmVersion`), and so is 0 in `setCode`. A `setCode`
      /// under another type or version than the consent names is refused.
      ///
      /// The sender must be a primary account, and `service` the sender itself
      /// or one of its numbered sub-accounts (`app` for `app+1`): a sub-account
      /// consents to no code, not even its own.
      ///
      /// Nothing is stored: the consent is held in this service's memory, which
      /// lasts until the transaction ends and is never seen by another one. A
      /// consent that no `setCode` used is gone with the transaction.
      ///
      /// * `service`   - The account whose code may be set
      /// * `codeHash`  - SHA256 of the code as `setCode` is given it (the compressed
      ///                 bytes), as `setCode` records it
      /// * `vmType`    - The type of the WebAssembly VM, as for `setCode`
      /// * `vmVersion` - The execution policy version, as for `setCode`
      void authCode(psibase::AccountNumber service,
                    psibase::Checksum256   codeHash,
                    uint8_t                vmType,
                    uint8_t                vmVersion);

      /// This action is called in order to upload compiled service code to the chain
      ///
      /// The uploaded code will not take effect until the service calls setCodeStaged.
      ///
      /// * `service`   - The service account that the code is intended for. This account is not required to exists when stageCode is called.
      /// * `id`        - A unique id chosen by the sender.
      /// * `vmType`    - Specifies the type of the WebAssembly VM. Currently must be equal to 0.
      /// * `vmVersion` - The execution policy version, as for `setCode`: 0 asks for the chain's
      ///                 default, which is settled now and recorded with the staged code.
      /// * `inflatedSize` - The number of bytes `code` inflates to, as for `setCode`
      /// * `code`      - The compiled module, compressed, as for `setCode`
      void stageCode(psibase::AccountNumber service,
                     std::uint64_t          id,
                     std::uint8_t           vmType,
                     std::uint8_t           vmVersion,
                     std::uint32_t          inflatedSize,
                     std::vector<char>      code);

      /// Removes previously staged code.
      void unstageCode(psibase::AccountNumber service, std::uint64_t id);

      /// Loads compiled service code that was previously uploaded by stageCode
      ///
      /// The sender is the account the code is for. A numbered sub-account
      /// takes staged code only with its primary account's consent to exactly
      /// that code (`authCode`) in the transaction, as for `setCode`.
      ///
      /// * `from`      - The account that staged the code
      /// * `id`        - The id that was passed to `stageCode`
      /// * `vmType`    - Specifies the type of the WebAssembly VM. Currently must be equal to 0.
      /// * `vmVersion` - 0 to accept the version recorded when the code was staged, or that
      ///                 version.
      /// * `codeHash`  - SHA256 of the compiled code
      void setCodeStaged(psibase::AccountNumber from,
                         std::uint64_t          id,
                         std::uint8_t           vmType,
                         std::uint8_t           vmVersion,
                         psibase::Checksum256   codeHash);

      /// The execution policy version recorded for code deployed with `vmVersion` 0.
      std::uint8_t defaultVmVersion();

      /// Sets the version recorded for code deployed with `vmVersion` 0. Code already
      /// deployed keeps the version it has. Only this service's own account may call it.
      void setDefaultVmVersion(std::uint8_t vmVersion);

      /// Sets the flags that a particular service must be run with
      void setFlags(psibase::AccountNumber service, uint64_t flags);

      /// Returns a sequence number that is incremented whenever
      /// the verify services change.
      std::uint64_t verifySeq();
   };
   PSIO_REFLECT(SetCode,
                method(init),
                method(setCode, service, vmType, vmVersion, inflatedSize, code),
                method(authCode, service, codeHash, vmType, vmVersion),
                method(stageCode, service, id, vmType, vmVersion, inflatedSize, code),
                method(unstageCode, service, id),
                method(setCodeStaged, from, id, vmType, vmVersion, codeHash),
                method(setFlags, service, flags),
                method(verifySeq),
                method(defaultVmVersion),
                method(setDefaultVmVersion, vmVersion))

   PSIBASE_REFLECT_TABLES(SetCode, SetCode::Tables)
}  // namespace SystemService
