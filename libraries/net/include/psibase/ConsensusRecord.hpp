#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psio/to_hex.hpp>

#include <algorithm>
#include <cerrno>
#include <chrono>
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
#include <sys/file.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

namespace psibase::net
{
   // What a producer must remember across a restart so that it never signs
   // two consensus messages that contradict each other.
   //
   // None of this is chain state. It is what this node, as this producer,
   // has promised to the others; it is not in the state checksum or in a
   // snapshot, and a fork switch or a loaded snapshot does not change it.
   // It is kept in a small memory-mapped file next to the database
   // (ConsensusRecordStore), in the same format by the C++ and the Rust
   // node (rust/node/psinode/src/consensus_record.rs).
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
   // The wait of a producer name without a record (blocknet.hpp, "the
   // wait") is drawn between these unless the node is configured
   // otherwise (psinode: consensus-record-wait-min, -max).
   inline constexpr std::chrono::seconds default_missing_record_wait_min{300};
   inline constexpr std::chrono::seconds default_missing_record_wait_max{600};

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

   // When the record is forced to the disk. By default never: the file is
   // mapped shared and updated in place, which survives the process being
   // killed at any instruction, and that is the case this record is for.
   // It does not survive a loss of power, as the database does not at its
   // default level (psinode's database-sync, which this follows: none,
   // flush, full).
   //
   // After a loss of power without a sync the file can hold a record that
   // is older than what the producer last signed, and it looks valid: the
   // producer then starts from a promise it has since gone beyond, as a
   // producer without any record would, only without the wait. Nothing
   // detects that; an operator who needs to exclude it runs with
   // database-sync flush or full and pays for a sync before every
   // signature (libraries/net/test/record_sync_cost.py measures it).
   //
   // In so many words: the record does not cover a loss of power unless
   // sync is turned on. With database-sync none the power loss can roll
   // back the record and the database independently, each to some earlier
   // state of its own. A BFT leader that had produced and prepared block B
   // can come back with neither B nor the record of its prepare, find the
   // view still its own, lead again and prepare another block B' at that
   // height: two prepares of one producer in one view. What is covered at
   // the default is the process being killed (and the machine staying
   // up), which is the common case.
   //
   // One more gap, with any sync level, is described where a block is
   // produced (blocknet.hpp, the block timer in start_leader): a store
   // that begins to fail is discovered after the block exists.
   enum class ConsensusRecordSync
   {
      none,   // never: the page cache keeps what a killed process wrote
      flush,  // msync and fsync before the caller may send
      full    // also the drive's cache (F_FULLFSYNC where it differs)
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
   // Nothing is written before the node has a chain: a record is of a
   // chain. (A file from an earlier build of this format can carry the zero
   // id, "no chain yet", written by a producer that started on an empty
   // database. What it says, that nothing was signed on the chain to come,
   // is what cannot be known of a chain that is then learned from peers:
   // such records are not taken over, see forChain.)
   //
   // Only one process uses a file: the store holds an exclusive advisory
   // lock (flock) on `<file>.lock` for as long as it lives, and a second
   // store on the same file fails to open. (The lock is a file of its own
   // because the record file is replaced when it is set aside, and need not
   // exist yet.) psinode's database has such a lock too, so that a second
   // psinode on one directory stops before it gets here; this one also
   // holds between the C++ and the Rust node, and for a record file that
   // is not beside its database.
   //
   // Every byte of the file is written when it is made (it is not left
   // as a hole). On a file system that allocates what is written and
   // then writes in place, the blocks are the file's from then on: a full
   // disk is an error of the update that makes the file, which is
   // reported and after which nothing is signed, and not a fault (SIGBUS)
   // at the first write into a mapped page later.
   //
   // No more than that is promised. On a copy-on-write file system (a
   // write to a mapped page takes a new block: always on btrfs or ZFS, on
   // APFS for a block that a snapshot or a clone still holds) and on one
   // that compresses (a run of zeros takes almost nothing), writing zeros
   // reserves nothing, and a write into the mapped file on a full disk
   // can still end the process with SIGBUS. That kills the node before
   // the message that the write was for is sent, so nothing is signed
   // without its record; the slot being written is left with a checksum
   // that does not match and the file reads back as before the update.
   // It is an outage, not a double signature. Keep the node directory
   // off a disk that fills up.
   //
   // The file has a fixed size: a header that never changes once it is
   // written, and two slots. All integers are little-endian.
   //
   //   header, 65536 bytes (so that a slot starts on a page boundary
   //   whatever the size of a page):
   //     "psibcons"               8 bytes
   //     version = 3              u32
   //     size of the header       u32 (65536)
   //     size of a slot           u32 (65536)
   //     number of slots          u32 (2)
   //     zero                     to the end of the header
   //   slot, 65536 bytes, twice:
   //     sha256 of what follows   32 bytes: of the sequence number, the
   //                              size and the payload
   //     sequence number          u64
   //     size of the payload      u32
   //     payload:
   //       chain id               32 bytes (zero: no chain yet)
   //       number of records      u32
   //       for each record:
   //         producer             u64
   //         term                 u32
   //         votedFor             u64
   //         bestConfirm          u32 term, u32 blockNum, 32 bytes id
   //         bestPrepared         u32 term, u32 blockNum, 32 bytes id
   //         prepares             u32 count, then for each:
   //                                u64 producer, u32 size, signature
   //         has nextPrepares     u8 (0 or 1)
   //         nextPrepares         as prepares, if present
   //
   // The state is the payload of the slot whose checksum is right and
   // whose sequence number is the higher. An update writes the other slot
   // (the payload, the size, the sequence number, and the checksum last)
   // and never touches the current one. A process that is killed at any
   // point of an update leaves the slot it was writing with a checksum
   // that does not match, or complete; the file then holds the state from
   // before the update, or the new one, and nothing in between.
   //
   // (The chain id is in the payload and not in the header for the same
   // reason: it changes once, from zero to the chain's, and a header that
   // was updated in place could be found half written.)
   //
   // A payload must fit a slot: 65,492 bytes. That is 100 producers with
   // 150-byte signatures in both lists of prepares, several times over.
   // If the records do not fit, the prepares are left out (they constrain
   // nothing; a restarted producer then cannot lead the view after a
   // restart until a block is prepared again); if they still do not fit,
   // store() fails and nothing is signed.
   //
   // store() returns when the update is in the mapped file (and on the
   // disk if a sync level asks for it), and only then may the caller send
   // what it recorded.
   class ConsensusRecordStore
   {
     public:
      static constexpr char          magic[8]   = {'p', 's', 'i', 'b', 'c', 'o', 'n', 's'};
      static constexpr std::uint32_t version    = 3;
      static constexpr std::uint32_t headerSize = 65536;
      static constexpr std::uint32_t slotSize   = 65536;
      static constexpr std::uint32_t slotCount  = 2;
      // checksum, sequence number, size
      static constexpr std::uint32_t slotHeader = 32 + 8 + 4;
      static constexpr std::uint32_t maxPayload = slotSize - slotHeader;
      static constexpr std::size_t   fileSize   = headerSize + std::size_t{slotCount} * slotSize;

      // What the operator is told when the file cannot be read back. The
      // same text in the Rust node (consensus_record.rs).
      static std::string unreadable(const std::filesystem::path& file, const std::string& why)
      {
         return "The consensus record " + file.string() + " cannot be read (" + why +
                "). It holds what this node's producers have voted for and signed, and "
                "without it this node cannot know what it must not sign again, so it does not "
                "start. If you have an intact copy of the file that is at least as new as the "
                "last time this node ran as a producer, put it back. Otherwise move the file "
                "away and start the node: its producer then signs nothing for a time between 5 "
                "and 10 minutes (unless consensus-record-wait-min and consensus-record-wait-max "
                "say otherwise), drawn at random, counted from the start, and then keeps a new "
                "record. The wait is there so that whatever this producer signed before has "
                "been decided or has timed out. Only if you know that nothing it signed in the "
                "current term (CFT) or view (BFT) is still undecided, you can end the wait by "
                "starting the node with --skip-consensus-record-wait.";
      }

      // What a file holds: see the layout above.
      struct Image
      {
         Checksum256                  chain = {};
         std::vector<ConsensusRecord> records;
         // The slot that holds the state and its sequence number; no slot
         // (and sequence 0) in a file that was never written.
         std::optional<std::uint32_t> slot;
         std::uint64_t                sequence = 0;
      };

      // Maps the file if there is one. A file that cannot be read back
      // (not this format, or both slots written and neither with a right
      // checksum) is an error, not an empty record: the node cannot know
      // what it promised.
      //
      // The store takes the lock of the file (see above) unless `locked`
      // is false: that is for looking at a file (a test, a tool), never
      // for a node. If the directory of the file does not exist yet the
      // lock is taken with the first update.
      explicit ConsensusRecordStore(std::filesystem::path file,
                                    ConsensusRecordSync   sync   = ConsensusRecordSync::none,
                                    bool                  locked = true)
          : _file(std::move(file)), _sync(sync), _locked(locked)
      {
         if (_locked)
         {
            std::error_code ec;
            auto            dir = _file.parent_path();
            if (dir.empty() || std::filesystem::is_directory(dir, ec))
               lock();
         }
         if (std::filesystem::exists(_file))
         {
            try
            {
               map();
               _image = read({_map, fileSize});
            }
            catch (std::exception& e)
            {
               unmap();
               unlock();
               throw std::runtime_error(unreadable(_file, e.what()));
            }
         }
      }
      // What a second process is told
      static std::string inUse(const std::filesystem::path& file)
      {
         return "The consensus record " + file.string() +
                " is in use by another process (its lock " + file.string() +
                ".lock is held). Two nodes must not sign as the same producers from one "
                "record: this one does not start with it. Stop the other node, or give this "
                "one a database directory of its own.";
      }
      ConsensusRecordStore(const ConsensusRecordStore&)            = delete;
      ConsensusRecordStore& operator=(const ConsensusRecordStore&) = delete;
      ~ConsensusRecordStore()
      {
         unmap();
         unlock();
      }

      const std::filesystem::path&        path() const { return _file; }
      const std::vector<ConsensusRecord>& records() const { return _image.records; }
      // The chain the records are of; zero if they were written before the
      // node had a chain.
      const Checksum256& chainId() const { return _image.chain; }

      const ConsensusRecord* find(AccountNumber producer) const
      {
         for (const auto& record : _image.records)
         {
            if (record.producer == producer)
               return &record;
         }
         return nullptr;
      }

      // Makes `record` the record of its producer. Throws if it could not
      // be written; the state is then unchanged.
      void store(const ConsensusRecord& record)
      {
         auto next  = _image.records;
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
         update(_image.chain, std::move(next));
      }

      // The node has a chain and the file names none (there is no file, or
      // it is from before any chain, see above): from now on the store is
      // that chain's. Records from before any chain are not taken over.
      // Nothing is written until a record is stored.
      // Returns the number of records that were dropped.
      std::size_t forChain(const Checksum256& chain)
      {
         auto dropped = _image.records.size();
         _image.records.clear();
         _image.chain = chain;
         return dropped;
      }

      // The file is of another chain: it is renamed, not removed (the
      // operator may have pointed the node at the wrong database), and
      // this store starts empty for `chain`. Returns the new name:
      // <file>.chain-<the first 8 bytes of the other chain's id>, with .1,
      // .2, ... appended if that name is taken.
      std::filesystem::path setAside(const Checksum256& chain)
      {
         auto base = _file;
         base += ".chain-" + psio::to_hex(std::span<const char>{
                                 reinterpret_cast<const char*>(_image.chain.data()), 8});
         // An earlier file of that chain (or of one whose id starts alike)
         // is not overwritten: .1, .2, ... (No other process makes names
         // here meanwhile: this one holds the lock.)
         auto aside = base;
         for (unsigned n = 1; std::filesystem::exists(std::filesystem::symlink_status(aside)); ++n)
         {
            aside = base;
            aside += "." + std::to_string(n);
         }
         if (_locked)
            lock();
         unmap();
         if (::rename(_file.c_str(), aside.c_str()) != 0)
            throw std::runtime_error("cannot rename " + _file.string() + ": " +
                                     std::strerror(errno));
         if (_sync != ConsensusRecordSync::none)
            syncDirectory();
         _image       = {};
         _image.chain = chain;
         return aside;
      }

      // Makes the file now if there is none, with all its blocks (an
      // update does this itself). Throws if it cannot be made.
      void reserve()
      {
         if (_locked)
            lock();
         if (!_map)
            create();
      }

      // The number of times the file has been updated by this object
      std::uint64_t writes() const { return _writes; }

      // ---- the format ----

      static std::vector<char> header()
      {
         std::vector<char> result(magic, magic + sizeof(magic));
         put32(result, version);
         put32(result, headerSize);
         put32(result, slotSize);
         put32(result, slotCount);
         result.resize(headerSize);
         return result;
      }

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
         return payload;
      }

      static std::pair<Checksum256, std::vector<ConsensusRecord>> decode(
          std::span<const char> payload)
      {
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

      // Writes a slot the way an update does: the payload, the size, the
      // sequence number, and the checksum last. `limit` stops it after
      // that many bytes, as a process that is killed is stopped (for the
      // test that no such stop leaves a state that was never stored).
      // \pre payload.size() <= maxPayload
      static void writeSlot(char*                 slot,
                            std::uint64_t         sequence,
                            std::span<const char> payload,
                            std::size_t           limit = ~std::size_t{0})
      {
         std::vector<char> head;
         put64(head, sequence);
         put32(head, static_cast<std::uint32_t>(payload.size()));
         std::vector<char> hashed = head;
         hashed.insert(hashed.end(), payload.begin(), payload.end());
         auto hash = sha256(hashed.data(), hashed.size());
         auto copy = [&](char* to, const char* from, std::size_t n)
         {
            n = std::min(n, limit);
            std::memcpy(to, from, n);
            limit -= n;
         };
         copy(slot + slotHeader, payload.data(), payload.size());
         copy(slot + 40, head.data() + 8, 4);
         copy(slot + 32, head.data(), 8);
         copy(slot, reinterpret_cast<const char*>(hash.data()), hash.size());
      }
      // The number of bytes an update with this payload writes
      static std::size_t updateSize(std::size_t payloadSize) { return payloadSize + slotHeader; }

      // Reads a file's bytes. Throws if they are not a record file or hold
      // no state although one was written.
      static Image read(std::span<const char> data)
      {
         if (data.size() != fileSize)
            throw std::runtime_error("consensus record: the file has " +
                                     std::to_string(data.size()) + " bytes, not " +
                                     std::to_string(fileSize));
         if (std::memcmp(data.data(), magic, sizeof(magic)) != 0)
            throw std::runtime_error("consensus record: not a consensus record file");
         Reader in{data};
         in.pos = sizeof(magic);
         if (auto v = in.get32(); v != version)
            throw std::runtime_error("consensus record: version " + std::to_string(v) +
                                     ", this node reads version " + std::to_string(version));
         if (in.get32() != headerSize || in.get32() != slotSize || in.get32() != slotCount)
            throw std::runtime_error("consensus record: unexpected layout");
         Image       result;
         std::size_t damaged = 0;
         std::optional<std::span<const char>> best;
         for (std::uint32_t i = 0; i < slotCount; ++i)
         {
            auto   slot = data.subspan(headerSize + std::size_t{i} * slotSize, slotSize);
            Reader head{slot};
            head.pos      = 32;
            auto sequence = head.get64();
            auto size     = head.get32();
            bool valid = false;
            if (size <= maxPayload)
            {
               auto hash = sha256(slot.data() + 32, 12 + size);
               valid     = std::memcmp(hash.data(), slot.data(), 32) == 0;
            }
            if (!valid)
            {
               // (a slot that was never written is all zero)
               if (std::ranges::any_of(slot.first(slotHeader), [](char c) { return c != 0; }))
                  ++damaged;
               continue;
            }
            if (!best || sequence > result.sequence)
            {
               best            = slot.subspan(slotHeader, size);
               result.slot     = i;
               result.sequence = sequence;
            }
         }
         if (best)
            std::tie(result.chain, result.records) = decode(*best);
         else if (damaged == slotCount)
            throw std::runtime_error("consensus record: no slot has a matching checksum");
         // (No state and a slot that was never written: the file is new,
         // or its very first update was cut short. Before that update
         // there was no record, and that is the state.)
         return result;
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

      // The update: into the slot that does not hold the state.
      void update(const Checksum256& chain, std::vector<ConsensusRecord> records)
      {
         auto payload = encode(chain, records);
         if (payload.size() > maxPayload)
         {
            // The prepares constrain nothing (see above)
            for (auto& record : records)
            {
               record.prepares.clear();
               if (record.nextPrepares)
                  record.nextPrepares->clear();
            }
            payload = encode(chain, records);
            if (payload.size() > maxPayload)
               throw std::runtime_error("the consensus record does not fit its file: " +
                                        std::to_string(payload.size()) + " bytes, at most " +
                                        std::to_string(maxPayload));
         }
         if (_locked)
            lock();
         if (!_map)
            create();
         std::uint32_t target   = _image.slot ? (*_image.slot + 1) % slotCount : 0;
         auto          sequence = _image.sequence + 1;
         char*         slot     = _map + headerSize + std::size_t{target} * slotSize;
         writeSlot(slot, sequence, payload);
         if (_sync != ConsensusRecordSync::none)
         {
            // (the whole slot: it starts and ends on a page boundary)
            if (::msync(slot, slotSize, MS_SYNC) != 0)
               throw std::runtime_error("cannot sync " + _file.string() + ": " +
                                        std::strerror(errno));
            sync(_fd, _file);
         }
         _image.chain    = chain;
         _image.records  = std::move(records);
         _image.slot     = target;
         _image.sequence = sequence;
         ++_writes;
      }

      // A new file appears whole: made under another name, with its
      // header and all its blocks, and renamed.
      void create()
      {
         auto tmp = _file;
         tmp += ".tmp";
         int fd = ::open(tmp.c_str(), O_RDWR | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
         if (fd < 0)
            throw std::runtime_error("cannot create " + tmp.string() + ": " +
                                     std::strerror(errno));
         try
         {
            // Every byte is written, where ftruncate alone would leave
            // holes. On a file system that allocates what is written and
            // writes in place, the blocks are the file's from here on, and
            // a disk that has no room for them says so now. On a
            // copy-on-write or compressing file system this reserves
            // nothing (see "No more than that is promised" above).
            auto data = header();
            data.resize(fileSize);
            std::size_t offset = 0;
            while (offset < data.size())
            {
               auto written = ::pwrite(fd, data.data() + offset, data.size() - offset, offset);
               if (written < 0 && errno == EINTR)
                  continue;
               if (written <= 0)
                  throw std::runtime_error("cannot write " + tmp.string() + ": " +
                                           std::strerror(errno));
               offset += written;
            }
            if (_sync != ConsensusRecordSync::none)
               sync(fd, tmp);
         }
         catch (...)
         {
            ::close(fd);
            // (what there is of it holds blocks that a full disk needs)
            ::unlink(tmp.c_str());
            throw;
         }
         ::close(fd);
         if (::rename(tmp.c_str(), _file.c_str()) != 0)
         {
            auto error = errno;
            ::unlink(tmp.c_str());
            throw std::runtime_error("cannot replace " + _file.string() + ": " +
                                     std::strerror(error));
         }
         if (_sync != ConsensusRecordSync::none)
            syncDirectory();
         map();
      }

      void map()
      {
         int fd = ::open(_file.c_str(), O_RDWR | O_CLOEXEC);
         if (fd < 0)
            throw std::runtime_error(std::string("the file cannot be opened: ") +
                                     std::strerror(errno));
         struct stat st;
         if (::fstat(fd, &st) != 0 || static_cast<std::size_t>(st.st_size) != fileSize)
         {
            auto size = st.st_size;
            ::close(fd);
            throw std::runtime_error("consensus record: the file has " + std::to_string(size) +
                                     " bytes, not " + std::to_string(fileSize));
         }
         void* p = ::mmap(nullptr, fileSize, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
         if (p == MAP_FAILED)
         {
            ::close(fd);
            throw std::runtime_error(std::string("the file cannot be mapped: ") +
                                     std::strerror(errno));
         }
         _map = static_cast<char*>(p);
         _fd  = fd;
      }

      void unmap()
      {
         if (_map)
            ::munmap(_map, fileSize);
         if (_fd >= 0)
            ::close(_fd);
         _map = nullptr;
         _fd  = -1;
      }

      // The exclusive lock of the file, held until the store goes.
      void lock()
      {
         if (_lockfd >= 0)
            return;
         auto name = _file;
         name += ".lock";
         int fd = ::open(name.c_str(), O_RDWR | O_CREAT | O_CLOEXEC, 0600);
         if (fd < 0)
            throw std::runtime_error("cannot open " + name.string() + ": " +
                                     std::strerror(errno));
         int result;
         do
         {
            result = ::flock(fd, LOCK_EX | LOCK_NB);
         } while (result != 0 && errno == EINTR);
         if (result != 0)
         {
            auto error = errno;
            ::close(fd);
            if (error == EWOULDBLOCK)
               throw std::runtime_error(inUse(_file));
            throw std::runtime_error("cannot lock " + name.string() + ": " +
                                     std::strerror(error));
         }
         _lockfd = fd;
      }
      void unlock()
      {
         // (closing the descriptor releases the lock; the file stays)
         if (_lockfd >= 0)
            ::close(_lockfd);
         _lockfd = -1;
      }

      // fsync returns once the data has been handed to the drive. On macOS
      // the drive may still hold it in its cache, and only F_FULLFSYNC
      // waits for it to be on the medium.
      void sync(int fd, const std::filesystem::path& what)
      {
         int result;
         do
         {
#ifdef F_FULLFSYNC
            if (_sync == ConsensusRecordSync::full)
            {
               result = ::fcntl(fd, F_FULLFSYNC);
               if (result < 0 && errno != EINTR)
                  result = ::fsync(fd);
            }
            else
#endif
               result = ::fsync(fd);
         } while (result < 0 && errno == EINTR);
         if (result < 0)
            throw std::runtime_error("cannot sync " + what.string() + ": " +
                                     std::strerror(errno));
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

      std::filesystem::path _file;
      ConsensusRecordSync   _sync;
      bool                  _locked;
      int                   _lockfd = -1;
      Image                 _image;
      char*                 _map    = nullptr;
      int                   _fd     = -1;
      std::uint64_t         _writes = 0;
   };
}  // namespace psibase::net
