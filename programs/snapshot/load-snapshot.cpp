#include <boost/iostreams/filter/gzip.hpp>
#include <boost/iostreams/filtering_stream.hpp>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <iostream>
#include <map>
#include <optional>
#include <set>
#include <span>
#include <string>
#include <string_view>
#include <vector>

#include <psibase/KvMerkle.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/SnapshotHeader.hpp>
#include <psibase/SnapshotOwnRows.hpp>
#include <psibase/SnapshotThreshold.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/tester.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include "LightValidator.hpp"

#include <psio/to_hex.hpp>

using psibase::BlockNum;
using psibase::DbId;
using psibase::KvMerkle;
using namespace psibase::snapshot;

namespace tester = psibase::tester;
namespace raw    = psibase::tester::raw;

bool read_u32(std::uint32_t& result, auto& stream)
{
   if (!stream.read(reinterpret_cast<char*>(&result), sizeof(result)))
      return false;
   return true;
}

std::uint32_t read_u32(auto& stream)
{
   std::uint32_t result;
   if (!read_u32(result, stream))
      psibase::check(false, "read");
   return result;
}

void read_header(const SnapshotHeader& header, auto& stream)
{
   psibase::check(read_u32(stream) == header.magic, "Not a snapshot file");
   psibase::check(read_u32(stream) == header.version, "Unexpected snapshot version");
}

void read_footer_row(SnapshotFooter& footer, std::span<const char> key, std::span<const char> value)
{
   if (key.size() == 3 && key[0] == 0 && key[1] == StateChecksum::table && key[2] == 0)
   {
      // (exactly its packing: L3 of doc/consensus/header-v2.md)
      footer.hash = psibase::exactPssz<StateChecksum>(value);
   }
   else if (key.size() >= 3 && key[0] == 0 && key[1] == StateSignature::table && key[2] == 0)
   {
      footer.signatures.push_back(psibase::exactPssz<StateSignature>(value));
   }
}

enum class ProducerGroup
{
   current      = 0,
   next         = 1,
   not_producer = -1,
};

bool isProducer(const psibase::Consensus& consensus, const StateSignature& sig)
{
   auto& producers = std::visit([](auto& c) -> auto& { return c.producers; }, consensus.data);
   return std::ranges::find_if(producers, [&](const auto& prod)
                               { return prod.name == sig.account && prod.auth == sig.claim; }) !=
          producers.end();
}

ProducerGroup findProducer(const psibase::JointConsensus& consensus, const StateSignature& sig)
{
   if (isProducer(consensus.current, sig))
      return ProducerGroup::current;
   else if (consensus.next && isProducer(consensus.next->consensus, sig))
      return ProducerGroup::next;
   else
      return ProducerGroup::not_producer;
}

std::string keyId(const psibase::Claim& claim)
{
   if (psibase::verifiedKeyType(claim.service))
   {
      auto fingerprint = keyFingerprint(SystemService::AuthSig::SubjectPublicKeyInfo{
          .data = {claim.rawData.begin(), claim.rawData.end()}});
      return psio::to_hex(fingerprint.data(), fingerprint.data() + 32, {':'});
   }
   else
      return psio::to_ijson(claim);
}

std::size_t weakThreshold(const psibase::Consensus& consensus)
{
   return psibase::snapshot::signatureThreshold(consensus);
}

bool compareProducers(const psibase::Producer& lhs, const psibase::Producer& rhs)
{
   return std::tie(lhs.name, lhs.auth.service, lhs.auth.rawData) <
          std::tie(rhs.name, rhs.auth.service, rhs.auth.rawData);
};

// A block of the log: the row is the stored form
// (doc/consensus/block-sections.md, section 11)
// (`chain`: a TestChain or the handle of one)
std::optional<psibase::Block> getBlock(auto& chain, BlockNum num)
{
   auto row = chain.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
   if (!row)
      return std::nullopt;
   return psibase::fromStored(*row);
}

// `fileData`: the keys of the rows of the data of blocks (database 65)
// that this load took from the file (not those the directory had).
int verifyHeaders(psibase::TestChain&                chain,
                  psibase::LightValidator&           validator,
                  const std::vector<BlockNum>&       blocks,
                  const psibase::StatusRow&          status,
                  const std::set<std::vector<char>>& fileData)
{
   psibase::check(!!status.head, "Missing head");
   auto maxNum = status.head->header.blockNum;
   // The rows of block data the file gave that are kept: those whose
   // data passed the check of the end of a change (the row of an end,
   // which `push` verifies; the row of a block of a change that is
   // pending when it is pushed, or at the snapshot's block). The others
   // are dropped below: nothing of a file is stored unverified. A node
   // that joins inside a change needs the second kind (the block it
   // makes next carries the data of the snapshot's block). The twin of
   // verify_headers in rust/node/psinode/src/load_snapshot.rs
   // (gofractally/psibase#2503).
   std::set<std::vector<char>> kept;
   auto                        keyOf = [](const psibase::Checksum256& id)
   {
      const auto key = psio::to_key(psibase::blockDataKey(id));
      return std::vector<char>{key.begin(), key.end()};
   };
   for (BlockNum num : blocks)
   {
      // Skip blocks that are already known
      if (num <= validator.current.blockNum)
         continue;
      // Only process consensus changes up to but not including head.
      if (num >= maxNum)
         break;
      auto block = getBlock(chain, num);
      if (!block)
      {
         std::cerr << "Missing block " << num << std::endl;
         return 1;
      }
      psibase::BlockInfo info{block->header};
      auto               sig = chain.kvGet<std::vector<char>>(DbId::blockProof, num);
      if (!sig)
         sig.emplace();
      std::optional<std::vector<char>> auxConsensusData;
      const auto                       ownKey = keyOf(info.blockId);
      bool                             own    = false;
      const bool bft = std::holds_alternative<psibase::BftConsensus>(validator.state.current.data);
      if (auto aux = chain.kvGet<psibase::BlockDataRow>(psibase::BlockDataRow::db,
                                                        psibase::blockDataKey(info.blockId)))
      {
         auxConsensusData = std::move(aux->auxConsensusData);
         own              = true;
      }
      else
      {
         auto key  = psio::to_key(std::tuple{psibase::blockDataPrefix(), info.header.commitNum});
         auto size = raw::kvGreaterEqual(chain.nativeHandle(), psibase::BlockDataRow::db,
                                         key.data(), key.size(), key.size());
         if (size != -1)
         {
            auto aux         = psibase::getResult(size);
            auxConsensusData = psio::from_pssz<psibase::BlockDataRow>(aux).auxConsensusData;
         }
      }
      const psibase::SignedBlock signedBlock{std::move(*block), std::move(*sig),
                                             std::move(auxConsensusData)};
      if (auto consensusChange = validator.push(signedBlock))
      {
         psibase::ChainHandle{chain.nativeHandle()}.kvPut(psibase::ConsensusChangeRow::db,
                                                          consensusChange->key(), *consensusChange);
         // (the end of a change: its own row, if that is what was
         // verified)
         if (own && bft)
            kept.insert(ownKey);
      }
      else if (own && validator.dataHolds(signedBlock))
      {
         kept.insert(ownKey);
      }
   }
   // The snapshot's block, inside a change that is pending: its header is
   // the state's, and its data is held to the same check.
   if (validator.state.next && maxNum > validator.current.blockNum)
   {
      const auto& head   = *status.head;
      const auto  ownKey = keyOf(head.blockId);
      if (fileData.contains(ownKey))
      {
         auto row    = chain.kvGet<psibase::BlockDataRow>(psibase::BlockDataRow::db,
                                                          psibase::blockDataKey(head.blockId));
         bool pushed = false;
         if (std::ranges::none_of(validator.pendingBlocks, [&](const auto& pending)
                                  { return pending.blockId == head.blockId; }))
         {
            validator.pendingBlocks.push_back({head.header.blockNum, head.blockId});
            pushed = true;
         }
         std::optional<std::vector<char>> aux;
         if (row)
            aux = std::move(row->auxConsensusData);
         if (validator.dataHolds(
                 psibase::SignedBlock{psibase::Block{head.header}, {}, std::move(aux)}))
            kept.insert(ownKey);
         if (pushed)
            validator.pendingBlocks.pop_back();
      }
   }
   for (const auto& key : fileData)
   {
      if (!kept.contains(key))
         raw::kvRemove(chain.nativeHandle(), DbId::nativeSubjective, key.data(), key.size());
   }
   return 0;
}

// The blocks the file gives are a chain wherever they are neighbours:
// each builds on the block before it if the log has that block (one the
// file gave or one the directory had), and a block at the number of the
// state's head, or just before it, is that block or the one it builds on.
// Blocks that are not neighbours cannot be held to one another: a header
// names only the block before it (gofractally/psibase#2502). The twin of
// verify_links in rust/node/psinode/src/load_snapshot.rs.
//
// What is said of a header without the root of the deployment tree, of a
// block the file gives and of the state's head alike
constexpr std::string_view noDeploymentRoot = "the header has no deploymentRoot";

int verifyLinks(psibase::ChainHandle         chain,
                const std::vector<BlockNum>& blocks,
                const psibase::StatusRow&    status)
{
   static constexpr std::string_view doesNotLink =
       "a header of the snapshot does not link to the block after it: block ";
   for (BlockNum num : blocks)
   {
      auto block = getBlock(chain, num);
      if (!block)
      {
         std::cerr << "Missing block " << num << std::endl;
         return 1;
      }
      psibase::BlockInfo info{block->header};
      // Every header has the root of the deployment tree
      // (doc/consensus/deployment-directory.md, section 2)
      if (!info.header.deploymentRoot)
      {
         std::cerr << noDeploymentRoot << std::endl;
         return 1;
      }
      if (num > 0)
      {
         if (auto before = getBlock(chain, num - 1))
         {
            if (psibase::BlockInfo{before->header}.blockId != info.header.previous)
            {
               std::cerr << doesNotLink << (num - 1) << std::endl;
               return 1;
            }
         }
      }
      if (status.head)
      {
         const auto& head   = *status.head;
         bool        linked = true;
         if (num == head.header.blockNum)
            linked = info.blockId == head.blockId;
         else if (num + 1 == head.header.blockNum && num + 1 != 0)
            linked = info.blockId == head.header.previous;
         if (!linked)
         {
            std::cerr << doesNotLink << num << std::endl;
            return 1;
         }
      }
   }
   return 0;
}

BlockNum getBlockNum(const psibase::Checksum256& id)
{
   BlockNum result;
   auto     src  = id.data();
   auto     dest = reinterpret_cast<char*>(&result + 1);
   while (dest != reinterpret_cast<char*>(&result))
   {
      *--dest = *src++;
   }
   return result;
}

int verifyChainId(psibase::ChainHandle         chain,
                  const std::vector<BlockNum>& blocks,
                  const psibase::StatusRow&    status)
{
   if (blocks.empty())
   {
      // special case: the head block counts
      if (status.chainId == status.head->blockId)
      {
         return 0;
      }
      else
      {
         std::cerr << "Snapshot cannot be loaded in a new database" << std::endl;
         return 1;
      }
   }

   auto block = getBlock(chain, blocks.front());
   if (!block)
   {
      std::cerr << "Missing block " << blocks.front() << std::endl;
      return 1;
   }
   psibase::BlockInfo info{block->header};
   if (info.blockId != status.chainId)
   {
      if (getBlockNum(status.chainId) < info.header.blockNum)
      {
         std::cerr << "Snapshot cannot be loaded in a new database" << std::endl;
      }
      else
      {
         std::cerr << "Snapshot chainId is inconsistent with block log" << std::endl;
      }
      return 1;
   }
   return 0;
}

int verifySignatures(std::uint32_t                  authServices,
                     const SnapshotFooter&          footer,
                     const psibase::JointConsensus& consensus)
{
   int                            result = 0;
   StateSignatureInfo             info{*footer.hash};
   std::span<const char>          preimage{info};
   auto                           hash = psibase::sha256(preimage.data(), preimage.size());
   std::vector<psibase::Producer> producerSignatures;
   for (const auto& sig : footer.signatures)
   {
      // What the signature fails with, if it does. A claim that names no
      // service has exactly the empty proof (L4 of
      // doc/consensus/header-v2.md): a producer without a key signs a
      // state as it signs a block, and there is no service to ask.
      std::optional<std::string> error;
      if (sig.claim.service == psibase::AccountNumber{})
      {
         if (!sig.rawData.empty())
            error = std::string{psibase::noServiceProof};
      }
      else
      {
         psibase::VerifyArgs args{hash, sig.claim, sig.rawData};
         psibase::Action     act{.service = sig.claim.service,
                                 .method  = psibase::MethodNumber{"verifySys"},
                                 .rawData = psio::to_pssz(args)};
         auto trace = tester::runAction(authServices, psibase::RunMode::verify, false, act);
         if (trace.error && !trace.error->empty())
            error = *trace.error;
      }
      if (!error)
      {
         if (isProducer(consensus.current, sig))
         {
            producerSignatures.push_back({sig.account, sig.claim});
         }
         else
         {
            std::cerr << "Good signature from unverified key " << keyId(sig.claim) << std::endl;
         }
      }
      else
      {
         std::cerr << "Signature verification failed: " << *error << std::endl;
         result = 1;
      }
   }
   if (!producerSignatures.empty())
   {
      std::ranges::sort(producerSignatures, compareProducers);
      producerSignatures.erase(std::ranges::unique(producerSignatures).begin(),
                               producerSignatures.end());
      if (producerSignatures.size() >= weakThreshold(consensus.current))
      {
         std::cerr << "Verified signature" << std::endl;
      }
      else
      {
         for (const auto& prod : producerSignatures)
         {
            std::cerr << "Good signature from " << prod.name.str() << std::endl;
         }
         std::cerr << "Not enough block producer signatures on snapshot" << std::endl;
         return 1;
      }
   }
   else
   {
      std::cerr << "Snapshot is not signed by the block producers" << std::endl;
      return 1;
   }
   return result;
}

// The id of the block the log holds at this key
psibase::Checksum256 loggedBlockId(std::uint32_t chain, std::span<const char> key)
{
   auto size = raw::kvGet(chain, DbId::blockLog, key.data(), key.size());
   psibase::check(size != -1, "blockLog: the block is not there");
   auto row = psibase::getResult(size);
   return psibase::BlockInfo{psibase::storedHeader(row)}.blockId;
}

// `fileData`: the keys of the rows of the data of blocks that are taken
// from the file (those the directory has none under).
int read(std::uint32_t                chain,
         auto&                        stream,
         SnapshotFooter&              footer,
         StateChecksum&               hash,
         std::vector<BlockNum>&       blocks,
         std::set<std::vector<char>>& fileData)
{
   std::uint32_t  db;
   KvMerkle::Item item;
   std::uint32_t  current_db = 0;
   KvMerkle       merkle;
   // The rows of the node's own database (65) a file may bring: the data
   // of the blocks the log holds, once the file's rows of the block log
   // are handled, at the numbers the file names: their ids. (The
   // databases come in rising numbers, so the block log is whole when the
   // first row of 65 is read.)
   std::set<psibase::Checksum256> loggedBlocks;
   // The events databases of index threads 1 to 3 (17, 18, 19): the roots
   // of the rows the file has, and whether it has any
   // (rust/node/psinode-native/INDEX-THREADS.md, "Snapshots and the signed
   // state checksum")
   constexpr std::uint32_t firstEvents = static_cast<std::uint32_t>(DbId::events1);
   KvMerkle                events[3];
   bool                    anyEvents = false;
   while (read_u32(db, stream))
   {
      switch (db)
      {
         case static_cast<std::uint32_t>(DbId::service):
         case static_cast<std::uint32_t>(DbId::native):
         case static_cast<std::uint32_t>(DbId::blockLog):
         case static_cast<std::uint32_t>(DbId::blockProof):
         case static_cast<std::uint32_t>(DbId::events1):
         case static_cast<std::uint32_t>(DbId::events2):
         case static_cast<std::uint32_t>(DbId::events3):
         case static_cast<std::uint32_t>(DbId::nativeSubjective):
         case SnapshotFooter::id:
            break;
         default:
            std::cerr << "Unexpected database id: " + std::to_string(db) << std::endl;
            return 1;
      }

      if (db != current_db)
      {
         if (db < current_db)
         {
            std::cerr << "Databases are in the wrong order" << std::endl;
            return 1;
         }
         if (current_db == static_cast<std::uint32_t>(DbId::service))
         {
            hash.serviceRoot = std::move(merkle).root();
         }
         else if (current_db == static_cast<std::uint32_t>(DbId::native))
         {
            hash.nativeRoot = std::move(merkle).root();
         }
         current_db = db;
      }

      item.fromStream(stream);
      auto key   = item.key();
      auto value = item.value();
      if (db == SnapshotFooter::id)
         read_footer_row(footer, key, value);
      else if (db == static_cast<std::uint32_t>(DbId::blockLog))
      {
         std::uint32_t num = 0;
         psibase::check(key.size() == 4, "wrong key size in blockLog");
         for (auto ch : key)
         {
            num = (num << 8) | static_cast<std::uint8_t>(ch);
         }
         blocks.push_back(num);
         // Only insert entries in the block log if they are missing.
         if (raw::kvGet(chain, static_cast<DbId>(db), key.data(), key.size()) == -1)
         {
            // The file has the PSSZ of the block; the log has its stored
            // form.
            psibase::check(psio::validate_pssz<psibase::Block>(value).ok(),
                           "blockLog: not a block");
            // ... and exactly the packing of the block it holds (L3 of
            // doc/consensus/header-v2.md): the row written is made of
            // the block read
            psibase::check(psibase::isExactPssz<psibase::Block>(value),
                           "blockLog: its bytes are not exactly the packing of what they hold");
            auto block = psio::from_pssz<psibase::Block>(psio::trusted{value});
            psibase::check(block.header.blockNum == num, "wrong key in blockLog");
            auto row = psibase::toStored(block);
            raw::kvPut(chain, static_cast<DbId>(db), key.data(), key.size(), row.data(),
                       row.size());
         }
         // The block that counts is the one the log now holds there: the
         // directory's own, if it had one.
         loggedBlocks.insert(loggedBlockId(chain, key));
      }
      else if (db == static_cast<std::uint32_t>(DbId::blockProof))
      {
         // Only insert entries in the block log if they are missing.
         if (raw::kvGet(chain, static_cast<DbId>(db), key.data(), key.size()) == -1)
         {
            raw::kvPut(chain, static_cast<DbId>(db), key.data(), key.size(), value.data(),
                       value.size());
         }
      }
      else if (db == static_cast<std::uint32_t>(DbId::nativeSubjective))
      {
         // The node's own database is under no signature and no checksum.
         // It also holds the code of the node's local services, what the
         // node is to run, and its settings: a file that could put a row
         // there could give the node a program. So a file brings one kind
         // of row and no other: the data of a block (BlockDataRow), under
         // the key of a block the log holds at a number the file names,
         // with a value that is exactly the packing of a row of that
         // block's id. Any other row refuses the whole file. What such a
         // row carries (what was committed of a block of a change of
         // consensus) is read by verifyHeaders alone, through the checks
         // the light validator has for it; a row those refuse refuses the
         // file too. (The rule: psibase/SnapshotOwnRows.hpp.)
         if (!isBlockDataOf(loggedBlocks, key, value))
         {
            std::cerr << notBlockData << psio::to_hex(key.begin(), key.end()) << std::endl;
            return 1;
         }
         // A row the directory has under the key is the node's own and is
         // kept: the file's is checked all the same, above.
         if (raw::kvGet(chain, static_cast<DbId>(db), key.data(), key.size()) == -1)
         {
            raw::kvPut(chain, static_cast<DbId>(db), key.data(), key.size(), value.data(),
                       value.size());
            fileData.insert(std::vector<char>{key.begin(), key.end()});
         }
      }
      else if (db >= firstEvents && db < firstEvents + 3)
      {
         // A row of an index thread's database. Only an index service
         // writes there in a block, so the tester's kvPut refuses it: a
         // state that comes from a file has its rows through putEventsRow.
         events[db - firstEvents].push(item);
         anyEvents = true;
         raw::putEventsRow(chain, static_cast<DbId>(db), key.data(), key.size(), value.data(),
                           value.size());
      }
      else
      {
         merkle.push(item);
         raw::kvPut(chain, static_cast<DbId>(db), key.data(), key.size(), value.data(),
                    value.size());
      }
   }
   // The checksum has the three roots when the file has a row of any of
   // the three, and only then; the root of a database without a row is 32
   // zero bytes.
   if (anyEvents)
      hash.eventsRoots = EventsRoots{.events1 = std::move(events[0]).root(),
                                     .events2 = std::move(events[1]).root(),
                                     .events3 = std::move(events[2]).root()};
   else
      hash.eventsRoots.reset();
   return 0;
}

int verifyHeader(const psibase::BlockHeader& header)
{
   if (header.commitNum > header.blockNum)
      return 1;
   return 0;
}

std::vector<psibase::BlockHeaderAuthAccount> getAuthServices(std::uint32_t chain)
{
   std::vector<psibase::BlockHeaderAuthAccount> result;

   auto key   = psio::encode(psio::key{}, psibase::codePrefix());
   auto value = std::vector<char>();
   auto match = key.size();
   while (true)
   {
      // load row
      std::uint32_t size = raw::kvGreaterEqual(chain, DbId::native, key.data(), key.size(), match);
      if (size == 0xffffffffu)
         break;
      value.resize(size);
      raw::getResult(value.data(), value.size(), 0);
      key.resize(raw::getKey(nullptr, 0));
      raw::getKey(key.data(), key.size());
      auto row = psio::from_pssz<psibase::CodeRow>(value);

      if (row.flags & psibase::CodeRow::isVerify)
      {
         result.push_back({.codeNum   = row.codeNum,
                           .codeHash  = row.codeHash,
                           .vmType    = row.vmType,
                           .vmVersion = row.vmVersion});
      }

      // increment key
      key.push_back(0);
   }
   return result;
}

// The deployment tree of the state against the state's head
// (doc/consensus/deployment-directory.md): the head's header has the root,
// and the root row of the tree (native table 33, key 00 21 00) names it. A
// state with no root row has the tree of no leaf, whose root is the hash
// of the one byte 42. Only the root row is read: the rows under it came
// with the state the file's signers signed. The twin of
// check_deployment_head in rust/node/psinode-native/src/fork_db.rs, in
// its plain words: a file is somebody else's, so this is a refusal of the
// file and never the failure of a store.
void verifyDeploymentHead(std::uint32_t chain, const psibase::BlockInfo& head)
{
   psibase::check(!!head.header.deploymentRoot, noDeploymentRoot);
   const auto&         expected   = *head.header.deploymentRoot;
   static const char   noLeaf[]   = {0x42};
   const auto          noLeafRoot = psibase::sha256(noLeaf, sizeof(noLeaf));
   static const char   key[]      = {0, static_cast<char>(psibase::deploymentTable), 0};
   bool                named      = false;
   const std::uint32_t size       = raw::kvGet(chain, DbId::native, key, sizeof(key));
   if (size == 0xffffffffu)
   {
      named = expected == noLeafRoot;
   }
   else
   {
      // The root's link: the bits every account under it starts with (8
      // bytes, the high byte first), how many of them there are, and the
      // hash of what is under it
      std::vector<char> row(size);
      raw::getResult(row.data(), row.size(), 0);
      psibase::check(row.size() == 41, "invalid deployment link length");
      std::uint64_t prefix = 0;
      for (std::size_t i = 0; i < 8; ++i)
         prefix = (prefix << 8) | static_cast<unsigned char>(row[i]);
      const auto          len  = static_cast<std::uint8_t>(row[8]);
      const std::uint64_t kept = len == 0    ? 0
                                 : len >= 64 ? prefix
                                             : prefix & (~std::uint64_t{0} << (64 - len));
      psibase::check(len <= 64 && prefix == kept, "invalid deployment prefix");
      // (bytes against bytes: a row's are `char`, a hash's are not)
      named = expected != noLeafRoot &&
              std::memcmp(expected.data(), row.data() + 9, expected.size()) == 0;
   }
   psibase::check(named, "deployment directory disagrees with head commitment");
}

int verifyState(std::uint32_t chain, const psibase::StatusRow& status)
{
   psibase::check(!!status.head, "Head block missing");
   psibase::check(psibase::BlockInfo(status.head->header).blockId == status.head->blockId,
                  "Head block id does not match header");
   psibase::check(sha256(status.consensus) == status.head->header.consensusState,
                  "Consensus state does not match block header");
   verifyDeploymentHead(chain, *status.head);

   auto authServices = getAuthServices(chain);
   if (status.consensus.next)
   {
      psibase::check(authServices == status.consensus.next->consensus.services,
                     "Auth services in chain state do not match block header");
   }
   else
   {
      psibase::check(authServices == status.consensus.current.services,
                     "Auth services in chain state do not match block header");
   }
   return 0;
}

void writeSnapshotRow(psibase::ChainHandle      chain,
                      const psibase::StatusRow& status,
                      const SnapshotFooter&     footer)
{
   psibase::SnapshotRow row{
       .id    = status.head->blockId,
       .state = psibase::SnapshotStateItem{.state = *footer.hash, .signatures = footer.signatures}};
   chain.kvPut(psibase::SnapshotRow::db, row.key(), row);
}

void writeLogTruncateRow(psibase::ChainHandle         chain,
                         const psibase::StatusRow&    status,
                         const std::vector<BlockNum>& blocks)
{
   BlockNum start = status.head->header.blockNum;
   for (auto num : blocks | std::views::reverse)
   {
      if (num == start - 1)
         start = num;
      else if (num < start - 1)
         break;
   }
   psibase::LogTruncateRow row{start};
   chain.kvPut(psibase::LogTruncateRow::db, row.key(), row);
}

void clearDb(std::uint32_t chain, DbId db)
{
   std::vector<char> key;
   while (true)
   {
      std::uint32_t value_size = raw::kvGreaterEqual(chain, db, key.data(), key.size(), 0);
      if (value_size == 0xffffffffu)
         return;
      std::uint32_t key_size = raw::getKey(nullptr, 0);
      key.resize(key_size);
      raw::getKey(key.data(), key_size);
      raw::kvRemove(chain, db, key.data(), key.size());
   }
}

using input_stream = boost::iostreams::filtering_stream<boost::iostreams::input>;

bool setup_input(std::istream& is, input_stream& stream)
{
   switch (is.peek())
   {
      case '\0':
         break;
      case '\x1f':
         stream.push(boost::iostreams::gzip_decompressor());
         break;
      default:
         return false;
   }
   stream.push(is);
   return true;
}

int main(int argc, const char* const* argv)
{
   if (argc < 3)
   {
      std::cerr << "Usage: psibase load-snapshot DATABASE SNAPSHOT-FILE" << std::endl;
      return 2;
   }
   std::string_view   out_path = argv[1];
   auto               in_path  = argv[2];
   // A load that fails leaves nothing of its own in the place it was
   // given: the directory is removed if this call makes it, and from a
   // directory that is there, what this call adds to it. (A database that
   // is in it is as it was: nothing is made its head before the end.) The
   // tester does it when this program has ended.
   raw::removeOnFailure(out_path.data(), out_path.size());
   psibase::TestChain chain(out_path, O_CREAT | O_RDWR);
   auto               handle = chain.nativeHandle();
   auto          oldStatus   = chain.kvGet<psibase::StatusRow>(DbId::native, psibase::statusKey());
   std::ifstream file;
   std::istream* is;
   if (in_path == std::string_view{"-"})
   {
      is = &std::cin;
   }
   else
   {
      file.open(in_path, std::ios_base::binary);
      if (!file)
      {
         std::cerr << "Failed to open " << argv[2] << std::endl;
         return 1;
      }
      is = &file;
   }
   input_stream in;
   if (!setup_input(*is, in))
   {
      std::cerr << in_path << " is not a snapshot file" << std::endl;
      return 1;
   }
   read_header({}, in);
   psibase::LightValidator validator{psibase::ChainHandle{handle}, oldStatus};
   clearDb(handle, DbId::service);
   clearDb(handle, DbId::native);
   clearDb(handle, DbId::writeOnly);
   // (the events databases of index threads 1 to 3: the state has the rows
   // of the file and no other)
   raw::clearEvents(handle);
   SnapshotFooter        footer;
   StateChecksum         hash;
   std::vector<BlockNum> blocks;
   // (the rows of the data of blocks this load takes from the file)
   std::set<std::vector<char>> fileData;
   raw::checkoutSubjective(handle);
   if (int res = read(handle, in, footer, hash, blocks, fileData))
      return res;
   if (footer.hash)
   {
      if (!footer.hash->isCanonical())
      {
         std::cerr << "Snapshot checksum is not in its one form\n";
         return 1;
      }
      // The rows give the roots. What names the state delta of the head
      // is not in the rows: the footer's word for it is under the
      // signatures checked below (doc/consensus/state-deltas.md, section
      // 6a, rule 9).
      hash.headDelta = footer.hash->headDelta;
      if (*footer.hash != hash)
      {
         std::cerr << "Snapshot checksum failed\n";
         return 1;
      }
   }
   else
   {
      // Nothing in such a file names the state delta of its head.
      std::cerr << "Snapshot does not include a checksum\n";
      return 1;
   }
   auto newStatus = chain.kvGet<psibase::StatusRow>(DbId::native, psibase::statusKey());
   psibase::check(!!newStatus, "Missing status row");
   if (oldStatus)
   {
      if (oldStatus->chainId != newStatus->chainId)
      {
         std::cerr << "Snapshot is for a different chain" << std::endl;
         return 1;
      }
   }
   else
   {
      if (auto res = verifyChainId({handle}, blocks, *newStatus))
         return res;
   }
   if (int res = verifyLinks({handle}, blocks, *newStatus))
      return res;
   if (int res = verifyState(handle, *newStatus))
      return res;
   if (int res = verifyHeaders(chain, validator, blocks, *newStatus, fileData))
      return res;
   if (validator.state.current != newStatus->consensus.current)
   {
      std::cerr << "Verification of current producers failed" << std::endl;
      return 1;
   }
   if (!footer.signatures.empty())
   {
      if (int res = verifySignatures(validator.authServices.id, footer, newStatus->consensus))
         return res;
   }
   else
   {
      std::cerr << "Snapshot is not signed\n";
      return 1;
   }
   // The node holds the header of the next block to this, and names the
   // delta in the next block it produces: the reference is a part of the
   // head's entry (section 6a, rule 9).
   if (!footer.hash->headDelta)
   {
      std::cerr << "Snapshot does not name the state delta of its head\n";
      return 1;
   }
   if (newStatus->consensus.next)
      validator.writePrevAuthServices({handle});
   writeSnapshotRow({handle}, *newStatus, footer);
   writeLogTruncateRow({handle}, *newStatus, blocks);
   if (!raw::commitSubjective(handle))
   {
      std::cerr << "Failed to commit database changes" << std::endl;
      return 1;
   }
   // The state becomes the head, stored under the head's block id with
   // the reference of its delta.
   {
      auto reference = psio::to_pssz(*footer.hash->headDelta);
      raw::commitStateWithDelta(handle, reference.data(), reference.size());
   }
   std::cerr << "Snapshot successfully loaded\n"
             << "Chain: " << psio::to_hex(newStatus->chainId.begin(), newStatus->chainId.end())
             << "\nHead: "
             << psio::to_hex(newStatus->head->blockId.begin(), newStatus->head->blockId.end())
             << std::endl;
}
