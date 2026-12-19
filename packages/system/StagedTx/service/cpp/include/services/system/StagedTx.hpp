#pragma once

#include <psibase/Service.hpp>

namespace SystemService
{
   struct ActionList
   {
      std::vector<psibase::Action> actions;
   };
   PSIO_REFLECT(ActionList, actions)

   struct StagedTx
   {
      uint32_t               id;
      psibase::Checksum256   txid;
      uint32_t               propose_block;
      // The time of the block it was proposed in, as the service's row has
      // it (service/src/db.rs): a block's time, so it changes with the
      // header's (gofractally/psibase#2581) and with the Rust service.
      psibase::BlockTime     propose_date;
      psibase::AccountNumber proposer;
      ActionList             action_list;
      bool                   auto_exec;
   };
   PSIO_REFLECT(StagedTx, id, txid, propose_block, propose_date, proposer, action_list, auto_exec)

   /// An account that stood behind a responder when it responded, with its
   /// authSequence then.
   struct Backer
   {
      psibase::AccountNumber account;
      uint64_t               seq;
   };
   PSIO_REFLECT(Backer, account, seq)

   struct Response
   {
      uint32_t               id;
      psibase::AccountNumber account;
      uint64_t               seq;
      bool                   accepted;
      /// The accounts that stood behind the responder when the response
      /// was made (those its auth service names as its delegates, and
      /// theirs), each with its authSequence then: the response counts
      /// only while none has changed.
      std::vector<Backer> backers;
   };
   PSIO_REFLECT(Response, id, account, seq, accepted, backers)

   /// A service for staged transaction proposal and execution
   ///
   /// A staged transaction allows an account (the proposer) to propose a set of
   /// actions to be executed by another account (the executor). The set of actions
   /// proposed is known as the staged transaction. The staged transaction is not
   /// executed unless and until the executor's auth service authorizes the execution.
   ///
   /// The rules for authorization may vary depending on the staged-tx policy enforced
   /// by the executor's auth service.
   ///
   /// This can be used, for example, to propose a transaction on behalf of an account
   /// that is only authorized by the combined authorization of multiple other accounts
   /// (a.k.a. a "multi-sig" or multi-signature transaction), among many other uses.
   struct StagedTxService : public psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber("staged-tx");

      void init();

      /// Proposes a new staged transaction containing the specified actions.
      /// Returns the ID of the database record containing the staged transaction.
      ///
      /// * `actions` - The actions to be staged
      /// * `auto_exec`: Enables automatic execution as soon as the transaction has enough approvals
      uint32_t propose(const std::vector<psibase::Action>& actions, bool auto_exec);

      /// Removes (deletes) a staged transaction
      ///
      /// A staged transaction can only be removed by its proposer.
      ///
      /// * `id`: The ID of the database record containing the staged transaction
      /// * `txid`: The unique txid of the staged transaction
      void remove(uint32_t id, psibase::Checksum256 txid);

      /// Indicates that the caller accepts the specified staged transaction
      ///
      /// Depending on the staging rules enforced by the auth service of the sender
      /// of the staged transaction, this could result in the execution of the transaction.
      ///
      /// * `id`: The ID of the database record containing the staged transaction
      /// * `txid`: The unique txid of the staged transaction
      void accept(uint32_t id, psibase::Checksum256 txid);

      /// Indicates that the caller rejects the staged transaction
      ///
      /// * `id`: The ID of the database record containing the staged transaction
      /// * `txid`: The unique txid of the staged transaction
      void reject(uint32_t id, psibase::Checksum256 txid);

      /// Executes a transaction
      ///
      /// This is only needed when automatic execution is disabled
      ///
      /// * `id`: The ID of the database record containing the staged transaction
      /// * `txid`: The unique txid of the staged transaction
      void execute(uint32_t id, psibase::Checksum256 txid);

      /// Gets a staged transaction by id.
      ///
      /// * `id`: The ID of the database record containing the staged transaction
      StagedTx get_staged_tx(uint32_t id);

      struct Events
      {
         struct History
         {
            void updated(
                psibase::Checksum256   txid,       // The txid of the staged transaction
                psibase::AccountNumber actor,      // The sender of the action causing the event
                psibase::BlockTime     datetime,   // The time of the event emission (its block's)
                std::string            event_type  // The type of event
            );
         };
      };
   };

   // clang-format off
   PSIO_REFLECT(StagedTxService,
      method(init),
      method(propose, actions, auto_exec),
      method(remove, id, txid),
      method(accept, id, txid),
      method(reject, id, txid),
      method(execute, id, txid),
      method(get_staged_tx, id),
   );
   PSIBASE_REFLECT_HISTORY_EVENTS(StagedTxService,
      method(updated, txid, actor, datetime, attr(event_type, utf8)),
   );
   // clang-format on

}  // namespace SystemService
