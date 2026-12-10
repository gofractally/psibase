#include <psibase/block.hpp>

#include <cstring>
#include <psio/pssz.hpp>

namespace psibase
{
   namespace
   {
      // The members before newConsensus
      constexpr std::size_t headerFixedMembers = 156;
      // newConsensus is place 0, authCode place 1, previousDelta place 2,
      // deltaSet place 3
      constexpr std::size_t authCodePlace = 1;
      constexpr std::size_t knownPlaces   = 4;

      [[noreturn]] void notAHeader(const char* why)
      {
         abortMessage(std::string("not a packed block header: ") + why);
      }
      void put32(std::vector<char>& out, std::size_t n)
      {
         auto value = static_cast<std::uint32_t>(n);
         char bytes[4];
         std::memcpy(bytes, &value, 4);
         out.insert(out.end(), bytes, bytes + 4);
      }
   }  // namespace

   std::vector<char> headerWithoutAuthCode(std::span<const char> packed)
   {
      if (!psio::validate_pssz<BlockHeader>(packed).ok())
         notAHeader("its bytes are not those of a header");
      auto le32 = [&](std::size_t at)
      {
         std::uint32_t value;
         std::memcpy(&value, packed.data() + at, 4);
         return static_cast<std::size_t>(value);
      };
      if (packed.size() < 4 + headerFixedMembers)
         notAHeader("it ends before its fixed members do");
      const auto fixed = le32(0);
      if (fixed < headerFixedMembers || (fixed - headerFixedMembers) % 4 != 0)
         notAHeader("the size of its fixed part is not that of a header");
      if (fixed > packed.size() - 4)
         notAHeader("it ends in its fixed part");
      const auto body   = packed.subspan(4);
      const auto places = (fixed - headerFixedMembers) / 4;
      auto offset = [&](std::size_t place) { return le32(4 + headerFixedMembers + 4 * place); };
      auto end    = [&](std::size_t place)
      { return place + 1 < places ? offset(place + 1) : body.size(); };
      auto at = fixed;
      for (std::size_t place = 0; place < places; ++place)
      {
         if (offset(place) != at)
            notAHeader("a member is not where the one before it ends");
         at = end(place);
         if (at < offset(place) || at > body.size())
            notAHeader("a member ends outside the header");
      }
      if (places == 0 && body.size() != fixed)
         notAHeader("bytes follow its last member");
      if (places >= 1 && places <= knownPlaces && end(places - 1) == offset(places - 1))
         notAHeader("its last member is absent and has a place");
      // No place for authCode: these are the bytes
      if (places <= authCodePlace)
         return {packed.begin(), packed.end()};
      const auto code = body.subspan(offset(authCodePlace), end(authCodePlace) - offset(authCodePlace));
      if (places == authCodePlace + 1)
      {
         // authCode is the last place: it goes, and so does the place of
         // a newConsensus that is absent
         if (code[0] != 1)
            notAHeader("authCode is neither absent nor present");
         const auto        consensus = body.subspan(fixed, offset(authCodePlace) - fixed);
         std::vector<char> out;
         out.reserve(4 + headerFixedMembers + 4 + consensus.size());
         if (consensus.empty())
         {
            put32(out, headerFixedMembers);
            out.insert(out.end(), body.begin(), body.begin() + headerFixedMembers);
         }
         else
         {
            put32(out, headerFixedMembers + 4);
            out.insert(out.end(), body.begin(), body.begin() + headerFixedMembers);
            put32(out, headerFixedMembers + 4);
            out.insert(out.end(), consensus.begin(), consensus.end());
         }
         return out;
      }
      // A member follows: the place stays and holds 00
      if (code.size() == 1 && code[0] == 0)
         return {packed.begin(), packed.end()};
      if (code.empty() || code[0] != 1)
         notAHeader("authCode is neither absent nor present");
      const auto        less = code.size() - 1;
      std::vector<char> out;
      out.reserve(packed.size() - less);
      out.insert(out.end(), packed.begin(),
                 packed.begin() + 4 + headerFixedMembers + 4 * (authCodePlace + 1));
      for (auto place = authCodePlace + 1; place < places; ++place)
         put32(out, offset(place) - less);
      out.insert(out.end(), body.begin() + fixed, body.begin() + offset(authCodePlace));
      out.push_back(0);
      out.insert(out.end(), body.begin() + end(authCodePlace), body.end());
      return out;
   }

   Checksum256 deltaCommitHash(const Checksum256& set, AccountNumber producer, BlockNum through)
   {
      char bytes[44];
      std::memcpy(bytes, set.data(), 32);
      for (int i = 0; i < 8; ++i)
         bytes[32 + i] = static_cast<char>(producer.value >> (8 * i));
      for (int i = 0; i < 4; ++i)
         bytes[40 + i] = static_cast<char>(through >> (8 * i));
      return sha256(bytes, sizeof(bytes));
   }

   std::vector<char> deltaCommitSigned(AccountNumber      producer,
                                       BlockNum           through,
                                       const Checksum256& commit)
   {
      // 15 letters and the zero byte that ends them
      static const char purpose[16] = "psibase.dcommit";
      std::vector<char> bytes;
      bytes.reserve(60);
      bytes.insert(bytes.end(), purpose, purpose + 16);
      for (int i = 0; i < 8; ++i)
         bytes.push_back(static_cast<char>(producer.value >> (8 * i)));
      for (int i = 0; i < 4; ++i)
         bytes.push_back(static_cast<char>(through >> (8 * i)));
      bytes.insert(bytes.end(), commit.begin(), commit.end());
      return bytes;
   }

   BlockNum packedHeaderBlockNum(std::span<const char> packed)
   {
      if (packed.size() < 4 + 36)
         notAHeader("it ends before its fixed members do");
      BlockNum num;
      std::memcpy(&num, packed.data() + 4 + 32, 4);
      return num;
   }

   Checksum256 packedHeaderBlockId(std::span<const char> packed)
   {
      auto hashed = headerWithoutAuthCode(packed);
      auto id     = sha256(hashed.data(), hashed.size());
      auto num    = packedHeaderBlockNum(packed);
      for (int i = 0; i < 4; ++i)
         id[i] = static_cast<unsigned char>(num >> (24 - 8 * i));
      return id;
   }

   namespace
   {
      void feed32(Sha256Stream& hash, std::size_t n)
      {
         auto value = static_cast<std::uint32_t>(n);
         char bytes[4];
         std::memcpy(bytes, &value, 4);
         hash.update(bytes);
      }
      void feed(Sha256Stream& hash, std::span<const char> bytes)
      {
         feed32(hash, bytes.size());
         hash.update(bytes);
      }
      // A list of byte lists: std::vector<std::vector<char>>, or the view
      // of one in a packed value. One definition, so the two feed the
      // same bytes.
      void feedList(Sha256Stream& hash, const auto& items)
      {
         feed32(hash, items.size());
         for (const auto& item : items)
            feed(hash, std::span<const char>{item});
      }
   }  // namespace

   void BlockHashes::pushTransaction(std::span<const char>                 transaction,
                                     const std::vector<std::vector<char>>& subjectiveData)
   {
      feed(execution, transaction);
      feedList(execution, subjectiveData);
   }

   void BlockHashes::pushTransaction(
       std::span<const char>                           transaction,
       psio::pssz_view<std::vector<std::vector<char>>> subjectiveData)
   {
      feed(execution, transaction);
      feedList(execution, subjectiveData);
   }

   void BlockHashes::pushFailedEvents(std::span<const char> record)
   {
      static const char mark[4] = {'\xff', '\xff', '\xff', '\xff'};
      execution.update(mark);
      feed(execution, record);
   }

   void BlockHashes::pushDeltaCommits(std::span<const char> packed)
   {
      static const char mark[4] = {'\xfe', '\xff', '\xff', '\xff'};
      execution.update(mark);
      feed(execution, packed);
   }

   void BlockHashes::pushProofs(const std::vector<std::vector<char>>& p)
   {
      feedList(proofs, p);
   }

   void BlockHashes::pushProofs(psio::pssz_view<std::vector<std::vector<char>>> p)
   {
      feedList(proofs, p);
   }

   void BlockHashes::push(const SignedTransaction& trx)
   {
      static const std::vector<std::vector<char>> none;
      pushTransaction({trx.transaction.data(), trx.transaction.size()},
                      trx.subjectiveData ? *trx.subjectiveData : none);
      pushProofs(trx.proofs);
   }

   Checksum256 BlockHashes::trxHashOf(const Checksum256& executionHash,
                                      const Checksum256& proofHash)
   {
      char both[64];
      std::memcpy(both, executionHash.data(), 32);
      std::memcpy(both + 32, proofHash.data(), 32);
      return sha256(both, sizeof(both));
   }

   SignedTransaction Block::signedTransaction(std::size_t i) const
   {
      check(i < transactions.size() && i < subjectiveData.size() &&
                (!proofs || i < proofs->size()),
            "block sections differ in length");
      SignedTransaction result;
      result.transaction    = transactions[i];
      result.subjectiveData = subjectiveData[i];
      if (proofs)
         result.proofs = (*proofs)[i];
      return result;
   }

   Checksum256 Block::executionHash() const
   {
      check(transactions.size() == subjectiveData.size(), "block sections differ in length");
      BlockHashes hashes;
      for (std::size_t i = 0; i < transactions.size(); ++i)
         hashes.pushTransaction({transactions[i].data(), transactions[i].size()},
                                subjectiveData[i]);
      if (failedEvents)
         hashes.pushFailedEvents(*failedEvents);
      if (deltaCommits)
         hashes.pushDeltaCommits(psio::to_pssz(*deltaCommits));
      return hashes.executionHash();
   }

   Checksum256 Block::proofHashOf(const std::vector<std::vector<std::vector<char>>>& proofs)
   {
      BlockHashes hashes;
      for (const auto& p : proofs)
         hashes.pushProofs(p);
      return hashes.proofHash();
   }

   bool Block::bodyMatchesHeader() const
   {
      if (transactions.size() != subjectiveData.size() ||
          (proofs && proofs->size() != transactions.size()))
         return false;
      if (proofs && proofHashOf(*proofs) != proofHash)
         return false;
      return BlockHashes::trxHashOf(executionHash(), proofHash) == header.trxHash;
   }

   bool Block::bodyMatchesHeader(psio::pssz_view<Block> packed)
   {
      const auto        transactions   = packed.transactions();
      const auto        subjectiveData = packed.subjectiveData();
      const auto        proofs         = packed.proofs();
      const std::size_t count          = transactions.size();
      if (count != subjectiveData.size() || (proofs && proofs->size() != count))
         return false;
      const Checksum256 proofHash = packed.proofHash().unpack();
      BlockHashes       hashes;
      if (proofs)
      {
         for (std::size_t i = 0; i < count; ++i)
            hashes.pushProofs((*proofs)[i]);
         if (hashes.proofHash() != proofHash)
            return false;
      }
      // (as executionHash())
      for (std::size_t i = 0; i < count; ++i)
         hashes.pushTransaction(psio::bytes(transactions[i]), subjectiveData[i]);
      if (const auto record = packed.failedEvents())
         hashes.pushFailedEvents(std::span<const char>{*record});
      if (const auto commits = packed.deltaCommits())
         hashes.pushDeltaCommits(psio::to_pssz(commits->unpack()));
      return BlockHashes::trxHashOf(hashes.executionHash(), proofHash) ==
             packed.header().trxHash().unpack();
   }

   Checksum256 BlockInfo::makeBlockId(BlockHeader header)
   {
      // (the hash; BlockInfo writes the number over its first bytes)
      header.authCode.reset();
      return sha256(header);
   }
}  // namespace psibase
