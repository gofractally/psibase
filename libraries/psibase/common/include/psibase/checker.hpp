#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/claims.hpp>
#include <psibase/crypto.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>
#include <psio/reflect.hpp>

#include <optional>
#include <vector>

// The checkers of THIS chain: which accounts of the table of verifiers
// (psibase/verifier.hpp) hold code the chain runs as verify code, and the id
// of that code. For a service: these read the chain's state (`native`, which
// every service may read).
//
// A claim names its checker by the id of its code (doc/consensus/
// claims-build.md, 3.3 and 3.4). The table of verifiers gives NAMES; the
// functions here tie a name to the chain's own authority. They are the twins
// of Rust's `psibase::verifier::checker_code` and `checker_id`
// (rust/psibase/src/verifier.rs), with the same test.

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
