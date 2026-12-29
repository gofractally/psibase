#include <boost/iostreams/filter/gzip.hpp>
#include <boost/iostreams/filtering_stream.hpp>
#include <algorithm>
#include <cstdint>
#include <fstream>
#include <iostream>
#include <vector>

#include <psibase/KvMerkle.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/SnapshotHeader.hpp>
#include <psibase/SnapshotOwnRows.hpp>
#include <psibase/SnapshotThreshold.hpp>
#include <psibase/db.hpp>
#include <psibase/tester.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include "LightValidator.hpp"
#include "cli.hpp"

#include <psio/to_hex.hpp>

#include <optional>
#include <tuple>

using psibase::BlockNum;
using psibase::Checksum256;
using psibase::DbId;
using psibase::KvMerkle;
using namespace psibase::snapshot;
namespace raw = psibase::tester::raw;
using psibase::cli::Option;
using psibase::cli::parse;
using psibase::cli::PositionalOptions;

// snapshot format:
// header
// (dbid size32 key size32 value)*

// A snapshot must include a subset of blocks (sufficient to prove validity)

void write_u32(std::uint32_t value, auto& stream)
{
   stream.write(reinterpret_cast<const char*>(&value), sizeof(value));
}

void write_row(std::uint32_t         db,
               std::span<const char> key,
               std::span<const char> value,
               auto&                 stream)
{
   std::uint32_t key_size   = key.size();
   std::uint32_t value_size = value.size();
   write_u32(db, stream);
   write_u32(key_size, stream);
   stream.write(key.data(), key_size);
   write_u32(value_size, stream);
   stream.write(value.data(), value_size);
}

// The row the tester's last search found, as an item: its key and the
// `valueSize` bytes of its value.
void fromResult(KvMerkle::Item& item, std::uint32_t valueSize)
{
   item.resize(raw::getKey(nullptr, 0), valueSize);
   auto key = item.keyBytes();
   raw::getKey(key.data(), key.size());
   auto value = item.valueBytes();
   raw::getResult(value.data(), value.size(), 0);
}

// Every row of a database, in key order, to the file and to `merkle`.
// Whether the database has a row.
bool write_db(std::uint32_t chain, DbId db, auto& stream, KvMerkle& merkle)
{
   bool           any = false;
   KvMerkle::Item item{std::span<const char>{}, {}};
   while (true)
   {
      auto          key        = item.key();
      std::uint32_t value_size = raw::kvGreaterEqual(chain, db, key.data(), key.size(), 0);
      if (value_size == 0xffffffffu)
         return any;
      fromResult(item, value_size);
      write_row(static_cast<std::uint32_t>(db), item.key(), item.value(), stream);
      merkle.push(item);
      item.nextKey();
      any = true;
   }
}

void write_rows(std::uint32_t chain, DbId db, std::span<const char> prefix, auto& stream)
{
   KvMerkle::Item item{prefix, {}};
   while (true)
   {
      auto          key = item.key();
      std::uint32_t value_size =
          raw::kvGreaterEqual(chain, db, key.data(), key.size(), prefix.size());
      if (value_size == 0xffffffffu)
         return;
      fromResult(item, value_size);
      write_row(static_cast<std::uint32_t>(db), item.key(), item.value(), stream);
      item.nextKey();
   }
}

// A row of the block log as a snapshot file carries it: the PSSZ of the
// block, not the form it is stored in
// (doc/consensus/block-sections.md, S7). The stored form is each node's
// own, and a file one node writes is read, and compared byte for byte,
// by another.
void write_block_log(std::uint32_t chain, auto& stream)
{
   KvMerkle::Item item{std::span<const char>{}, {}};
   while (true)
   {
      auto          key = item.key();
      std::uint32_t value_size =
          raw::kvGreaterEqual(chain, DbId::blockLog, key.data(), key.size(), 0);
      if (value_size == 0xffffffffu)
         return;
      fromResult(item, value_size);
      write_row(static_cast<std::uint32_t>(DbId::blockLog), item.key(),
                psio::to_pssz(psibase::fromStored(item.value())), stream);
      item.nextKey();
   }
}

// This needs to write three different locations
// - blockLog
// - blockProof
// - BlockData
// - ConsensusChange(?) can be reconstructed
//
// With `copy` false nothing is written and no signature is asked for: the
// walk is made for `commit_required` alone, the blocks whose data a loader
// needs, where the whole block log and every block proof are in the file
// anyway (--blocks; gofractally/psibase#2505). The twin of
// write_consensus_change_blocks in rust/node/psinode/src/create_snapshot.rs.
void write_consensus_change_blocks(std::uint32_t             chain,
                                   const psibase::StatusRow& status,
                                   BlockNum                  start,
                                   BlockNum                  end,
                                   bool                      copy,
                                   auto&                     stream,
                                   std::vector<BlockNum>&    signatures_required,
                                   std::vector<Checksum256>& commit_required)
{
   BlockNum          last = 0;
   Checksum256       lastId;
   std::vector<char> key = psio::encode(psio::key{}, psibase::consensusChangeKey(start));
   std::vector<char> value;
   std::vector<char> blockKey;
   std::vector<char> block;
   auto              copy_block = [&](BlockNum num)
   {
      if (num <= last || num >= end)
         return;
      blockKey.clear();
      psio::to_key(num, blockKey);
      auto size = raw::kvGet(chain, DbId::blockLog, blockKey.data(), blockKey.size());
      if (size == -1)
         psibase::abortMessage("Block " + std::to_string(num) + " is not in the block log");
      block.resize(size);
      raw::getResult(block.data(), size, 0);
      // A row of the block log, in the stored form. Only the header is
      // read: nothing is inflated.
      auto header = psibase::storedHeader(block);
      lastId      = psibase::BlockInfo{header}.blockId;
      if (copy)
      {
         // Drop transactions. We don't need them
         block = psio::to_pssz(psibase::Block{header});
         write_row(static_cast<std::uint32_t>(DbId::blockLog), blockKey, block, stream);
      }
      last = num;
   };
   auto prefix_size = psio::key_size(psibase::consensusChangePrefix());
   auto read_next   = [&]() -> std::optional<psibase::ConsensusChangeRow>
   {
      auto size = raw::kvGreaterEqual(chain, psibase::ConsensusChangeRow::db, key.data(),
                                      key.size(), prefix_size);
      if (size == -1)
         return {};
      value.resize(size);
      raw::getResult(value.data(), value.size(), 0);
      key.resize(raw::getKey(nullptr, 0));
      raw::getKey(key.data(), key.size());
      key.push_back('\0');
      auto result = psio::from_pssz<psibase::ConsensusChangeRow>(value);
      if (result.start >= end)
         return {};
      return result;
   };
   while (auto item = read_next())
   {
      if (item->end < end)
      {
         copy_block(item->start);
         copy_block(item->commit);
         copy_block(item->end);
         commit_required.push_back(lastId);
         if (copy)
            signatures_required.push_back(item->end);
      }
      else
      {
         for (BlockNum i = item->start; i < end; ++i)
         {
            copy_block(i);
            commit_required.push_back(lastId);
            if (copy)
               signatures_required.push_back(i);
         }
      }
   }
   if (status.consensus.next)
   {
      for (BlockNum i = status.consensus.next->blockNum; i < end; ++i)
      {
         copy_block(i);
         commit_required.push_back(lastId);
         if (copy)
            signatures_required.push_back(i);
      }
   }
}

void write_block_signatures(std::uint32_t                chain,
                            const std::vector<BlockNum>& signatures_required,
                            auto&                        stream)
{
   std::vector<char> key;
   std::vector<char> value;
   for (BlockNum num : signatures_required)
   {
      key.clear();
      psio::to_key(num, key);
      auto size = raw::kvGet(chain, DbId::blockProof, key.data(), key.size());
      if (size != -1)
      {
         value.resize(size);
         raw::getResult(value.data(), value.size(), 0);
         write_row(static_cast<std::uint32_t>(DbId::blockProof), key, value, stream);
      }
   }
}

void write_block_data(std::uint32_t                   chain,
                      const std::vector<Checksum256>& commit_required,
                      auto&                           stream)
{
   // The only rows of the node's own database (65) a file has: the data
   // of blocks of which the file has the header. The row under exactly
   // the key of the block's data, and only if its value is exactly the
   // packing of a row of that block's id: the loader takes no other row
   // of this database and refuses the file that has one.
   std::vector<char> key;
   std::vector<char> value;
   for (auto id : commit_required)
   {
      key.clear();
      psio::to_key(psibase::blockDataKey(id), key);
      auto size = raw::kvGet(chain, DbId::nativeSubjective, key.data(), key.size());
      if (size != -1)
      {
         value.resize(size);
         raw::getResult(value.data(), value.size(), 0);
         if (!isBlockDataOf({id}, key, value))
            psibase::abortMessage(
                "the node's own database has, under the key of a block's data, a row that is "
                "not the data of that block: key " +
                psio::to_hex(key.begin(), key.end()));
         write_row(static_cast<std::uint32_t>(DbId::nativeSubjective), key, value, stream);
      }
   }
}

// What names the state delta of a block: a member of its entry in the
// fork database (doc/consensus/state-deltas.md, section 6)
std::optional<psibase::StateDeltaRef> delta_reference(std::uint32_t chain, const Checksum256& id)
{
   auto size = raw::getDeltaRef(chain, id);
   if (size == 0xffffffffu)
      return std::nullopt;
   return psio::from_pssz<psibase::StateDeltaRef>(psibase::getResult(size));
}

// A block's id starts with its number
BlockNum block_num(const Checksum256& id)
{
   BlockNum result = 0;
   for (int i = 0; i < 4; ++i)
      result = (result << 8) | static_cast<std::uint8_t>(id[i]);
   return result;
}

void write_header(const SnapshotHeader& header, auto& stream)
{
   write_u32(header.magic, stream);
   write_u32(header.version, stream);
}

void write_footer(const SnapshotFooter& self, auto& stream)
{
   write_row(SnapshotFooter::id, self.hash->key(), psio::to_pssz(*self.hash), stream);
   for (const auto& sig : self.signatures)
      write_row(SnapshotFooter::id, sig.key(), psio::to_pssz(sig), stream);
}

static const char* usage_brief =
    "Usage: psibase create-snapshot [-s KEY]... DATABASE SNAPSHOT-FILE";

static auto usage_full = R"(
Writes a snapshot of the chain to a file. The snapshot will hold the the most
recent state that is signed by the block producers.

Options:
  -s, --sign KEY-FILE   Signs the snapshot with this key
  -b, --blocks          Include the block log
  -h, --help            Prints a help message
)";

int main(int argc, const char* const* argv)
{
   std::vector<std::string_view> key_files;
   std::string_view              database_file;
   std::string_view              snapshot_file;
   bool                          help   = false;
   bool                          blocks = false;
   bool                          gzip   = false;
   auto opts = std::tuple(Option{&blocks, 'b', "blocks"}, Option{&gzip, 'z', "gzip"},
                          Option{&key_files, 's', "sign"}, Option{&help, 'h', "help"},
                          PositionalOptions{&database_file, &snapshot_file});
   if (!parse(argc, argv, opts))
   {
      std::cerr << usage_brief << std::endl;
      return 2;
   }
   if (help)
   {
      std::cerr << usage_brief << '\n' << usage_full;
      return 2;
   }
   if (snapshot_file.data() == nullptr)
   {
      std::cerr << usage_brief << std::endl;
      return 2;
   }
   psibase::KeyList keys;
   SnapshotFooter   footer;
   for (auto key : key_files)
   {
      auto contents = psibase::readWholeFile(key);
      auto pvt      = SystemService::AuthSig::PrivateKeyInfo{
          SystemService::AuthSig::parsePrivateKeyInfo({contents.data(), contents.size()})};
      auto pub = SystemService::AuthSig::getSubjectPublicKeyInfo(pvt);
      keys.emplace_back(std::move(pub), std::move(pvt));
   }
   psibase::TestChain chain(database_file, O_RDONLY);
   auto               handle = chain.nativeHandle();
   // A member of the checksum the producers signed
   std::optional<psibase::StateDeltaRef> headDelta;
   {
      auto key       = psio::encode(psio::key{}, psibase::snapshotPrefix());
      auto size      = raw::kvMax(handle, psibase::SnapshotRow::db, key.data(), key.size());
      auto prefixLen = key.size();
      while (true)
      {
         if (size == -1)
         {
            std::cerr << "No verified snapshot available" << std::endl;
            return 1;
         }
         auto snapshot = psio::from_pssz<psibase::SnapshotRow>(psibase::getResult(size));
         key.resize(raw::getKey(nullptr, 0));
         raw::getKey(key.data(), key.size());
         raw::getFork(handle, snapshot.id);
         auto status = chain.kvGet<psibase::StatusRow>(DbId::native, psibase::statusKey());
         if (!status || !status->head)
         {
            std::cerr << "No chain" << std::endl;
         }
         // (n + 2) / 3 for BFT, 1 for CFT: what load-snapshot and the node
         // ask for (psibase/SnapshotThreshold.hpp)
         std::size_t threshold = psibase::snapshot::signatureThreshold(status->consensus.current);
         // Producers are counted, not signatures: the row holds the
         // signatures in the order they arrived and one producer's can be
         // there twice. load-snapshot and the node count the same way; a
         // footer with fewer distinct signers than the threshold would be
         // written here and refused there.
         std::size_t signers = 0;
         if (snapshot.state)
         {
            std::vector<psibase::AccountNumber> accounts;
            for (const auto& signature : snapshot.state->signatures)
               accounts.push_back(signature.account);
            std::sort(accounts.begin(), accounts.end());
            signers = std::unique(accounts.begin(), accounts.end()) - accounts.begin();
         }
         if (snapshot.state && signers >= threshold)
         {
            // A state does not hold what names the delta of its block;
            // the block's entry in the fork database does, and the file
            // carries it (doc/consensus/state-deltas.md, section 6a, rule
            // 7). A file without it is refused by every node, so none is
            // made: not of block 1 either, the state before the chain's
            // first block, of which there is no delta.
            headDelta = delta_reference(handle, snapshot.id);
            if (!headDelta)
            {
               if (block_num(snapshot.id) < 2)
               {
                  std::cerr << "No snapshot is made of block " << block_num(snapshot.id)
                            << ": it is before the chain's first block, so there is no state "
                               "delta for the file to name, and a node takes no snapshot that "
                               "names none"
                            << std::endl;
                  return 1;
               }
               std::cerr << "This database has no reference of the state delta of block "
                         << psio::to_hex(snapshot.id.begin(), snapshot.id.end()) << std::endl;
               return 1;
            }
            footer.signatures = std::move(snapshot.state->signatures);
            break;
         }
         else
         {
            size = raw::kvLessThan(handle, psibase::SnapshotRow::db, key.data(), key.size(),
                                   prefixLen);
         }
      }
   }
   auto status = chain.kvGet<psibase::StatusRow>(DbId::native, psibase::statusKey());
   if (!status || !status->head)
   {
      std::cerr << "No chain" << std::endl;
      return 1;
   }
   std::ofstream                                                file;
   boost::iostreams::filtering_stream<boost::iostreams::output> out;
   if (gzip)
   {
      out.push(boost::iostreams::gzip_compressor{});
   }
   if (snapshot_file == std::string_view{"-"})
   {
      out.push(std::cout);
   }
   else
   {
      file.open(snapshot_file.data(), std::ios_base::trunc | std::ios_base::binary);
      if (!file)
      {
         std::cerr << "Failed to open " << snapshot_file << std::endl;
         return 1;
      }
      out.push(file);
   }
   write_header({}, out);
   footer.hash.emplace();
   footer.hash->headDelta = headDelta;
   KvMerkle merkle;
   write_db(handle, DbId::service, out, merkle);
   footer.hash->serviceRoot = std::move(merkle).root();
   write_db(handle, DbId::native, out, merkle);
   footer.hash->nativeRoot = std::move(merkle).root();
   std::vector<BlockNum>             need_signatures;
   std::vector<psibase::Checksum256> need_commit;
   // The walk over the changes of producers gives the blocks whose data
   // the file has (write_block_data). It is made with --blocks too, where
   // it writes nothing: a file with the whole block log has the same rows
   // of data, in the same order, as the file without. It used to have
   // none, and the loader refuses the block that ends a change of BFT
   // producers without what proves it (gofractally/psibase#2505). A file
   // without --blocks is the file it was, byte for byte.
   write_consensus_change_blocks(handle, *status, 0, status->head->header.blockNum + 1, !blocks,
                                 out, need_signatures, need_commit);
   if (blocks)
   {
      write_block_log(handle, out);
   }

   write_block_signatures(handle, need_signatures, out);
   if (blocks)
   {
      write_rows(handle, DbId::blockProof, {}, out);
   }

   // The events databases of index threads 1 to 3 (17, 18, 19), after the
   // databases with lower numbers and before the node's own rows: every
   // row the state holds, an erased row of the table of failed events
   // like any other. The checksum has their roots when any of the three
   // has a row, and only then: a database without a row writes nothing,
   // so a chain that makes no index request has the file it had
   // (rust/node/psinode-native/INDEX-THREADS.md, "Snapshots and the
   // signed state checksum").
   {
      psibase::snapshot::EventsRoots events;
      bool                           any = false;
      any |= write_db(handle, DbId::events1, out, merkle);
      events.events1 = std::move(merkle).root();
      any |= write_db(handle, DbId::events2, out, merkle);
      events.events2 = std::move(merkle).root();
      any |= write_db(handle, DbId::events3, out, merkle);
      events.events3 = std::move(merkle).root();
      if (any)
         footer.hash->eventsRoots = events;
   }

   write_block_data(handle, need_commit, out);
   if (!keys.empty())
   {
      StateSignatureInfo    info{*footer.hash};
      std::span<const char> preimage{info};
      auto                  hash = psibase::sha256(preimage.data(), preimage.size());
      for (const auto& key : keys)
      {
         // A KEY NAMES NO CODE, AND A CLAIM IS FORMED WHERE A CHAIN IS AT
         // HAND (doc/consensus/claims-build.md, 5.5): the claim of a
         // producer's key is the one the state's record has for it, with
         // the hash of the code that checks it. A key no producer of the
         // record has gets the hash of the code that the account of the
         // key's type holds in this state.
         const std::vector<char> spki{key.first.data.begin(), key.first.data.end()};
         psibase::Claim          pubkey;
         psibase::AccountNumber  account;
         for (const auto& prod :
              std::visit([](auto& c) { return c.producers; }, status->consensus.current.data))
         {
            if (!prod.auth.namesNoCode() && prod.auth.rawData == spki)
            {
               account = prod.name;
               pubkey  = prod.auth;
               break;
            }
         }
         if (pubkey.namesNoCode())
         {
            const auto type = psibase::requireVerifierFor(key.first.data);
            const auto code = chain.kvGet<psibase::CodeRow>(DbId::native, psibase::codeKey(type));
            psibase::check(
                code && code->codeHash != Checksum256{},
                "the state holds no code of " + type.str() + ", which checks this kind of key");
            pubkey = psibase::Claim{code->codeHash, spki};
         }
         auto           sigData = sign(key.second, hash);
         StateSignature sig{
             .account = account, .claim = pubkey, .rawData{sigData.begin(), sigData.end()}};
         footer.signatures.push_back(std::move(sig));
      }
   }
   write_footer(footer, out);
}
