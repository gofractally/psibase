#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psio/to_hex.hpp>

#include <cerrno>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <fcntl.h>
#include <unistd.h>

namespace psibase::net
{
   // What a producer must remember across a restart so that it never signs
   // two consensus messages that contradict each other.
   //
   // None of this is chain state. It is what this node, as this producer,
   // has promised to the others; it is not in the state checksum or in a
   // snapshot, and a fork switch or a loaded snapshot does not change it.
   // It is kept in a file next to the database (ConsensusRecordStore), in
   // the same format by the C++ and the Rust node
   // (rust/psinode/src/consensus_record.rs).
   //
   // CFT (cft.hpp), the two facts RAFT keeps on stable storage:
   // - term:     the node has voted, asked for votes or confirmed a block
   //             in this term. It takes no part in an earlier one.
   // - votedFor: the candidate it voted for in `term` (itself when it asked
   //             for votes). It votes for no other candidate in `term`.
   //
   // BFT (bft.hpp):
   // - term:         the view the node has announced with a view change.
   //                 It prepares and commits blocks of this view only.
   // - bestConfirm:  the best block it has prepared or committed. It signs
   //                 nothing for a block that forks from it in the same or
   //                 an earlier view (is_forbidden_fork), and does not
   //                 produce one.
   // - bestPrepared: the best block it has seen prepared by a quorum. A
   //                 producer that commits a block has seen it prepared,
   //                 and the next view is only safe if its view change
   //                 says so: a quorum of view changes must not all be
   //                 below a committed block.
   // - prepares, nextPrepares: the prepares of bestPrepared, which a view
   //                 change must carry to be accepted from the leader of
   //                 a view. Kept so that a restarted producer can still
   //                 lead; they constrain nothing.
   struct ConsensusRecordConfirm
   {
      AccountNumber     producer;
      std::vector<char> signature;
      friend bool operator==(const ConsensusRecordConfirm&, const ConsensusRecordConfirm&) = default;
   };

   struct ConsensusRecordBlock
   {
      TermNum     term     = 0;
      BlockNum    blockNum = 0;
      Checksum256 id       = {};
      friend bool operator==(const ConsensusRecordBlock&, const ConsensusRecordBlock&) = default;
   };

   struct ConsensusRecord
   {
      AccountNumber                                      producer;
      TermNum                                            term = 0;
      AccountNumber                                      votedFor;
      ConsensusRecordBlock                               bestConfirm;
      ConsensusRecordBlock                               bestPrepared;
      std::vector<ConsensusRecordConfirm>                prepares;
      std::optional<std::vector<ConsensusRecordConfirm>> nextPrepares;
      friend bool operator==(const ConsensusRecord&, const ConsensusRecord&) = default;
   };

   // The file is that of one chain, and holds one record for each
   // producer name this node has run as on it. A node that is given
   // another name finds that name's record or none; the old name's record
   // stays for when the name comes back.
   //
   // The chain is named by its id, the id of its first block
   // (StatusRow::chainId). A node directory that is used for another
   // chain must not take over the record: the terms and blocks in it mean
   // nothing there, and a BFT producer would sit in the old chain's view.
   // A file can be written before the node has a chain (a producer that
   // starts on an empty database); it then carries the zero id, and is
   // given the chain's id as soon as there is one.
   //
   // Layout, all integers little-endian:
   //
   //   "psibcons"                 8 bytes
   //   version = 2                u32
   //   size of the payload        u32
   //   payload:
   //     chain id                 32 bytes (zero: no chain yet)
   //     number of records        u32
   //     for each record:
   //       producer               u64
   //       term                   u32
   //       votedFor               u64
   //       bestConfirm            u32 term, u32 blockNum, 32 bytes id
   //       bestPrepared           u32 term, u32 blockNum, 32 bytes id
   //       prepares               u32 count, then for each:
   //                                u64 producer, u32 size, signature
   //       has nextPrepares       u8 (0 or 1)
   //       nextPrepares           as prepares, if present
   //   sha256(payload)            32 bytes
   //
   // It is replaced as a whole: written to a temporary file, synced,
   // renamed over the old file, and the directory synced. store() returns
   // when that is done, and only then may the caller send what it recorded.
   class ConsensusRecordStore
   {
     public:
      static constexpr char          magic[8] = {'p', 's', 'i', 'b', 'c', 'o', 'n', 's'};
      static constexpr std::uint32_t version  = 2;

      // What the operator is told when the file cannot be read back. The
      // same text in the Rust node (consensus_record.rs).
      static std::string unreadable(const std::filesystem::path& file, const std::string& why)
      {
         return "The consensus record " + file.string() + " cannot be read (" + why +
                "). It holds what this node's producers have voted for and signed, and "
                "without it this node cannot know what it must not sign again, so it does not "
                "start. If you have an intact copy of the file that is at least as new as the "
                "last time this node ran as a producer, put it back. Otherwise move the file "
                "away and start the node: it then signs nothing for its first 30 seconds on "
                "this chain and keeps a new record. That is safe only if nothing this producer "
                "signed in the current term (CFT) or view (BFT) is still undecided; if you "
                "cannot tell, keep the node stopped until the chain has moved to a later term "
                "or view (an election or a view change has happened without it) and then "
                "move the file away.";
      }

      // Reads the file if there is one. A file that cannot be read back
      // exactly (wrong magic, version, size or checksum) is an error, not
      // an empty record: the node cannot know what it promised.
      explicit ConsensusRecordStore(std::filesystem::path file) : _file(std::move(file))
      {
         std::ifstream in(_file, std::ios::binary);
         if (in)
         {
            std::vector<char> data{std::istreambuf_iterator<char>(in), {}};
            try
            {
               std::tie(_chain, _records) = decode(data);
            }
            catch (std::exception& e)
            {
               throw std::runtime_error(unreadable(_file, e.what()));
            }
         }
         else if (std::filesystem::exists(_file))
         {
            throw std::runtime_error(unreadable(_file, "the file cannot be opened"));
         }
      }

      // The chain the records are of; zero if they were written before the
      // node had a chain.
      const Checksum256& chainId() const { return _chain; }

      // Gives the file the id of the chain (see above). Throws if that
      // could not be made durable.
      void setChain(const Checksum256& chain)
      {
         write(encode(chain, _records));
         _chain = chain;
         ++_writes;
      }

      // The file is of another chain: it is renamed, not removed (the
      // operator may have pointed the node at the wrong database), and
      // this store starts empty for `chain`. Returns the new name.
      std::filesystem::path setAside(const Checksum256& chain)
      {
         auto aside = _file;
         aside += ".chain-" + psio::to_hex(std::span<const char>{
                                  reinterpret_cast<const char*>(_chain.data()), 8});
         if (::rename(_file.c_str(), aside.c_str()) != 0)
            throw std::runtime_error("cannot rename " + _file.string() + ": " +
                                     std::strerror(errno));
         syncDirectory();
         _records.clear();
         _chain = chain;
         return aside;
      }

      const std::filesystem::path& path() const { return _file; }
      const std::vector<ConsensusRecord>& records() const { return _records; }

      const ConsensusRecord* find(AccountNumber producer) const
      {
         for (const auto& record : _records)
         {
            if (record.producer == producer)
               return &record;
         }
         return nullptr;
      }

      // Makes `record` the record of its producer, durably. Throws if it
      // could not be made durable; the record in memory is then unchanged.
      void store(const ConsensusRecord& record)
      {
         auto next  = _records;
         bool found = false;
         for (auto& existing : next)
         {
            if (existing.producer == record.producer)
            {
               existing = record;
               found    = true;
            }
         }
         if (!found)
            next.push_back(record);
         write(encode(_chain, next));
         _records = std::move(next);
         ++_writes;
      }

      // The number of times the file has been written by this object
      std::uint64_t writes() const { return _writes; }

      static std::vector<char> encode(const Checksum256&                  chain,
                                      const std::vector<ConsensusRecord>& records)
      {
         std::vector<char> payload(reinterpret_cast<const char*>(chain.data()),
                                   reinterpret_cast<const char*>(chain.data()) + chain.size());
         put32(payload, static_cast<std::uint32_t>(records.size()));
         for (const auto& record : records)
         {
            put64(payload, record.producer.value);
            put32(payload, record.term);
            put64(payload, record.votedFor.value);
            putBlock(payload, record.bestConfirm);
            putBlock(payload, record.bestPrepared);
            putConfirms(payload, record.prepares);
            payload.push_back(record.nextPrepares ? 1 : 0);
            if (record.nextPrepares)
               putConfirms(payload, *record.nextPrepares);
         }
         std::vector<char> result(magic, magic + sizeof(magic));
         put32(result, version);
         put32(result, static_cast<std::uint32_t>(payload.size()));
         result.insert(result.end(), payload.begin(), payload.end());
         auto hash = sha256(payload.data(), payload.size());
         result.insert(result.end(), reinterpret_cast<const char*>(hash.data()),
                       reinterpret_cast<const char*>(hash.data()) + hash.size());
         return result;
      }

      static std::pair<Checksum256, std::vector<ConsensusRecord>> decode(
          std::span<const char> data)
      {
         Reader header{data};
         if (data.size() < sizeof(magic) || std::memcmp(data.data(), magic, sizeof(magic)) != 0)
            throw std::runtime_error("consensus record: not a consensus record file");
         header.pos = sizeof(magic);
         if (auto v = header.get32(); v != version)
            throw std::runtime_error("consensus record: version " + std::to_string(v) +
                                     ", this node reads version " + std::to_string(version));
         auto size = header.get32();
         if (data.size() - header.pos != std::size_t{size} + 32)
            throw std::runtime_error("consensus record: wrong size");
         auto payload = data.subspan(header.pos, size);
         auto hash    = sha256(payload.data(), payload.size());
         if (std::memcmp(hash.data(), data.data() + header.pos + size, 32) != 0)
            throw std::runtime_error("consensus record: checksum does not match");
         Reader      in{payload};
         Checksum256 chain;
         in.need(chain.size());
         std::memcpy(chain.data(), payload.data(), chain.size());
         in.pos = chain.size();
         std::vector<ConsensusRecord> result;
         auto                         count = in.get32();
         for (std::uint32_t i = 0; i < count; ++i)
         {
            ConsensusRecord record;
            record.producer     = AccountNumber{in.get64()};
            record.term         = in.get32();
            record.votedFor     = AccountNumber{in.get64()};
            record.bestConfirm  = in.getBlock();
            record.bestPrepared = in.getBlock();
            record.prepares     = in.getConfirms();
            auto hasNext        = in.get8();
            if (hasNext > 1)
               throw std::runtime_error("consensus record: invalid");
            if (hasNext)
               record.nextPrepares = in.getConfirms();
            result.push_back(std::move(record));
         }
         if (in.pos != payload.size())
            throw std::runtime_error("consensus record: invalid");
         return {chain, std::move(result)};
      }

     private:
      static void put32(std::vector<char>& out, std::uint32_t value)
      {
         for (int i = 0; i < 4; ++i)
            out.push_back(static_cast<char>(value >> (8 * i)));
      }
      static void put64(std::vector<char>& out, std::uint64_t value)
      {
         for (int i = 0; i < 8; ++i)
            out.push_back(static_cast<char>(value >> (8 * i)));
      }
      static void putBlock(std::vector<char>& out, const ConsensusRecordBlock& block)
      {
         put32(out, block.term);
         put32(out, block.blockNum);
         out.insert(out.end(), reinterpret_cast<const char*>(block.id.data()),
                    reinterpret_cast<const char*>(block.id.data()) + block.id.size());
      }
      static void putConfirms(std::vector<char>&                         out,
                              const std::vector<ConsensusRecordConfirm>& confirms)
      {
         put32(out, static_cast<std::uint32_t>(confirms.size()));
         for (const auto& confirm : confirms)
         {
            put64(out, confirm.producer.value);
            put32(out, static_cast<std::uint32_t>(confirm.signature.size()));
            out.insert(out.end(), confirm.signature.begin(), confirm.signature.end());
         }
      }

      struct Reader
      {
         std::span<const char> data;
         std::size_t           pos = 0;
         void                  need(std::size_t n) const
         {
            if (data.size() - pos < n)
               throw std::runtime_error("consensus record: truncated");
         }
         std::uint8_t get8()
         {
            need(1);
            return static_cast<std::uint8_t>(data[pos++]);
         }
         std::uint32_t get32()
         {
            need(4);
            std::uint32_t result = 0;
            for (int i = 0; i < 4; ++i)
               result |= std::uint32_t{static_cast<std::uint8_t>(data[pos++])} << (8 * i);
            return result;
         }
         std::uint64_t get64()
         {
            need(8);
            std::uint64_t result = 0;
            for (int i = 0; i < 8; ++i)
               result |= std::uint64_t{static_cast<std::uint8_t>(data[pos++])} << (8 * i);
            return result;
         }
         ConsensusRecordBlock getBlock()
         {
            ConsensusRecordBlock result;
            result.term     = get32();
            result.blockNum = get32();
            need(result.id.size());
            std::memcpy(result.id.data(), data.data() + pos, result.id.size());
            pos += result.id.size();
            return result;
         }
         std::vector<ConsensusRecordConfirm> getConfirms()
         {
            std::vector<ConsensusRecordConfirm> result;
            auto                                count = get32();
            for (std::uint32_t i = 0; i < count; ++i)
            {
               ConsensusRecordConfirm confirm;
               confirm.producer = AccountNumber{get64()};
               auto size        = get32();
               need(size);
               confirm.signature.assign(data.begin() + pos, data.begin() + pos + size);
               pos += size;
               result.push_back(std::move(confirm));
            }
            return result;
         }
      };

      // fsync returns once the data has been handed to the drive. On macOS
      // the drive may still hold it in its cache, and only F_FULLFSYNC
      // waits for it to be on the medium; a power loss is exactly what
      // this record has to survive.
      static void sync(int fd, const std::filesystem::path& what)
      {
         int result;
         do
         {
#ifdef F_FULLFSYNC
            result = ::fcntl(fd, F_FULLFSYNC);
            if (result < 0 && errno != EINTR)
               result = ::fsync(fd);
#else
            result = ::fsync(fd);
#endif
         } while (result < 0 && errno == EINTR);
         if (result < 0)
            throw std::runtime_error("cannot sync " + what.string() + ": " +
                                     std::strerror(errno));
      }

      void write(const std::vector<char>& data)
      {
         auto tmp = _file;
         tmp += ".tmp";
         int fd = ::open(tmp.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
         if (fd < 0)
            throw std::runtime_error("cannot create " + tmp.string() + ": " +
                                     std::strerror(errno));
         try
         {
            std::size_t offset = 0;
            while (offset < data.size())
            {
               auto written = ::write(fd, data.data() + offset, data.size() - offset);
               if (written < 0 && errno == EINTR)
                  continue;
               if (written <= 0)
                  throw std::runtime_error("cannot write " + tmp.string() + ": " +
                                           std::strerror(errno));
               offset += written;
            }
            sync(fd, tmp);
         }
         catch (...)
         {
            ::close(fd);
            throw;
         }
         ::close(fd);
         if (::rename(tmp.c_str(), _file.c_str()) != 0)
            throw std::runtime_error("cannot replace " + _file.string() + ": " +
                                     std::strerror(errno));
         syncDirectory();
      }

      // A rename is only durable when the directory is
      void syncDirectory()
      {
         auto dir = _file.parent_path();
         if (dir.empty())
            dir = ".";
         int dirfd = ::open(dir.c_str(), O_RDONLY);
         if (dirfd < 0)
            throw std::runtime_error("cannot open " + dir.string() + ": " +
                                     std::strerror(errno));
         try
         {
            sync(dirfd, dir);
         }
         catch (...)
         {
            ::close(dirfd);
            throw;
         }
         ::close(dirfd);
      }

      std::filesystem::path        _file;
      Checksum256                  _chain = {};
      std::vector<ConsensusRecord> _records;
      std::uint64_t                _writes = 0;
   };
}  // namespace psibase::net
