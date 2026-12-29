#pragma once

// Claims: what a key signs, and the budget for a transaction's proofs
// (doc/consensus/claims.md; gofractally/psibase#3275). The claim itself,
// which names the code that checks it by the code's whole hash, is
// psibase/block.hpp; the checkers of a chain are psibase/checker.hpp.
//
// The rules of that document as functions of their arguments alone: none
// reads state. A node, a service and a signer all take them from here, and
// libraries/psibase/common/tests/claims_vectors.cpp holds them to the
// vector files both nodes read. The Rust twin is rust/psibase/src/claims.rs.

#include <psibase/crypto.hpp>
#include <psibase/time.hpp>
#include <psio/reflect.hpp>

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>

namespace psibase
{
   /// What begins the bytes a key signs for a transaction. ASCII, no
   /// terminator: 22 bytes.
   inline constexpr std::string_view transactionTag = "psibase:transaction:v1";
   static_assert(transactionTag.size() == 22);

   /// What stands in place of a block's id for a transaction that names no
   /// block: a sign-in, which is never put in a block. No block has this id.
   inline constexpr Checksum256 noBlockId = {};

   /// What a sign-in's one action (loginSys) carries: the host it is for,
   /// and a number that tells two sign-ins of one second apart (its value
   /// is not looked at).
   struct LoginData
   {
      std::string   rootHost;
      std::uint32_t nonce = 0;
   };
   PSIO_REFLECT(LoginData, rootHost, nonce)

   /// A sign-in's header has index 0: what is signed does not depend on
   /// the index, so any other would be a second spelling of one sign-in.
   inline constexpr std::string_view loginNamesBlock = "Login transaction must name no block";

   /// The bytes whose SHA-256 is `signedHash`: the tag, the whole id of the
   /// block the transaction names, the transaction's id. 86 bytes.
   inline std::array<char, 86> signedHashPreimage(const Checksum256& blockId,
                                                  const Checksum256& transactionId)
   {
      std::array<char, 86> bytes;
      std::memcpy(bytes.data(), transactionTag.data(), 22);
      std::memcpy(bytes.data() + 22, blockId.data(), 32);
      std::memcpy(bytes.data() + 54, transactionId.data(), 32);
      return bytes;
   }

   /// What a key signs for a transaction, and what the code that checks a
   /// claim is handed: SHA-256( tag | block id | transaction id ).
   ///
   /// The transaction's id is the SHA-256 of its packed bytes and does not
   /// depend on the block; this does, so a signature made for one block
   /// verifies on no chain without that block.
   inline Checksum256 signedHash(const Checksum256& blockId, const Checksum256& transactionId)
   {
      const auto bytes = signedHashPreimage(blockId, transactionId);
      return sha256(bytes.data(), bytes.size());
   }

   /// What a node refuses a transaction with whose `refBlockIndex` names a
   /// slot of the record of recent blocks that was never written.
   inline constexpr std::string_view namesNoBlock =
       "the transaction names a block this chain does not hold";

   /// The number of a chain's first block.
   inline constexpr std::uint32_t firstBlock = 2;

   /// The slots of the record of recent blocks that are written when a
   /// block becomes the head
   struct RecentBlockSlots
   {
      /// The block number's low 7 bits
      std::uint8_t recent;
      /// For a multiple of 8,192 the slot of the old blocks; for the
      /// chain's first block slot 128
      std::optional<std::uint8_t> old;
      friend bool operator==(const RecentBlockSlots&, const RecentBlockSlots&) = default;
   };

   /// The slots written when block `blockNum` becomes the head: its low 7
   /// bits, and for a multiple of 8,192 also the slot of the old blocks. No
   /// block has the number 0: the chain's first block is written to that
   /// slot (128) in its place, so that a young chain has an old block to
   /// name.
   constexpr RecentBlockSlots recentBlockSlots(std::uint32_t blockNum)
   {
      RecentBlockSlots result{static_cast<std::uint8_t>(blockNum & 0x7f), std::nullopt};
      if (blockNum == firstBlock)
         result.old = std::uint8_t{0x80};
      else if ((blockNum & 0x1fff) == 0)
         result.old = static_cast<std::uint8_t>(((blockNum >> 13) & 0x7f) | 0x80);
      return result;
   }

   /// The block a transaction names with `refBlockIndex` when the head is
   /// `head`, or nothing where the slot was never written.
   ///
   /// Under 128: the newest block whose number has those low 7 bits. 128 or
   /// more: the newest multiple of 8,192 whose number / 8,192 has those low
   /// 7 bits, the chain's first block standing for the multiple 0.
   constexpr std::optional<std::uint32_t> namedBlock(std::uint32_t head, std::uint8_t refBlockIndex)
   {
      if (refBlockIndex < 0x80)
      {
         const std::uint32_t back = (head - refBlockIndex) & 0x7f;
         if (back > head)
            return std::nullopt;
         const std::uint32_t n = head - back;
         if (n < firstBlock)
            return std::nullopt;
         return n;
      }
      else
      {
         const std::uint32_t k    = refBlockIndex & 0x7f;
         const std::uint32_t m    = head >> 13;
         const std::uint32_t back = (m - k) & 0x7f;
         if (back > m)
            return std::nullopt;
         const std::uint32_t q = m - back;
         if (q == 0)
         {
            if (head < firstBlock)
               return std::nullopt;
            return firstBlock;
         }
         return q << 13;
      }
   }

   /// The budget for a transaction's proofs: the 16 bits of the header's
   /// `claimBudget` and the chain's limit.
   namespace claim_gas
   {
      /// The value of the pattern 0xffff: the whole limit.
      inline constexpr std::uint64_t top = 1'048'512;

      /// No block a transaction may name is this far behind the head.
      inline constexpr std::uint32_t reach = std::uint32_t{1} << 20;

      /// The share a pattern stands for, of `top`: 3 bits of exponent, 13
      /// of mantissa. Every pattern is valid, and a larger pattern is a
      /// larger value.
      constexpr std::uint64_t value(std::uint16_t pattern)
      {
         const std::uint32_t e = pattern >> 13;
         const std::uint64_t m = pattern & 0x1fff;
         return e == 0 ? m : (8192 + m) << (e - 1);
      }
      static_assert(value(0xffff) == top);

      /// The gas a pattern states under the limit `limit`, rounded down.
      constexpr std::uint64_t gas(std::uint64_t limit, std::uint16_t pattern)
      {
         return static_cast<std::uint64_t>(static_cast<unsigned __int128>(limit) * value(pattern) /
                                           top);
      }

      /// The smallest pattern whose gas under `limit` is at least `needed`,
      /// or nothing where the whole limit is not enough.
      constexpr std::optional<std::uint16_t> smallest(std::uint64_t limit, std::uint64_t needed)
      {
         if (gas(limit, 0xffff) < needed)
            return std::nullopt;
         std::uint32_t lo = 0, hi = 0xffff;
         while (lo < hi)
         {
            const std::uint32_t mid = lo + (hi - lo) / 2;
            if (gas(limit, static_cast<std::uint16_t>(mid)) >= needed)
               hi = mid;
            else
               lo = mid + 1;
         }
         return static_cast<std::uint16_t>(lo);
      }

      /// The chain's limit for one transaction's proofs and its charge for
      /// making one instance of verify code ready.
      struct Pair
      {
         std::uint64_t limit = 0;
         std::uint64_t setup = 0;
         friend bool   operator==(const Pair&, const Pair&) = default;
      };

      /// THE RULE'S DEFAULT PAIR: the pair of a chain that has not written
      /// one of its own (doc/consensus/claims.md, section 7: 4,294,967,296
      /// and 1,000,000; `table.default` of
      /// doc/consensus/vectors/claim-gas.json, which the tests of this
      /// library and of the Rust one both read; the Rust library's
      /// `DEFAULT_PAIR`). A chain changes it by writing native table 32.
      /// A signer does not use these: it reads the pair in force from the
      /// node (SigningHead). (Until gofractally/psibase#3416 the setup
      /// here was 100,000, a tenth of the rule's.)
      inline constexpr std::uint64_t defaultLimit = 4'294'967'296;
      inline constexpr std::uint64_t defaultSetup = 1'000'000;
      inline constexpr Pair          defaultPair{.limit = defaultLimit, .setup = defaultSetup};

      /// GOING: ONE FIGURE FOR EVERY CHECK, which is what a signer states
      /// that counts its claims, beyond each claim's setup (the Rust
      /// library's `SIGNATURE_CHECK`). Under the default pair it covers
      /// the check of a K1 signature by verify-k1 (a need of 18,000,000)
      /// or of an R1 one by verify-r1 (36,500,000); IT DOES NOT COVER the
      /// check of a P-384 signature (167,000,000) or of a BLS one
      /// (1,127,500,000). Who still states it:
      /// doc/consensus/claims-build.md, 3.4.
      inline constexpr std::uint64_t signatureCheck = 50'000'000;

      /// The pattern a signer states for a transaction whose claims' runs
      /// need `needs` beyond their setups: the smallest that covers every
      /// setup and every need. Nothing where the chain's whole limit does
      /// not.
      constexpr std::optional<std::uint16_t> budget(Pair pair, std::span<const std::uint64_t> needs)
      {
         if (needs.empty())
            return std::uint16_t{0};
         unsigned __int128 total = static_cast<unsigned __int128>(needs.size()) * pair.setup;
         for (const auto need : needs)
            total += need;
         if (total > ~std::uint64_t{0})
            return std::nullopt;
         return smallest(pair.limit, static_cast<std::uint64_t>(total));
      }

      /// What a node keeps of the pair: the one in force, the one before
      /// it, and the number of the block in which it changed.
      struct Record
      {
         Pair          current;
         Pair          previous;
         std::uint32_t changeBlock = 0;
         friend bool   operator==(const Record&, const Record&) = default;
      };

      /// The pair a transaction is held to: the one in force at the block
      /// it names, which is the one its signer read. With no block named
      /// the answer is the current pair: what a node holds a service's
      /// question to (doc/consensus/claims-build.md, 4.3). A sign-in names
      /// no block either, and is not held through this: the door that
      /// checks it goes by the pair of its node's signing head (3.5 there).
      constexpr Pair inForce(const Record& record, std::optional<std::uint32_t> namedBlock)
      {
         if (namedBlock && *namedBlock < record.changeBlock)
            return record.previous;
         return record.current;
      }

      /// May the pair change in block `block`? Only if it never changed, or
      /// the last change is so far back that no transaction can name a
      /// block before it.
      constexpr bool mayChange(const Record& record, std::uint32_t block)
      {
         return record.current == record.previous ||
                (block >= record.changeBlock && block - record.changeBlock >= reach);
      }

      /// The record after the pair changes to `to` in block `block`.
      constexpr Record changed(const Record& record, std::uint32_t block, Pair to)
      {
         return Record{.current = to, .previous = record.current, .changeBlock = block};
      }

      /// Why a transaction's proofs are not within its budget.
      enum class Refusal
      {
         /// It has no claim and states a budget other than 0.
         noClaim,
         /// The budget does not cover the setup of its claims.
         underSetup,
         /// One claim's run used more than the budget leaves.
         runOver,
         /// The runs together used more than the budget leaves.
         togetherOver,
      };

      /// The text a node refuses with
      constexpr std::string_view to_string(Refusal refusal)
      {
         switch (refusal)
         {
            case Refusal::noClaim:
               return "a transaction with no claim states the budget 0";
            case Refusal::underSetup:
               return "the budget is under the setup of its claims";
            case Refusal::runOver:
               return "a run is over the budget";
            case Refusal::togetherOver:
               return "the runs together are over the budget";
         }
         return {};
      }

      /// A number of gas, or why there is none
      struct Outcome
      {
         std::uint64_t          gas = 0;
         std::optional<Refusal> refusal;
         constexpr explicit     operator bool() const { return !refusal; }
         friend bool            operator==(const Outcome&, const Outcome&) = default;
      };

      /// What one claim's run may use at most beyond its setup, in a
      /// transaction of `claims` claims that states `pattern`: the budget
      /// less every claim's setup. The runs together may use no more than
      /// this either, so a node may give each run this much and add up
      /// afterwards.
      constexpr Outcome runLimit(Pair pair, std::uint16_t pattern, std::size_t claims)
      {
         const std::uint64_t stated = gas(pair.limit, pattern);
         if (claims == 0)
         {
            if (pattern == 0)
               return {.gas = 0};
            return {.refusal = Refusal::noClaim};
         }
         const auto setups = static_cast<unsigned __int128>(claims) * pair.setup;
         if (setups > stated)
            return {.refusal = Refusal::underSetup};
         return {.gas = stated - static_cast<std::uint64_t>(setups)};
      }

      /// Whether a transaction's proofs are within its budget, given what
      /// each claim's run used beyond its setup. Accepted: the gas the
      /// sender is billed, which is all the transaction stated.
      constexpr Outcome settle(Pair pair, std::uint16_t pattern, std::span<const std::uint64_t> used)
      {
         const Outcome limit = runLimit(pair, pattern, used.size());
         if (!limit)
            return limit;
         unsigned __int128 sum = 0;
         for (const auto u : used)
            if (u > limit.gas)
               return {.refusal = Refusal::runOver};
         for (const auto u : used)
            sum += u;
         if (sum > limit.gas)
            return {.refusal = Refusal::togetherOver};
         return {.gas = gas(pair.limit, pattern)};
      }

      /// The record of a chain that never set a pair (it has no row in
      /// native table 32, `ClaimGasRow`): the default pair as both pairs,
      /// never changed (the Rust library's `DEFAULT_RECORD`). PROVISIONAL
      /// as that pair is.
      inline constexpr Record defaultRecord{.current     = defaultPair,
                                            .previous    = defaultPair,
                                            .changeBlock = 0};

      /// Why a put of the record is refused (doc/consensus/claims-build.md,
      /// 4.2: G3 to G6; the Rust library's `NotWritten`).
      struct NotWritten
      {
         enum Kind
         {
            /// It keeps the pair in force and is not the record that is
            /// there.
            withoutPair,
            /// It changes the pair, and the pair may not change in this
            /// block.
            tooSoon,
            /// It changes the pair and is not the record changed in this
            /// block.
            notRecorded,
            /// It changes the pair, and the transaction that makes it has
            /// no claim.
            noClaim,
            /// It changes the pair, and the proofs of the transaction that
            /// makes it are not accepted under the pair it writes:
            /// `refusal` says why.
            notAccepted,
         };
         Kind kind = withoutPair;
         /// Set with `notAccepted`, and with no other kind
         std::optional<Refusal> refusal;
         friend bool            operator==(const NotWritten&, const NotWritten&) = default;
      };

      /// The text a node refuses with
      inline std::string to_string(const NotWritten& why)
      {
         switch (why.kind)
         {
            case NotWritten::withoutPair:
               return "ClaimGasRow changes its record without its pair";
            case NotWritten::tooSoon:
               return "the claim gas pair changed less than 1,048,576 blocks ago";
            case NotWritten::notRecorded:
               return "ClaimGasRow does not record its change";
            case NotWritten::noClaim:
               return "a transaction with no claim does not change the claim gas pair";
            case NotWritten::notAccepted:
               return "this transaction's proofs are not accepted under the claim gas pair it "
                      "writes: " +
                      std::string{why.refusal ? to_string(*why.refusal) : std::string_view{}};
         }
         return {};
      }

      /// Whether the record `put` may be written where the record is
      /// `before`, in block `block` (doc/consensus/claims-build.md, 4.2: G3
      /// to G5; the Rust library's `written`). Nothing: it may. A put that
      /// keeps the pair in force keeps the whole record: it is the record
      /// put again. A put that changes the pair is made where the pair may
      /// change (`mayChange`) and is the record changed in this block
      /// (`changed`): the pair that was in force as its previous pair, this
      /// block as its change block. No value of a limit or a setup is
      /// refused.
      constexpr std::optional<NotWritten> written(const Record& before,
                                                  const Record& put,
                                                  std::uint32_t block)
      {
         if (put.current == before.current)
         {
            if (put == before)
               return std::nullopt;
            return NotWritten{.kind = NotWritten::withoutPair};
         }
         if (!mayChange(before, block))
            return NotWritten{.kind = NotWritten::tooSoon};
         if (!(put == changed(before, block, put.current)))
            return NotWritten{.kind = NotWritten::notRecorded};
         return std::nullopt;
      }

      /// A PAGE OF MEMORY IS PAID FOR (doc/consensus/claims-build.md, 4.1,
      /// "Memory"): each 64 KiB page that an instance of verify code holds,
      /// those its memory is made with and those it grows by, costs the
      /// chain's `setup` divided by this, ROUNDED DOWN. No third number in
      /// the chain's record: a chain that sets its `setup` sets its page. A
      /// `setup` under 4 makes a page free. (The Rust library's
      /// `PAGES_A_SETUP`.)
      inline constexpr std::uint64_t pagesASetup = 4;

      /// What one page costs under a `setup` (`pagesASetup`).
      constexpr std::uint64_t page(std::uint64_t setup)
      {
         return setup / pagesASetup;
      }

      /// What the check of one claim keeps of its run, apart from the pair
      /// it was made under: so that what the run used can be said again
      /// under another pair without making the run again (`changedBy`).
      struct Run
      {
         /// What the run used but for what hangs on the pair: the engine's
         /// count and the node's charges for its calls.
         std::uint64_t counted = 0;
         /// How many codes it called: each drew one `setup`.
         std::uint64_t called = 0;
         /// How many 64 KiB pages of memory its instances held, its own
         /// and those of the codes it called: each drew one `page`.
         std::uint64_t pages = 0;

         /// What the run used under `pair`, beyond the claim's own setup.
         /// (Each product fits 128 bits; their sum is held at the largest
         /// number where it does not, which is over every limit.)
         constexpr unsigned __int128 used(Pair pair) const
         {
            const unsigned __int128 most  = ~static_cast<unsigned __int128>(0);
            const unsigned __int128 calls = static_cast<unsigned __int128>(called) * pair.setup;
            const unsigned __int128 held = static_cast<unsigned __int128>(pages) * page(pair.setup);
            unsigned __int128       sum  = counted;
            sum                          = calls > most - sum ? most : sum + calls;
            sum                          = held > most - sum ? most : sum + held;
            return sum;
         }
         friend bool operator==(const Run&, const Run&) = default;
      };

      /// Whether a transaction may make the put that CHANGES the pair to
      /// `put` (doc/consensus/claims-build.md, 4.2: G6; the Rust library's
      /// `changed_by`). Nothing: it may. A change is made by a transaction
      /// that has a claim and whose own proofs are accepted under the pair
      /// it writes, as they were under the pair in force: so whoever
      /// changed the pair has shown, in the same transaction, that the same
      /// signers can change it again. A transaction with no claim shows
      /// nothing of what the new pair lets through, and changes none.
      ///
      /// `pattern` is the transaction's `claimBudget`. `runs` has, for each
      /// of its claims in their order, what the check of 4.3 kept of its
      /// run (`Run`). The runs are not made again: under `put` a run used
      /// what `Run::used` says, and the budget rules are those of every
      /// transaction (`runLimit`, `settle`).
      constexpr std::optional<NotWritten> changedBy(Pair                 put,
                                                    std::uint16_t        pattern,
                                                    std::span<const Run> runs)
      {
         if (runs.empty())
            return NotWritten{.kind = NotWritten::noClaim};
         const Outcome limit = runLimit(put, pattern, runs.size());
         if (!limit)
            return NotWritten{.kind = NotWritten::notAccepted, .refusal = limit.refusal};
         for (const auto& run : runs)
            if (run.used(put) > limit.gas)
               return NotWritten{.kind = NotWritten::notAccepted, .refusal = Refusal::runOver};
         // (No run is over the limit here, so the sum fits its 128 bits.)
         unsigned __int128 sum = 0;
         for (const auto& run : runs)
            sum += run.used(put);
         if (sum > limit.gas)
            return NotWritten{.kind = NotWritten::notAccepted, .refusal = Refusal::togetherOver};
         return std::nullopt;
      }
   }  // namespace claim_gas

   /// What a signer reads from the node just before it signs
   /// (`GET /common/tapos/head`, packed): the block to name, with its
   /// whole id, the head's time, and the pair the budget is counted in.
   /// All of one answer, so they are of one state.
   ///
   /// Not consensus: no node keeps it and it may gain members. 67 bytes
   /// packed (doc/consensus/claims.md, section 8).
   struct SigningHead
   {
      std::uint32_t headNum = 0;
      /// The head's time, in whole seconds: an expiration or a sequence is
      /// counted from it, never from this computer's clock.
      TimePointSec headTime = {};
      /// The block to name: the newest final block while the chain's
      /// record of recent blocks still holds it, otherwise the head.
      std::uint8_t  refBlockIndex = 0;
      std::uint32_t refBlockNum   = 0;
      Checksum256   refBlockId    = {};
      /// Whether the named block is final. A signature for a block that is
      /// not final is no signature on a fork without that block.
      bool isFinal = false;
      /// The pair in force for a transaction that names that block.
      std::uint64_t claimGasLimit = 0;
      std::uint64_t claimGasSetup = 0;

      claim_gas::Pair pair() const { return {.limit = claimGasLimit, .setup = claimGasSetup}; }

      /// Whether the answer holds together, which a signer asks before it
      /// signs for it: the index names the given number on a chain with
      /// this head, and the id begins with that number.
      bool namesItsBlock() const
      {
         if (namedBlock(headNum, refBlockIndex) != std::optional{refBlockNum})
            return false;
         for (int i = 0; i < 4; ++i)
            if (static_cast<std::uint8_t>(refBlockId[i]) !=
                static_cast<std::uint8_t>(refBlockNum >> (24 - 8 * i)))
               return false;
         return true;
      }

      /// What a key signs for the transaction of `transactionId` that
      /// names this head's block.
      Checksum256 signedHash(const Checksum256& transactionId) const
      {
         return psibase::signedHash(refBlockId, transactionId);
      }

      friend bool operator==(const SigningHead&, const SigningHead&) = default;
      PSIO_REFLECT(SigningHead,
                   headNum,
                   headTime,
                   refBlockIndex,
                   refBlockNum,
                   refBlockId,
                   isFinal,
                   claimGasLimit,
                   claimGasSetup)
   };

   /// The head a node answers a signer with, from what it holds: the
   /// head's number, id and time, the number of the newest final block
   /// (the head's `commitNum`), and its record of recent blocks
   /// (`idAt(slot)`: the id in that slot, or nothing).
   ///
   /// It names the newest final block while the record still holds it
   /// (the head is less than 128 blocks past it), otherwise the head
   /// itself, with `isFinal` false.
   template <typename IdAt>
   SigningHead signingHead(std::uint32_t      headNum,
                           const Checksum256& headId,
                           TimePointSec       headTime,
                           std::uint32_t      finalNum,
                           claim_gas::Pair    pair,
                           IdAt&&             idAt)
   {
      SigningHead result{.headNum       = headNum,
                         .headTime      = headTime,
                         .refBlockIndex = recentBlockSlots(headNum).recent,
                         .refBlockNum   = headNum,
                         .refBlockId    = headId,
                         .isFinal       = finalNum == headNum,
                         .claimGasLimit = pair.limit,
                         .claimGasSetup = pair.setup};
      if (finalNum >= firstBlock && finalNum < headNum && headNum - finalNum < 128)
      {
         const std::uint8_t                slot = recentBlockSlots(finalNum).recent;
         const std::optional<Checksum256> id   = idAt(slot);
         if (id)
         {
            result.refBlockIndex = slot;
            result.refBlockNum   = finalNum;
            result.refBlockId    = *id;
            result.isFinal       = true;
         }
      }
      return result;
   }
}  // namespace psibase
