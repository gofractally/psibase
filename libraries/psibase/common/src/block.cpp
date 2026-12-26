#include <psibase/block.hpp>

#include <cstring>
#include <psio/pssz.hpp>

namespace psibase
{
   namespace
   {
      // The members before newConsensus: previous, blockNum, time,
      // producer, term, commitNum and three hashes. (152 since a block's
      // time is 4 bytes, issue 2581; 156 before.)
      constexpr std::size_t headerFixedMembers = 152;
      static_assert(headerFixedMembers ==
                    32 + 4 + sizeof(BlockTime::rep) + 8 + 4 + 4 + 32 + 32 + 32);
      // newConsensus is place 0, authCode place 1, previousDelta place 2,
      // deltaSet place 3, deploymentRoot place 4
      constexpr std::size_t authCodePlace = 1;
      constexpr std::size_t knownPlaces   = 5;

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

   namespace
   {
      thread_local bool exactGuardOff = false;
   }
   bool exactGuardIsOff()
   {
      return exactGuardOff;
   }
   ExactGuardOffForATest::ExactGuardOffForATest() : before(exactGuardOff)
   {
      exactGuardOff = true;
   }
   ExactGuardOffForATest::~ExactGuardOffForATest()
   {
      exactGuardOff = before;
   }

   std::vector<char> headerWithoutAuthCode(std::span<const char> packed)
   {
      std::vector<char> storage;
      auto              hashed = headerWithoutAuthCode(packed, storage);
      if (hashed.data() == packed.data())
         storage.assign(packed.begin(), packed.end());
      return storage;
   }

   std::span<const char> headerWithoutAuthCode(std::span<const char> packed,
                                               std::vector<char>&    out)
   {
      out.clear();
      // The members are held to their types, and the bytes are the
      // packing of that header and nothing else (isExactPssz): a place
      // this node does not know, or a place at the end that holds
      // nothing, would give one header two byte strings and two hashes.
      // Nothing is unpacked for it.
      if (!isExactPssz<BlockHeader>(packed))
      {
         if (!psio::validate_pssz<BlockHeader>(packed).ok())
            notAHeader("its bytes are not those of a header");
         notAHeader("its bytes are not exactly the packing of the header they hold");
      }
      // (From here on only the bytes given are read: with the guard off,
      // in a test, the answer is still made of them.)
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
         return packed;
      const auto code = body.subspan(offset(authCodePlace), end(authCodePlace) - offset(authCodePlace));
      if (places == authCodePlace + 1)
      {
         // authCode is the last place: it goes, and so does the place of
         // a newConsensus that is absent
         if (code[0] != 1)
            notAHeader("authCode is neither absent nor present");
         const auto consensus = body.subspan(fixed, offset(authCodePlace) - fixed);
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
         return packed;
      if (code.empty() || code[0] != 1)
         notAHeader("authCode is neither absent nor present");
      const auto less = code.size() - 1;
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
      // The bytes given are hashed where they lie; only a header with
      // authCode is written out again, without the code
      std::vector<char> storage;
      auto              hashed = headerWithoutAuthCode(packed, storage);
      auto              id     = sha256(hashed.data(), hashed.size());
      auto              num    = packedHeaderBlockNum(packed);
      for (int i = 0; i < 4; ++i)
         id[i] = static_cast<unsigned char>(num >> (24 - 8 * i));
      return id;
   }

   namespace
   {
      // Where a member's bytes lie in a packed record whose members up
      // to it are variable-size (each an offset of four bytes in the
      // fixed part): the bytes of member `index`, which end where the
      // next member's begin. Offsets are from the start of the fixed
      // part.
      std::span<const char> variableMember(std::span<const char> packed,
                                           std::size_t           index,
                                           const char*           what)
      {
         auto le32 = [&](std::size_t at) -> std::optional<std::size_t>
         {
            if (packed.size() < 4 || at > packed.size() - 4)
               return std::nullopt;
            std::uint32_t value;
            std::memcpy(&value, packed.data() + at, 4);
            return static_cast<std::size_t>(value);
         };
         auto start = le32(4 + 4 * index);
         auto end   = le32(4 + 4 * (index + 1));
         if (!start || !end || *start > *end || *end > packed.size() - 4)
            abortMessage(what);
         return packed.subspan(4 + *start, *end - *start);
      }
   }  // namespace

   std::span<const char> packedBlockHeaderBytes(std::span<const char> block)
   {
      return variableMember(block, 0, "the bytes are not those of a block");
   }

   std::span<const char> packedSignedBlockBlockBytes(std::span<const char> signedBlock)
   {
      return variableMember(signedBlock, 0, "the bytes are not those of a signed block");
   }

   std::span<const char> packedSignedBlockHeaderBytes(std::span<const char> signedBlock)
   {
      return packedBlockHeaderBytes(packedSignedBlockBlockBytes(signedBlock));
   }

   std::vector<char> packedSignedBlockWithoutData(std::span<const char> signedBlock)
   {
      const char* const what = "the bytes are not those of a signed block";
      auto              le32 = [&](std::size_t at) -> std::size_t
      {
         if (signedBlock.size() < 4 || at > signedBlock.size() - 4)
            abortMessage(what);
         std::uint32_t value;
         std::memcpy(&value, signedBlock.data() + at, 4);
         return value;
      };
      const std::size_t fixed = le32(0);
      const auto        body  = signedBlock.subspan(4);
      const auto        block = packedSignedBlockBlockBytes(signedBlock);
      const std::size_t start = le32(8);
      // (the signature ends where the data begins, or where the record
      // does if it has no data)
      const std::size_t end = fixed >= 12 ? le32(12) : body.size();
      if (start > end || end > body.size())
         abortMessage(what);
      const auto        signature = body.subspan(start, end - start);
      std::vector<char> packed;
      packed.reserve(12 + block.size() + signature.size());
      auto put32 = [&](std::size_t value)
      {
         const std::uint32_t v = static_cast<std::uint32_t>(value);
         char                bytes[4];
         std::memcpy(bytes, &v, 4);
         packed.insert(packed.end(), bytes, bytes + 4);
      };
      put32(8);
      put32(8);
      put32(8 + block.size());
      packed.insert(packed.end(), block.begin(), block.end());
      packed.insert(packed.end(), signature.begin(), signature.end());
      return packed;
   }

   std::optional<PackedStatusHead> packedStatusHead(std::span<const char> row)
   {
      static constexpr const char* notARow = "the bytes are not those of a status row";
      auto le32 = [](std::span<const char> bytes, std::size_t at) -> std::size_t
      {
         if (bytes.size() < 4 || at > bytes.size() - 4)
            abortMessage(notARow);
         std::uint32_t value;
         std::memcpy(&value, bytes.data() + at, 4);
         return value;
      };
      // chainId (32 bytes, in place), current, head, consensus
      if (row.size() < 4)
         abortMessage(notARow);
      const auto body  = row.subspan(4);
      const auto start = le32(body, 36);
      const auto end   = le32(body, 40);
      if (end < start || end > body.size())
         abortMessage(notARow);
      const auto info = body.subspan(start, end - start);
      if (info.empty())
         return std::nullopt;
      // header, blockId (32 bytes, in place)
      if (info.size() < 4 + 36)
         abortMessage(notARow);
      const auto inner  = info.subspan(4);
      const auto offset = le32(inner, 0);
      if (offset > inner.size())
         abortMessage(notARow);
      PackedStatusHead head;
      head.header = inner.subspan(offset);
      std::memcpy(head.blockId.data(), inner.data() + 4, head.blockId.size());
      return head;
   }

   PackedBlockParts packedBlockParts(std::span<const char> block)
   {
      static constexpr const char* notABlock = "the bytes are not those of a block";
      // header, transactions, subjectiveData, proofHash (32 bytes, in
      // place), proofs, failedEvents, deltaCommits
      static constexpr std::size_t slots[6] = {0, 4, 8, 44, 48, 52};
      static constexpr std::size_t required = 44;
      auto le32 = [](std::span<const char> bytes, std::size_t at) -> std::size_t
      {
         if (bytes.size() < 4 || at > bytes.size() - 4)
            abortMessage(notABlock);
         std::uint32_t value;
         std::memcpy(&value, bytes.data() + at, 4);
         return value;
      };
      const auto fixed = le32(block, 0);
      const auto body  = block.subspan(4);
      if (fixed < required || fixed > body.size() || fixed > slots[5] + 4 ||
          (fixed - required) % 4 != 0)
         abortMessage(notABlock);
      std::size_t present = 0;
      for (auto slot : slots)
         present += slot + 4 <= fixed;
      std::optional<std::span<const char>> members[6];
      for (std::size_t index = 0; index < present; ++index)
      {
         const auto start = le32(body, slots[index]);
         const auto end   = index + 1 < present ? le32(body, slots[index + 1]) : body.size();
         if (start < fixed || end < start || end > body.size())
            abortMessage(notABlock);
         members[index] = body.subspan(start, end - start);
      }
      // An optional list: 00, or 01 and the list's packing
      auto optional = [](const std::optional<std::span<const char>>& member)
          -> std::optional<std::span<const char>>
      {
         if (!member || (member->size() == 1 && (*member)[0] == 0))
            return std::nullopt;
         if (member->empty() || (*member)[0] != 1)
            abortMessage(notABlock);
         return member->subspan(1);
      };
      PackedBlockParts parts;
      // (present is at least three: fixed is at least `required`)
      parts.header         = *members[0];
      parts.transactions   = *members[1];
      parts.subjectiveData = *members[2];
      parts.proofHash      = body.subspan(12, 32);
      parts.proofs         = optional(members[3]);
      parts.failedEvents   = optional(members[4]);
      parts.deltaCommits   = optional(members[5]);
      return parts;
   }

   BlockInfo BlockInfo::fromPacked(std::span<const char> header)
   {
      BlockInfo result;
      // (refuses bytes that are not exactly a header)
      result.blockId = packedHeaderBlockId(header);
      result.header  = psio::from_pssz<BlockHeader>(psio::trusted{header});
      return result;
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

   namespace
   {
      // SHA-256(list(items))
      Checksum256 listHash(const auto& items)
      {
         Sha256Stream hash;
         feedList(hash, items);
         return hash.digest();
      }
   }  // namespace

   void BlockHashes::pushTransaction(std::span<const char>                 transaction,
                                     const std::vector<std::vector<char>>& subjectiveData)
   {
      tree.push(transactionLeaf(sha256(transaction.data(), transaction.size()),
                                listHash(subjectiveData)));
   }

   void BlockHashes::pushTransaction(
       std::span<const char>                           transaction,
       psio::pssz_view<std::vector<std::vector<char>>> subjectiveData)
   {
      tree.push(transactionLeaf(sha256(transaction.data(), transaction.size()),
                                listHash(subjectiveData)));
   }

   void BlockHashes::pushFailedEvents(std::span<const char> record)
   {
      tree.push(failedEventsLeaf(record));
   }

   void BlockHashes::pushDeltaCommits(std::span<const char> packed)
   {
      tree.push(deltaCommitsLeaf(packed));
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

   TreeHash Block::executionRoot() const
   {
      check(transactions.size() == subjectiveData.size(), "block sections differ in length");
      BlockHashes hashes{header.previous};
      for (std::size_t i = 0; i < transactions.size(); ++i)
         hashes.pushTransaction({transactions[i].data(), transactions[i].size()},
                                subjectiveData[i]);
      if (failedEvents)
         hashes.pushFailedEvents(*failedEvents);
      if (deltaCommits)
         hashes.pushDeltaCommits(psio::to_pssz(*deltaCommits));
      return hashes.executionRoot();
   }

   Checksum256 Block::proofHashOf(const std::vector<std::vector<std::vector<char>>>& proofs)
   {
      // (no tree is made for it: the proofs are not under the tree)
      Sha256Stream hash;
      for (const auto& p : proofs)
         feedList(hash, p);
      return hash.digest();
   }

   bool Block::bodyMatchesHeader() const
   {
      if (transactions.size() != subjectiveData.size() ||
          (proofs && proofs->size() != transactions.size()))
         return false;
      if (proofs && proofHashOf(*proofs) != proofHash)
         return false;
      return BlockHashes::trxHashOf(executionRoot(), proofHash) == header.trxHash;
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
      // (the tree is under the header's `previous`: a body is its
      // header's only at the header's place in the chain)
      BlockHashes       hashes{packed.header().previous().unpack()};
      if (proofs)
      {
         for (std::size_t i = 0; i < count; ++i)
            hashes.pushProofs((*proofs)[i]);
         if (hashes.proofHash() != proofHash)
            return false;
      }
      // (as executionRoot())
      for (std::size_t i = 0; i < count; ++i)
         hashes.pushTransaction(psio::bytes(transactions[i]), subjectiveData[i]);
      if (const auto record = packed.failedEvents())
         hashes.pushFailedEvents(std::span<const char>{*record});
      // P: the part of commits is hashed as it lies in the block's
      // bytes, not unpacked and packed again
      if (const auto commits = packed.deltaCommits())
         hashes.pushDeltaCommits(psio::bytes(*commits));
      return BlockHashes::trxHashOf(hashes.executionRoot(), proofHash) ==
             packed.header().trxHash().unpack();
   }

   Checksum256 BlockInfo::makeBlockId(BlockHeader header)
   {
      // (the hash; BlockInfo writes the number over its first bytes)
      header.authCode.reset();
      return sha256(header);
   }
}  // namespace psibase
