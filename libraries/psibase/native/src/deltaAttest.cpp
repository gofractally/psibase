#include <psibase/deltaAttest.hpp>

#include <psibase/check.hpp>
#include <psibase/db.hpp>

#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <algorithm>
#include <string>

namespace psibase::deltaAttest
{
   std::optional<std::span<const char>> DatabaseRows::get(std::span<const char> key)
   {
      return db.kvGetRaw(DbId::native, key);
   }
   void DatabaseRows::put(std::span<const char> key, std::span<const char> value)
   {
      db.kvPutRaw(DbId::native, key, value);
   }
   void DatabaseRows::remove(std::span<const char> key)
   {
      db.kvRemoveRaw(DbId::native, key);
   }
   auto DatabaseRows::atOrAfter(std::span<const char> key, std::size_t prefix) -> std::optional<Row>
   {
      if (auto found = db.kvGreaterEqualRaw(DbId::native, key, prefix))
         return Row{found->key, found->value};
      return std::nullopt;
   }

   bool Producers::has(AccountNumber producer) const
   {
      return std::ranges::find(current, producer) != current.end() ||
             (next && std::ranges::find(*next, producer) != next->end());
   }

   namespace
   {
      std::vector<char> attestKey()
      {
         return psio::encode(psio::key{}, deltaAttestKey());
      }
      std::vector<char> commitKey(BlockNum through, AccountNumber producer)
      {
         return psio::encode(psio::key{}, deltaCommitKey(through, producer));
      }

      DeltaCommitRow commitRow(std::span<const char> bytes)
      {
         check(psio::validate_pssz<DeltaCommitRow>(bytes).ok(),
               "a row of a commit to a delta set is not one");
         return psio::from_pssz<DeltaCommitRow>(psio::trusted{bytes});
      }

      void putState(Rows& rows, const DeltaAttestRow& row)
      {
         rows.put(attestKey(), psio::to_pssz(row));
      }

      std::string num(BlockNum n)
      {
         return std::to_string(n);
      }

      // How many of `producers` have a commit for the set's checkpoint
      // that is the hash of the set's id with them
      std::size_t matching(Rows&                          rows,
                           const DeltaSetRef&             set,
                           std::span<const AccountNumber> producers)
      {
         std::size_t                n = 0;
         std::vector<AccountNumber> seen;
         for (auto producer : producers)
         {
            // (a set that lists a producer twice counts it once)
            if (std::ranges::find(seen, producer) != seen.end())
               continue;
            seen.push_back(producer);
            if (auto bytes = rows.get(commitKey(set.through, producer)))
            {
               if (commitRow(*bytes).commit == deltaCommitHash(set.id, producer, set.through))
                  ++n;
            }
         }
         return n;
      }
   }  // namespace

   DeltaAttestRow state(Rows& rows)
   {
      if (auto bytes = rows.get(attestKey()))
      {
         check(psio::validate_pssz<DeltaAttestRow>(*bytes).ok(),
               "the row of attested delta sets is not one");
         return psio::from_pssz<DeltaAttestRow>(psio::trusted{*bytes});
      }
      return {};
   }

   bool hasState(Rows& rows)
   {
      return rows.get(attestKey()).has_value();
   }

   std::vector<DeltaCommitRow> commits(Rows& rows)
   {
      const auto                  prefix = psio::encode(psio::key{}, deltaCommitPrefix());
      std::vector<DeltaCommitRow> out;
      std::vector<char>           from = prefix;
      while (auto found = rows.atOrAfter(from, prefix.size()))
      {
         out.push_back(commitRow(found->value));
         from.assign(found->key.begin(), found->key.end());
         from.push_back(0);
      }
      return out;
   }

   void noteBlock(Rows& rows, BlockNum num, BlockNum irreversible, bool beforeIsWithinAChange)
   {
      auto row     = state(rows);
      bool changed = false;
      if (row.revealed && row.attested != row.revealed && row.revealedAt <= irreversible)
      {
         row.attested   = row.revealed;
         row.attestedAt = row.revealedAt;
         changed        = true;
      }
      if (beforeIsWithinAChange && num > 0)
      {
         const BlockNum within = num - 1;
         if (!row.changes.empty() && row.changes.back().last + 1 == within)
         {
            row.changes.back().last = within;
            changed                 = true;
         }
         else if (!row.changes.empty() && row.changes.back().last >= within)
         {
         }
         else
         {
            row.changes.push_back({within, within});
            changed = true;
         }
      }
      if (changed)
         putState(rows, row);
   }

   void checkCommit(Rows&              rows,
                    BlockNum           irreversible,
                    const Producers&   producers,
                    const DeltaCommit& commit)
   {
      const auto row = state(rows);
      const auto who = "delta commit of " + commit.producer.str();
      if (commit.through > irreversible)
         check(false, who + ": block " + num(commit.through) +
                          " is not irreversible in this block's chain (block " +
                          num(irreversible) + " is)");
      if (row.revealed && row.revealed->through >= commit.through)
         check(false, who + " for block " + num(commit.through) + ": the set at block " +
                          num(row.revealed->through) + " has been revealed");
      if (std::ranges::any_of(row.changes, [&](const ProducerChangeBlocks& c)
                              { return c.first <= commit.through && commit.through <= c.last; }))
         check(false, who + " for block " + num(commit.through) +
                          ": the block is within a change of the producers");
      if (!producers.has(commit.producer))
         check(false, who + ": not a producer of this block");
      if (rows.get(commitKey(commit.through, commit.producer)))
         check(false,
               who + " for block " + num(commit.through) + ": the chain has one already");
   }

   void applyCommit(Rows&              rows,
                    BlockNum           irreversible,
                    const Producers&   producers,
                    const DeltaCommit& commit)
   {
      checkCommit(rows, irreversible, producers, commit);
      std::vector<DeltaCommitRow> own;
      for (const auto& c : commits(rows))
         if (c.producer == commit.producer)
            own.push_back(c);
      if (own.size() >= maxOpenCommits)
      {
         // (in key order: the lowest checkpoint first)
         for (std::size_t i = 0; i < own.size() + 1 - maxOpenCommits; ++i)
            rows.remove(commitKey(own[i].through, own[i].producer));
      }
      rows.put(commitKey(commit.through, commit.producer),
               psio::to_pssz(DeltaCommitRow{.producer = commit.producer,
                                            .through  = commit.through,
                                            .commit   = commit.commit}));
   }

   void checkReveal(Rows& rows, const Producers& producers, const DeltaSetRef& set)
   {
      const auto row = state(rows);
      if (row.revealed && row.revealed->through >= set.through)
         check(false, "deltaSet at block " + num(set.through) +
                          ": not after the set revealed last, at block " +
                          num(row.revealed->through));
      auto held = [&](const char* what, std::span<const AccountNumber> list)
      {
         const auto need = twoThirds(list.size());
         const auto have = list.empty() ? 0 : matching(rows, set, list);
         if (list.empty() || have < need)
            check(false, "deltaSet at block " + num(set.through) + ": the commits of " +
                             std::to_string(have) + " of " + what + " " +
                             std::to_string(list.size()) + " producers match it; " +
                             std::to_string(need) + " are needed");
      };
      held("the", producers.current);
      if (producers.next)
         held("the next", *producers.next);
   }

   void applyReveal(Rows& rows, BlockNum num, const Producers& producers, const DeltaSetRef& set)
   {
      checkReveal(rows, producers, set);
      for (const auto& commit : commits(rows))
      {
         if (commit.through > set.through)
            break;
         rows.remove(commitKey(commit.through, commit.producer));
      }
      auto row       = state(rows);
      row.revealed   = set;
      row.revealedAt = num;
      std::erase_if(row.changes,
                    [&](const ProducerChangeBlocks& c) { return c.last <= set.through; });
      putState(rows, row);
   }

   void applyReceived(Rows&                           rows,
                      BlockNum                        num,
                      BlockNum                        irreversible,
                      const Producers&                producers,
                      const std::vector<DeltaCommit>* commits,
                      const DeltaSetRef*              reveal)
   {
      if (commits)
      {
         check(!commits->empty(), "deltaCommits is an empty list");
         for (std::size_t i = 0; i < commits->size(); ++i)
         {
            const auto& commit = (*commits)[i];
            for (std::size_t j = 0; j < i; ++j)
               check((*commits)[j].producer != commit.producer,
                     "deltaCommits has two commits of one producer");
            applyCommit(rows, irreversible, producers, commit);
         }
      }
      if (reveal)
         applyReveal(rows, num, producers, *reveal);
   }
}  // namespace psibase::deltaAttest
