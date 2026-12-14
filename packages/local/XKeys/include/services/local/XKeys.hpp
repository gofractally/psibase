#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>

namespace LocalService
{
   struct KeyRow
   {
      // sha256(spki)
      psibase::Checksum256                   id;
      psibase::AccountNumber                 owner;
      SystemService::AuthSig::PrivateKeyInfo key;

      using ByOwner = psibase::CompositeKey<&KeyRow::owner, &KeyRow::id>;
      PSIO_REFLECT(KeyRow, id, owner, key)
   };
   using KeyTable = psibase::Table<KeyRow, KeyRow::ByOwner{}>;
   PSIO_REFLECT_TYPENAME(KeyTable)

   struct XKeys : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-keys"};
      using Subjective              = psibase::SubjectiveTables<KeyTable>;

      /// Creates a new key pair and returns the public key
      ///
      /// The key can only be used by the caller
      SystemService::AuthSig::SubjectPublicKeyInfo newKey();

      /// Deletes a private key
      ///
      /// The key must have been created by the caller
      void deleteKey(SystemService::AuthSig::SubjectPublicKeyInfo key);

      /// Signs a transaction
      ///
      /// All the required keys myst have been created by the caller.
      ///
      /// The transaction is not sequenced (gofractally/psibase#2512): it
      /// names the head block and expires a few seconds after the HEAD
      /// BLOCK's time. That is the chain's time, not this computer's
      /// clock: the chain accepts an expiration that is after the time of
      /// the block that takes the transaction and at most
      /// `SystemService::hashWindow` after it. Sign just before the
      /// transaction is sent; one that waited too long is signed again.
      psibase::SignedTransaction signTx(std::vector<psibase::Action> actions);

      /// Like signTx, for a transaction that someone else submits: it
      /// expires `seconds` after the head block's time, 1 to
      /// `SystemService::hashSignAhead` (8), the most a signer may give,
      /// instead of the few seconds signTx allows for a transaction the
      /// node pushes itself.
      psibase::SignedTransaction signTxFor(std::vector<psibase::Action> actions,
                                           std::uint32_t                seconds);

      /// Asks a service something AS AN ACCOUNT THE CALLER HOLDS THE KEYS
      /// OF: calls `action` with `action.sender` as its sender, where the
      /// caller runs, and returns what the action returned (packed).
      ///
      /// For what a service tells an account about itself and nobody else
      /// (its balance, its fuel). The caller must be a service of this
      /// node, and the keys it created here must authorize `action.sender`
      /// for the action, exactly as for signTx: whoever may sign a
      /// transaction as the account may ask as it. Nothing is signed and
      /// nothing is sent to the chain; a call made while answering a
      /// request changes no chain state.
      std::vector<char> askAs(psibase::Action action);
   };
   PSIO_REFLECT(XKeys,
                method(newKey),
                method(deleteKey, key),
                method(signTx, actions),
                method(signTxFor, actions, seconds),
                method(askAs, action))
   PSIBASE_REFLECT_TABLES(XKeys, XKeys::Subjective)
}  // namespace LocalService
