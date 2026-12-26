#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/claims.hpp>
#include <psibase/crypto.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>
#include <psio/reflect.hpp>

#include <optional>
#include <span>
#include <vector>

// The checkers of THIS chain: which accounts of the table of verifiers
// (psibase/verifier.hpp) hold code the chain runs as verify code, and the id
// of that code. For a service: these read the chain's state (`native`, which
// every service may read).
//
// A claim names its checker by the id of its code (doc/consensus/
// claims-build.md, 3.3 and 3.4). The table of verifiers gives NAMES; the
// functions here tie a name to the chain's own authority. They are the twins
// of Rust's `psibase::verifier::checker_code`, `checker_id` and
// `is_current_checker` (rust/psibase/src/verifier.rs), with the same test,
// and of `claimed_code_id` and `key_claim` (rust/psibase/src/claims.rs).

namespace psibase
{
   /// The code `account` holds, if the account is a verifier of this chain:
   /// its code row is there, carries the flag `isVerify`, names code and has
   /// `vmType` 0. The flag is what ties a NAME of the table of verifiers to
   /// the chain's own authority, which alone sets it (through `setcode`):
   /// any sender can make an account this chain does not have and give it
   /// any code.
   inline std::optional<CodeRow> checkerCode(AccountNumber account)
   {
      auto code = Native::tables(KvMode::read).open<CodeTable>().get(account);
      if (code && (code->flags & CodeRow::isVerify) != 0 && code->codeHash != Checksum256{} &&
          code->vmType == 0)
         return code;
      return std::nullopt;
   }

   /// The id of the code `account` holds, if the account is a verifier of
   /// this chain (`checkerCode`). This is what a claim names to be checked
   /// by that code.
   inline std::optional<CodeId> checkerId(AccountNumber account)
   {
      if (auto code = checkerCode(account))
         return codeId(code->codeHash);
      return std::nullopt;
   }

   /// The id a claim names: the 8 bytes that held an account's number, the
   /// least significant first. The twin of Rust's `claimed_code_id`.
   inline CodeId claimedCodeId(const Claim& claim)
   {
      CodeId id{};
      for (std::size_t i = 0; i < id.size(); ++i)
         id[i] = static_cast<std::uint8_t>(claim.service.value >> (8 * i));
      return id;
   }

   /// The claim for the key `key` (the DER bytes of its
   /// SubjectPublicKeyInfo), to be checked by the code of id `checker`: the
   /// id's 8 bytes where an account's number was, as `claimedCodeId` reads
   /// them back. Whoever forms the claim read the id from the chain's
   /// state. A BLOCK's claim is not formed here: it names a verify
   /// service's account. The twin of Rust's `key_claim`.
   inline Claim keyClaim(const CodeId& checker, std::span<const char> key)
   {
      std::uint64_t number = 0;
      for (std::size_t i = 0; i < checker.size(); ++i)
         number |= std::uint64_t{checker[i]} << (8 * i);
      return Claim{AccountNumber{number}, std::vector<char>(key.begin(), key.end())};
   }

   /// Whether `id` is the id of the code that one of the verifiers allowed
   /// for the key holds now: whether a claim of this id and this key, for a
   /// key that no service stored with an id of its own, is one to take. One
   /// read by key for each verifier the table allows for the key's type
   /// (at most two); no table is looked through. For a service. The twin
   /// of Rust's `is_current_checker`.
   inline bool isCurrentChecker(const CodeId& id, std::span<const unsigned char> spki)
   {
      const auto type = keyType(spki);
      if (!type)
         return false;
      for (auto account : allowedVerifiers(*type))
         if (checkerId(account) == std::optional<CodeId>{id})
            return true;
      return false;
   }
   inline bool isCurrentChecker(const CodeId& id, std::span<const char> spki)
   {
      return isCurrentChecker(
          id, std::span<const unsigned char>{reinterpret_cast<const unsigned char*>(spki.data()),
                                             spki.size()});
   }

   /// HAS A KEY'S CHECKER ASKED ABOUT A PROOF, for a service that checks a
   /// signature for itself (a sign-in; not a transaction's claim, which the
   /// node checks). The node runs the code `id` names, whichever account
   /// holds it or none, as it runs the code a transaction's claim names
   /// (`call` in the run mode `verify`: doc/consensus/claims-build.md,
   /// 3.5), and this answers whether that code ACCEPTED: `true` only where
   /// it returned exactly the one byte 01. `false` where the code aborted
   /// (this service runs on), returned nothing, or returned any other
   /// value of any size. Where the node itself refuses the question (the
   /// chain does not hold the code, a limit, a trap), this service's run
   /// ends, as after a call to an account with no code.
   ///
   /// WHAT A `true` PROVES. The node runs whatever stored code `id` names,
   /// and code that accepts everything is one upload away: `true` says
   /// that THAT code accepted, and by itself nothing about anybody.
   ///
   /// A caller that takes `true` as proof of an ACCOUNT's key MUST FIRST
   /// HAVE HAD THIS ID AND THIS KEY MATCHED AGAINST THE CHAIN'S RECORD OF
   /// THE ACCOUNT, read at the time of asking: the answer of the account's
   /// auth service for the claim (`auth-sig` takes a claim only where it
   /// stored the key beside this same id). A caller that takes it as proof
   /// of a key no service stored must have the id from the chain's state
   /// itself: the id of a checker this chain has for the key's type now
   /// (`checkerId` of an allowed verifier; an id that `isCurrentChecker`
   /// accepts).
   ///
   /// A `true` from code that only the request names proves nothing about
   /// anybody: a claim the account's auth service did not need, any claim
   /// of an account whose auth service takes every claim, an id handed in
   /// by whoever asks to be let in. A caller may ask such code (a sign-in
   /// asks the code of every claim it carries, and is refused where one
   /// says no) and must let nobody in on its yes. A node-local service
   /// reads an id from the chain's state each time; it does not keep one
   /// in its own data.
   ///
   /// `signedHash`: the 32 bytes that were signed. `key`: the key as a
   /// claim holds it. It is `verifySys` that is asked, as the service that
   /// runs (`getReceiver`). Only the generated entry sets that
   /// (`PSIBASE_DISPATCH`, psibase/dispatch.hpp): a service with an entry
   /// written by hand would ask as account 0, which the node refuses to
   /// every service without the privilege to name another sender, ending
   /// its run; so it fails closed. An answer here is this run's: it does
   /// not say what the node will answer for a transaction's claim of the
   /// same id (the state, the stack and the count differ: 3.5).
   ///
   /// This is the SDK's one way to ask in the run mode `verify`: `callInto`
   /// and every call above it abort where they are handed
   /// `CallFlags::runModeVerify`. For a service (it is defined in the
   /// service library, service/src/callInto.cpp). The twin of Rust's
   /// `psibase::checker_accepts` (rust/psibase/src/verifier.rs).
   bool checkerAccepts(const CodeId&         id,
                       const Checksum256&    signedHash,
                       std::span<const char> key,
                       std::span<const char> proof);

   /// One checker of this chain: an account of the table of verifiers and
   /// the id of the code it holds now. Packed it is 16 bytes and nothing
   /// else, the account's number (little-endian) and then the id's 8 bytes
   /// in order: one entry of what `GET /common/checkers` answers
   /// (doc/consensus/claims-build.md, 3.4; doc/consensus/vectors/
   /// checkers.json).
   struct Checker
   {
      AccountNumber account;
      CodeId        codeId = {};

      friend bool operator==(const Checker&, const Checker&) = default;
      PSIO_REFLECT(Checker, definitionWillNotChange(), account, codeId)
   };

   /// Every checker of this chain, in the order of the table of verifiers:
   /// the key types in the order of `keyTypes`, and for each type its
   /// allowed verifiers, the default first. An account of the table that is
   /// not a verifier of this chain (`checkerCode`) has no entry. A read by
   /// key for each name of the table; the table is not looked through.
   inline std::vector<Checker> checkers()
   {
      std::vector<Checker> result;
      for (auto type : keyTypes)
         for (auto account : allowedVerifiers(type))
            if (auto id = checkerId(account))
               result.push_back(Checker{account, *id});
      return result;
   }
}  // namespace psibase
