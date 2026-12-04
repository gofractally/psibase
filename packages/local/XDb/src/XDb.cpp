#include <services/local/XDb.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>

#include <vector>

using namespace psibase;
using namespace LocalService;

namespace
{
   bool isRead(KvMode mode)
   {
      return mode == KvMode::read || mode == KvMode::readWrite;
   }
   bool isWrite(KvMode mode)
   {
      return mode == KvMode::write || mode == KvMode::readWrite;
   }

   // These are lookups made whenever a service opens a node-local table.
   // A read needs no section: outside one it is a read of what was
   // published last and takes no lock (gofractally/psibase#2276).
   //
   // A service opens many tables in one request or transaction, and each
   // open asks the same thing of the same row. What was read of a sender's
   // code rows is kept for as long as this instance lives: one request,
   // callback or transaction, whose TransactionContext owns the instance
   // and frees it at its end (gofractally/psibase#2402).
   //
   // What is kept:
   // - the node-local row, until somebody is handed the node-local native
   //   tables to write through this service; from then on it is read every
   //   time. (A privileged local service that opens those tables with the
   //   node's kvOpen itself, as this one does to read them, is not seen
   //   here: its change shows in the next request.)
   // - of the chain's row only "not privileged", which can only refuse. "Privileged" is
   //   what lets a service that is not local write, and the chain's row
   //   can change under this instance without it seeing the write (a
   //   transaction that takes the flag away), so that answer is read
   //   again every time it is needed.
   struct SenderCode
   {
      AccountNumber sender;
      // The node-local code row (nativeSubjective)
      bool haveLocal         = false;
      bool isLocal           = false;
      bool isLocalPrivileged = false;
      // The chain's code row (native) was read and did not say privileged
      bool notPrivileged = false;
   };
   std::vector<SenderCode> senders;
   // Set once anybody has been handed the node-local native tables to
   // write: the local code rows may change under what is kept, so from then
   // on they are read every time.
   bool localCodeMayChange = false;

   SenderCode& codeOf(AccountNumber sender)
   {
      for (auto& entry : senders)
         if (entry.sender == sender)
            return entry;
      senders.push_back(SenderCode{.sender = sender});
      return senders.back();
   }

   SenderCode& localCodeOf(AccountNumber sender)
   {
      auto& entry = codeOf(sender);
      if (!entry.haveLocal || localCodeMayChange)
      {
         auto row = Native::subjectiveDirect(KvMode::read).open<CodeTable>().get(sender);
         entry.haveLocal         = true;
         entry.isLocal           = row.has_value();
         entry.isLocalPrivileged = row && (row->flags & CodeRow::isPrivileged);
      }
      return entry;
   }

   bool isLocal(AccountNumber sender)
   {
      return localCodeOf(sender).isLocal;
   }

   bool isLocalPrivileged(AccountNumber sender)
   {
      return localCodeOf(sender).isLocalPrivileged;
   }
   bool isPrivileged(AccountNumber sender)
   {
      auto& entry = codeOf(sender);
      if (entry.notPrivileged)
         return false;
      auto row        = Native::tablesDirect(KvMode::read).open<CodeTable>().get(sender);
      bool privileged = row && (row->flags & CodeRow::isPrivileged);
      entry.notPrivileged = !privileged;
      return privileged;
   }

}  // namespace

UniqueKvHandle XDb::open(DbId db, psio::pssz_view<std::vector<char>> prefixView, KvMode mode)
{
   auto prefix        = std::span<const char>(prefixView);
   auto sender        = getSender();
   auto requirePrefix = [&]
   {
      auto expected = psio::to_key(sender);
      if (!std::ranges::starts_with(prefix, expected))
      {
         abortMessage("key prefix must match service");
      }
   };
   if (db == DbId::subjective || db == DbId::session || db == DbId::temporary)
   {
      requirePrefix();
      if (isWrite(mode) && !isLocal(sender) && !isPrivileged(sender))
      {
         abortMessage("Service cannot write this db");
      }
   }
   else if (db == DbId::nativeSubjective || db == DbId::nativeSession)
   {
      if (!isLocalPrivileged(sender))
      {
         abortMessage("Service cannot access this db");
      }
      if (db == DbId::nativeSubjective && isWrite(mode))
      {
         localCodeMayChange = true;
      }
   }
   else if (db == DbId::native)
   {
      if (isWrite(mode))
      {
         abortMessage("Service cannot write this db");
      }
   }
   else
   {
      abortMessage("Service cannot open this db");
   }

   return UniqueKvHandle{psibase::kvOpen(db, prefix, mode)};
}

PSIBASE_DISPATCH(XDb)
