#include <psibase/deltaProof.hpp>

#include <psibase/ForkDb.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/db.hpp>
#include <psibase/log.hpp>

#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <charconv>
#include <cstdlib>
#include <stdexcept>
#include <string>

namespace psibase::delta_proof
{
   namespace
   {
      // A row of the node's own, read back
      template <typename T>
      T rowOf(std::span<const char> bytes, const char* what)
      {
         if (!psio::validate_strict<T>(psio::pssz{}, bytes).ok())
            throw std::runtime_error(std::string(what) + ": the row is not one");
         return psio::from_pssz<T>(bytes);
      }

      const char inheritedText[] = "the headers this node was given when it joined";

      std::vector<std::vector<char>> inheritedOf(std::span<const char> bytes)
      {
         return rowOf<std::vector<std::vector<char>>>(bytes, inheritedText);
      }

      bool same(std::span<const char> a, std::span<const char> b)
      {
         return a.size() == b.size() && std::equal(a.begin(), a.end(), b.begin());
      }
   }  // namespace

   std::vector<char> inheritedKey()
   {
      const auto key = psio::to_key(BlockNum{0});
      return {key.begin(), key.end()};
   }

   std::optional<DeltaSetProof> build(SharedDatabase& shared, std::optional<BlockNum> before)
   {
      Database   database{shared, shared.getHead()};
      auto       reading   = database.startRead();
      const auto inherited = inheritedKey();
      // The newest record that has its proof. (What a read gives is the
      // database's until its next read: it is taken out before that.)
      std::optional<DeltaRevealRecord> reveal;
      {
         std::size_t looked = 0;
         auto        found  = database.kvMaxRaw(DbId::deltaReveal, {});
         while (found)
         {
            const std::vector<char> key(found->key.begin(), found->key.end());
            if (key == inherited)
               break;
            auto record = rowOf<DeltaRevealRecord>(found->value, "DeltaRevealRecord");
            // One this node can also give the tail of: the joiner asks it
            // for the block deltas from the set's checkpoint on, each with
            // the header of the block after. A node that joined has those
            // from the block it began to run at, so not for the record it
            // was given itself: it gives its first own record after that.
            const bool hasTail =
                record.through != std::numeric_limits<BlockNum>::max() &&
                database.kvGetRaw(DbId::blockLog, psio::to_key(BlockNum{record.through + 1}))
                    .has_value();
            if (record.proofKind != DeltaRevealRecord::none && hasTail &&
                (!before || record.through < *before))
            {
               reveal = std::move(record);
               break;
            }
            if (++looked > 4 * std::size_t{ProducerChangeRecord::maxFinalityDistance})
               break;
            found = database.kvLessThanRaw(DbId::deltaReveal, key, 0);
         }
      }
      if (!reveal)
         return {};
      // The changes of the producers that ended before it: those this
      // node was given when it joined (keep), then its own.
      std::vector<std::vector<char>> changes;
      if (auto bytes = database.kvGetRaw(DbId::deltaReveal, inherited))
         changes = inheritedOf(*bytes);
      BlockNum last = 0;
      if (!changes.empty())
      {
         const std::span<const char> bytes{changes.back()};
         if (!psio::validate_strict<SignedBlock>(psio::pssz{}, bytes).ok())
            throw std::runtime_error(std::string(inheritedText) + ": the last is not a block");
         last = psio::from_pssz<SignedBlock>(bytes).block.header.blockNum;
      }
      std::vector<char> from;
      while (auto row = database.kvGreaterEqualRaw(DbId::producerChange, from, 0))
      {
         from.assign(row->key.begin(), row->key.end());
         from.push_back(0);
         const auto record = rowOf<ProducerChangeRecord>(row->value, "ProducerChangeRecord");
         if (record.end >= reveal->reveal)
            break;
         for (BlockNum num : {record.start, record.commit, record.end})
         {
            if (num <= last)
               continue;
            last              = num;
            const auto stored = database.kvGetRaw(DbId::blockLog, psio::to_key(num));
            if (!stored)
               throw std::runtime_error("block " + std::to_string(num) +
                                        ", of the change of the producers that began at block " +
                                        std::to_string(record.start) +
                                        ", is not in this node's block log");
            // (the row's header is exactly a packed header or the row is
            // refused, so the header packed here has the bytes it came as)
            BlockHeader header;
            try
            {
               header = storedHeader(*stored);
            }
            catch (std::exception& e)
            {
               throw std::runtime_error("block " + std::to_string(num) + ": " + e.what());
            }
            SignedBlock block{Block{std::move(header)}, {}, std::nullopt};
            if (num == record.end)
            {
               if (record.proofKind == ProducerChangeRecord::blockConfirm)
                  block.auxConsensusData = record.proof;
               else
                  block.signature = record.proof;
            }
            changes.push_back(psio::to_pssz(block));
         }
      }
      if (last == 0)
         throw std::runtime_error(
             "this node has no record of the chain's first producers (it joined after them)");
      return DeltaSetProof{std::move(changes), std::move(*reveal)};
   }

   void keep(SharedDatabase& shared, const DeltaSetProof& proof)
   {
      auto writer = shared.createWriter();
      shared.kvPutSubjective(*writer, DbId::deltaReveal, inheritedKey(),
                             psio::to_pssz(proof.changes));
      shared.kvPutSubjective(*writer, DbId::deltaReveal, psio::to_key(proof.reveal.reveal),
                             psio::to_pssz(proof.reveal));
   }

   void keepAlone(SharedDatabase& shared, const DeltaSetProof& proof)
   {
      forgetKept(shared);
      keep(shared, proof);
   }

   void forgetKept(SharedDatabase& shared)
   {
      auto                           writer = shared.createWriter();
      std::vector<std::vector<char>> keys;
      shared.kvScanSubjective(*writer, DbId::deltaReveal, {},
                              [&](std::span<const char> key, std::span<const char>)
                              { keys.emplace_back(key.begin(), key.end()); });
      for (const auto& key : keys)
         shared.kvRemoveSubjective(*writer, DbId::deltaReveal, key);
   }

   std::optional<DeltaSetProof> kept(SharedDatabase& shared)
   {
      Database   database{shared, shared.getHead()};
      auto       reading   = database.startRead();
      const auto inherited = inheritedKey();
      const auto bytes     = database.kvGetRaw(DbId::deltaReveal, inherited);
      if (!bytes)
         return {};
      auto       changes = inheritedOf(*bytes);
      const auto newest  = database.kvMaxRaw(DbId::deltaReveal, {});
      if (!newest || same(newest->key, inherited))
         return {};
      return DeltaSetProof{std::move(changes),
                           rowOf<DeltaRevealRecord>(newest->value, "DeltaRevealRecord")};
   }

   std::optional<std::vector<char>> adminRead(SharedDatabase& shared, std::string_view rest)
   {
      // `newest`, or `before/<N>`: the newest whose set has its checkpoint
      // before block N.
      std::optional<BlockNum> before;
      if (rest != "newest")
      {
         constexpr std::string_view prefix = "before/";
         if (!rest.starts_with(prefix))
            return std::nullopt;
         const auto number = rest.substr(prefix.size());
         BlockNum   value  = 0;
         const auto [end, ec] =
             std::from_chars(number.data(), number.data() + number.size(), value);
         // (a number as it is written: no sign, no zero before it)
         if (number.empty() || ec != std::errc{} || end != number.data() + number.size() ||
             std::to_string(value) != number)
            return std::nullopt;
         before = value;
      }
      std::optional<DeltaSetProof> proof;
      try
      {
         proof = build(shared, before);
      }
      catch (std::exception& e)
      {
         PSIBASE_LOG(psibase::loggers::generic::get(), warning)
             << "No proof of an attested delta set is given: " << e.what();
         return std::nullopt;
      }
      if (!proof)
         return std::nullopt;
      if (const char* how = std::getenv("PSINODE_TEST_DELTA_PROOF"))
         return psio::to_pssz(forged(std::move(*proof), how));
      return psio::to_pssz(*proof);
   }

   DeltaSetProof forged(DeltaSetProof proof, std::string_view how)
   {
      auto& record = proof.reveal;
      if (how == "bad-signature")
      {
         if (record.proofKind == DeltaRevealRecord::blockConfirm)
         {
            if (psio::validate_strict<LightBlockConfirm>(psio::pssz{}, record.proof).ok())
            {
               auto confirm = psio::from_pssz<LightBlockConfirm>(record.proof);
               if (!confirm.commits.empty() && !confirm.commits.front().signature.empty())
                  confirm.commits.front().signature.back() ^= 1;
               record.proof = psio::to_pssz(confirm);
            }
         }
         else if (!record.proof.empty())
            record.proof.back() ^= 1;
      }
      else if (how == "other-set")
      {
         const auto other = sha256(record.id.data(), record.id.size());
         if (!record.headers.empty() &&
             psio::validate_strict<BlockHeader>(psio::pssz{}, record.headers[0]).ok())
         {
            auto header       = psio::from_pssz<BlockHeader>(record.headers[0]);
            header.deltaSet   = DeltaSetRef{.through = record.through, .id = other};
            record.headers[0] = psio::to_pssz(header);
            record.id         = other;
            auto previous     = packedHeaderBlockId(record.headers[0]);
            for (std::size_t i = 1; i < record.headers.size(); ++i)
            {
               auto& bytes = record.headers[i];
               if (!psio::validate_strict<BlockHeader>(psio::pssz{}, bytes).ok())
                  continue;
               auto next     = psio::from_pssz<BlockHeader>(bytes);
               next.previous = previous;
               bytes         = psio::to_pssz(next);
               previous      = packedHeaderBlockId(bytes);
            }
         }
      }
      return proof;
   }
}  // namespace psibase::delta_proof
