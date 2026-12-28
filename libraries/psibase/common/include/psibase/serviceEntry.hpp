#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/block.hpp>

#include <span>
#include <string_view>

namespace psibase
{
   static constexpr auto transactionServiceNum = AccountNumber("transact");
   static constexpr auto proxyServiceNum       = AccountNumber("x-http");
   // The local service that posts runs; native takes a RunOriginRow from
   // its code only.
   static constexpr auto runServiceNum = AccountNumber("x-run");

   struct ProcessTransactionArgs
   {
      psio::shared_pssz<Transaction> transaction;
      PSIO_REFLECT(ProcessTransactionArgs, transaction)
   };

   struct VerifyArgs
   {
      Checksum256       transactionHash;
      Claim             claim;
      std::vector<char> proof;
      PSIO_REFLECT(VerifyArgs, transactionHash, claim, proof)
   };

   // What an action that names code by its hash is refused with where its
   // `service` is not 0 (doc/consensus/claims-build.md, H.5): at the root
   // of a verify run, in a call by verify code, in a service's question.
   // Rust: psibase::BY_HASH_HAS_SERVICE_0.
   inline constexpr std::string_view byHashHasService0 =
       "an action that names code by its hash has service 0";

   // What a verify run's root action is refused with where its `sender` is
   // not 0: code named by its hash is told nothing of who called it. Rust:
   // psibase::VERIFY_RUN_HAS_SENDER_0.
   inline constexpr std::string_view verifyRunHasSender0 = "a verify run has sender 0";

   // What an action that names code is refused with where its data is
   // shorter than a hash: the same three places. Rust:
   // psibase::BY_HASH_HAS_THE_HASH.
   inline constexpr std::string_view byHashHasTheHash =
       "an action that names code has the code's 32-byte hash before its arguments";

   // AN ACTION THAT NAMES CODE BY ITS HASH, and no account
   // (doc/consensus/claims-build.md, H.5), AS IT IS ENTERED: `sender` 0,
   // `service` 0, the method, and as data the 32 bytes of the code's hash
   // followed by the arguments. A trace records this action; the code is
   // handed the same action without the 32 bytes (`codeNamed` gives both
   // parts).
   //
   // THE ONE PLACE THAT FORMS SUCH AN ACTION, for everything written in
   // C++: the entry of a claim's code (`makeVerify`), a call by verify
   // code, a service's question (which then writes its own account as the
   // sender, as the rule of every call asks of it), a test's own method.
   // No other line writes `service` 0 beside a hash. The twin of Rust's
   // `action_by_hash` (rust/psibase/src/service_entry.rs).
   Action actionByHash(const Checksum256&    codeHash,
                       MethodNumber          method,
                       std::span<const char> arguments);

   // What `codeNamed` and `verifyRunNames` answer: the code an action by
   // hash names and the arguments the code is handed, or the text the
   // action is refused with. `arguments` are bytes of the action that was
   // asked about, and are good for as long as that action is.
   struct CodeNamed
   {
      Checksum256           codeHash = {};
      std::span<const char> arguments;
      // Empty where the action names code; one of the three texts above
      // where it does not.
      std::string_view refusal;
      explicit         operator bool() const { return refusal.empty(); }
   };

   // THE CODE AN ACTION BY HASH NAMES, and the arguments the code is
   // handed: the first 32 bytes of the action's data, and what follows
   // them. Refused where the action's `service` is not 0
   // (`byHashHasService0`) or its data is shorter than 32 bytes
   // (`byHashHasTheHash`), in that order. The sender is not asked here: a
   // service's question carries the asker's account (`verifyRunNames` asks
   // it of a run's root).
   //
   // THE ONE PLACE THAT TAKES THE HASH OUT, for everything written in C++:
   // no other line reads 32 bytes off the front of an action's data. The
   // twin of Rust's `code_named`.
   CodeNamed codeNamed(const Action& action);

   // `codeNamed` for THE ROOT OF A VERIFY RUN, which is entered by nobody:
   // the action's `service` is 0, its `sender` is 0 (`verifyRunHasSender0`)
   // and its data begins with the hash, asked in that order. The twin of
   // Rust's `verify_run_names`.
   CodeNamed verifyRunNames(const Action& action);

   // The action native code runs to check one proof: an action by hash
   // (`actionByHash`) that names the claim's code, method `verifySys`, the
   // three arguments packed as a tuple after the hash. The hash is there
   // twice, before the arguments and in the claim inside them. The twin of
   // Rust's `make_verify`.
   Action makeVerify(const Checksum256&    transactionHash,
                     const Claim&          claim,
                     std::span<const char> proof);

   // `makeVerify` for proof `idx` of a transaction: the action that enters
   // the code the transaction's claim `idx` names BY ITS HASH. The twin of
   // Rust's `make_verify_for`.
   //
   // IT HAS A NAME OF ITS OWN SINCE THE ACTION IT MAKES CHANGED. This
   // function was an overload of `makeVerify` with these same arguments,
   // and the action it made entered an ACCOUNT, the one the claim named:
   // `service` was that account. The action it makes now has `service` 0
   // and the hash before its arguments, and is run by entering the code
   // the hash names (`verifyRunNames`), never an account. A caller written
   // for the action of before would compile unchanged against the old
   // name and enter account 0; under this name it does not compile until
   // it is moved.
   Action makeVerifyByHash(const SignedTransaction& trx,
                           const Checksum256&       transactionHash,
                           std::size_t              idx);
}  // namespace psibase
