#include <psibase/stateDeltaJoin.hpp>

#include <psibase/deploymentTree.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/stateDeltaMerger.hpp>

#include <fstream>
#include <limits>

namespace psibase::state_delta
{
   namespace
   {
      void must(bool ok, const char* why)
      {
         if (!ok)
            throw Fault(why);
      }

      // As every header: it has the root of the deployment tree
      // (doc/consensus/deployment-directory.md, section 2). Fault, with
      // the rule's own text: it has none.
      Checksum256 deploymentRootOf(const BlockHeader& header)
      {
         if (!header.deploymentRoot)
            throw Fault(std::string(deployment::noDeploymentRoot));
         return *header.deploymentRoot;
      }

      // The state deltas made holds the tree its head names (7.2 of the
      // same document): the root row names `root`, the root in the head's
      // header, and is absent where that is the root of a tree with no
      // leaf. The root row is what is compared: the rows of the tree came
      // in the deltas, each held to its form, and are not walked.
      void deploymentRootHeld(Database& database, const Checksum256& root)
      {
         try
         {
            deployment::checkRoot(database, root);
         }
         catch (const deployment::Refusal& e)
         {
            throw Fault(e.what());
         }
      }

      StateDeltaRef referenceOf(View bytes)
      {
         const auto ref = fileId(bytes).ref;
         return StateDeltaRef{ref.id, ref.size};
      }

      void add(Applied& total, const Applied& applied)
      {
         for (int i = 0; i < 3; ++i)
            total.records[i] += applied.records[i];
      }

      bool sameConsensus(const JointConsensus& a, const JointConsensus& b)
      {
         return psio::to_pssz(a) == psio::to_pssz(b);
      }

      // The status row of the state after a delta. The row is a peer's
      // bytes, and the header that names them may be the peer's word
      // too: it is read only if it is a row a block may write
      // (verifyStatusRow, NativeFunctions.cpp). Fault: it is not.
      std::optional<StatusRow> statusAfter(Database& database)
      {
         const auto row = database.kvGetRaw(StatusRow::db, psio::encode(psio::key{}, statusKey()));
         if (!row)
            return std::nullopt;
         if (!psio::validate_strict<StatusRow>(psio::pssz{}, *row).ok())
            throw Fault("state delta: the state's status row is not a status row");
         return psio::from_pssz<StatusRow>(psio::trusted{std::span<const char>{*row}});
      }

      // Whether the head the status row names has the id of its header:
      // of the header's bytes as they lie in the row that was applied (P
      // of doc/consensus/header-v2.md), not of a header read from them
      // and packed again. False as well where those bytes are not exactly
      // a header's. (The twin of head_id_is_of_its_header.)
      bool headIdIsOfItsHeader(Database& database)
      {
         const auto row = database.kvGetRaw(StatusRow::db, psio::encode(psio::key{}, statusKey()));
         if (!row)
            return false;
         try
         {
            const auto head = packedStatusHead(*row);
            return head && packedHeaderBlockId(head->header) == head->blockId;
         }
         catch (std::exception&)
         {
            return false;
         }
      }

      Joined applySetNaming(SharedDatabase&       shared,
                            const WriterPtr&      writer,
                            std::span<const View> deltas,
                            std::uint32_t         checkpoint,
                            const HeadDelta*      headDelta)
      {
         Database database{shared, shared.getHead()};
         auto     session = database.startWrite(writer);
         must(!database.kvGetRaw(StatusRow::db, psio::encode(psio::key{}, statusKey())),
              "delta set: this store has a state already");
         must(!deltas.empty(), "delta set: no delta");
         Applied       total{.first = firstBlock};
         std::uint32_t next = firstBlock;
         for (const auto& bytes : deltas)
         {
            const auto applied = apply(database, bytes);
            must(applied.first == next, "delta set: a delta does not begin after the one before it");
            must(applied.last != std::numeric_limits<std::uint32_t>::max(),
                 "delta set: a range that ends at the last block number");
            next       = applied.last + 1;
            total.last = applied.last;
            add(total, applied);
         }
         must(total.last == checkpoint, "delta set: the deltas do not end at the checkpoint");
         const auto after = statusAfter(database);
         if (!after || !after->head)
            throw Fault("delta set: the state has no head block");
         const auto& head = *after->head;
         must(head.header.blockNum == checkpoint,
              "delta set: the state is not the state of the checkpoint");
         must(headIdIsOfItsHeader(database),
              "delta set: the state's head has another id than its header");
         // As for one delta: the head has the root of the deployment tree
         // and the state's root row names it.
         deploymentRootHeld(database, deploymentRootOf(head.header));
         // The light tree of a block within a change of consensus holds
         // the auth services of the outgoing producers as they were when
         // the change began: a set does not carry them.
         must(!after->consensus.next, setWithinChange);
         database.setPrevAuthServices(nullptr);
         std::optional<StateDeltaRef> named;
         if (headDelta)
         {
            const auto reference = referenceOf(headDelta->bytes);
            Reader     range{headDelta->bytes};
            must(range.first() == checkpoint && range.last() == checkpoint,
                 "delta set: not the delta of the checkpoint's own block");
            must(headDelta->nextHeader->previousDelta == std::optional{reference},
                 "delta set: the delta of the checkpoint's block is not the one the header of "
                 "the next block names");
            must(headDelta->nextHeader->blockNum == checkpoint + 1 &&
                     headDelta->nextHeader->previous == head.blockId,
                 "delta set: the state is not the state of the block the next header builds on");
            (void)deploymentRootOf(*headDelta->nextHeader);
            if (headDelta->store)
               writeBlockDelta(*headDelta->store, head.blockId, headDelta->bytes);
            named = reference;
         }
         // One publication: the head's entry, with what names its delta,
         // then the head
         auto revision = session.writeRevision(head.blockId, named);
         shared.setHead(*writer, revision);
         shared.removeRevisions(*writer, head.blockId);
         return Joined{head, total};
      }
   }  // namespace

   void writeBlockDelta(const std::filesystem::path& deltas, const Checksum256& id, View bytes)
   {
      std::error_code ec;
      std::filesystem::create_directories(deltas, ec);
      const auto path    = blockDeltaFile(deltas, id);
      auto       partial = path;
      partial.replace_extension("partial");
      {
         std::ofstream out{partial, std::ios::binary | std::ios::trunc};
         out.write(reinterpret_cast<const char*>(bytes.data()),
                   static_cast<std::streamsize>(bytes.size()));
         out.close();
         if (!out)
            throw Fault(deltas.string() + ": " + partial.filename().string() +
                        " cannot be written");
      }
      std::filesystem::rename(partial, path, ec);
      if (ec)
         throw Fault(deltas.string() + ": " + ec.message());
   }

   Joined applyBlockDeltas(SharedDatabase&                shared,
                           const WriterPtr&               writer,
                           std::span<const DeltaWithNext> deltas,
                           const std::filesystem::path*   store)
   {
      Applied                  total;
      std::optional<BlockInfo> resultHead;
      std::size_t              next = 0;
      while (next < deltas.size())
      {
         // One transaction of the store
         Database                     database{shared, shared.getHead()};
         auto                         session = database.startWrite(writer);
         auto                         status  = database.kvGet<StatusRow>(StatusRow::db, statusKey());
         std::optional<BlockInfo>     head;
         std::optional<StateDeltaRef> headDelta;
         while (next < deltas.size())
         {
            const auto& bytes      = deltas[next].bytes;
            const auto& nextHeader = *deltas[next].nextHeader;
            const auto  reference  = referenceOf(bytes);
            must(nextHeader.previousDelta == std::optional{reference},
                 "state delta: these are not the bytes the header of the next block names");
            const std::uint32_t blockNum =
                status && status->head ? status->head->header.blockNum + 1 : firstBlock;
            must(nextHeader.blockNum == blockNum + 1,
                 "state delta: the header is not of the block after the delta's");
            auto       one     = database.startWrite(writer);
            const auto applied = apply(database, bytes);
            must(applied.first == blockNum && applied.last == blockNum,
                 "state delta: not the delta of the block after this node's head");
            auto after = statusAfter(database);
            if (!after || !after->head)
               throw Fault("state delta: the state has no head block");
            const auto& newHead = *after->head;
            must(newHead.header.blockNum == blockNum,
                 "state delta: the state is not the state of the delta's block");
            // The block must build on the one whose state this is: a
            // delta of another fork's block of the same number is named
            // by that fork's header as well as this one is by its own.
            if (status && status->head)
               must(newHead.header.previous == status->head->blockId,
                    "state delta: the delta's block does not build on this node's head");
            must(newHead.blockId == nextHeader.previous,
                 "state delta: the state is not the state of the block the next header builds on");
            must(headIdIsOfItsHeader(database),
                 "state delta: the state's head has another id than its header");
            // The head the delta makes and the header that names the
            // delta each have the root of the deployment tree, and the
            // state's root row names the head's.
            {
               const auto root = deploymentRootOf(newHead.header);
               (void)deploymentRootOf(nextHeader);
               deploymentRootHeld(database, root);
            }
            const bool changed = !status || !sameConsensus(status->consensus, after->consensus);
            if (changed && head)
            {
               // It begins a transaction of its own: taken back here (the
               // nested session is abandoned) and applied again.
               break;
            }
            one.commit();
            // The block's light tree, as executing the block leaves it
            // (BlockContext::start, writeRevision): the auth services of
            // the outgoing producers are there while a consensus change
            // is under way, from the block that begins it.
            const bool hadNext = status && status->consensus.next;
            if (!after->consensus.next)
               database.setPrevAuthServices(nullptr);
            else if (!hadNext && !after->consensus.current.services.empty() &&
                     !database.getPrevAuthServices())
               database.setPrevAuthServices(database.getBaseAuthServices());
            if (store)
               writeBlockDelta(*store, newHead.blockId, bytes);
            if (total.last == 0)
               total.first = applied.first;
            total.last = applied.last;
            add(total, applied);
            head      = newHead;
            headDelta = reference;
            status    = std::move(after);
            ++next;
            if (changed)
               break;
         }
         // One publication: the block's entry and the head. What names
         // the delta of the new head is a part of its entry: the node
         // holds the header of the next block to it.
         auto revision = session.writeRevision(head->blockId, headDelta);
         shared.setHead(*writer, revision);
         // The state of the block before is not kept.
         shared.removeRevisions(*writer, head->blockId);
         resultHead = std::move(head);
      }
      if (!resultHead)
         throw Fault("state delta: no delta to apply");
      return Joined{*resultHead, total};
   }

   Joined applyBlockDelta(SharedDatabase&              shared,
                          const WriterPtr&             writer,
                          View                         bytes,
                          const BlockHeader&           nextHeader,
                          const std::filesystem::path* store)
   {
      const DeltaWithNext one{bytes, &nextHeader};
      return applyBlockDeltas(shared, writer, std::span{&one, 1}, store);
   }

   Joined applySet(SharedDatabase&       shared,
                   const WriterPtr&      writer,
                   std::span<const View> deltas,
                   std::uint32_t         checkpoint)
   {
      return applySetNaming(shared, writer, deltas, checkpoint, nullptr);
   }

   Joined applySetWithHeadDelta(SharedDatabase&       shared,
                                const WriterPtr&      writer,
                                std::span<const View> deltas,
                                std::uint32_t         checkpoint,
                                const HeadDelta&      headDelta)
   {
      return applySetNaming(shared, writer, deltas, checkpoint, &headDelta);
   }

   void finishJoin(SharedDatabase& shared, const WriterPtr& writer, const BlockInfo& head)
   {
      LogTruncateRow row{head.header.blockNum};
      shared.kvPutSubjective(*writer, LogTruncateRow::db, psio::to_key(row.key()),
                             psio::to_pssz(row));
   }
}  // namespace psibase::state_delta
