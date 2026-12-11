// The node's records for a light client (the Rust node's
// rust/node/psinode-native/LIGHT-RECORDS.md): the numbers, the names, the
// key and the bytes of a ProducerChangeRecord, as that file writes them out.

#include <psibase/ExecutionContext.hpp>
#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>
#include <psio/json.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_exception.hpp>

using namespace psibase;

namespace
{
   std::vector<char> bytes(std::initializer_list<unsigned> b)
   {
      std::vector<char> result;
      for (auto v : b)
         result.push_back(static_cast<char>(v));
      return result;
   }
}  // namespace

TEST_CASE("the node record databases: numbers and names")
{
   CHECK(static_cast<std::uint32_t>(DbId::blockProof) == 4);
   CHECK(static_cast<std::uint32_t>(DbId::blockConfirm) == 96);
   CHECK(static_cast<std::uint32_t>(DbId::producerChange) == 97);
   CHECK(static_cast<std::uint32_t>(DbId::firstBlock) == 98);
   // (doc/consensus/delta-set-attestation.md, rule L1)
   CHECK(static_cast<std::uint32_t>(DbId::deltaReveal) == 99);
   CHECK(static_cast<std::uint32_t>(DbId::endNodeRecords) == 100);
   CHECK(to_string(DbId::blockConfirm) == "blockConfirm");
   CHECK(to_string(DbId::producerChange) == "producerChange");
   CHECK(to_string(DbId::firstBlock) == "firstBlock");
   CHECK(to_string(DbId::deltaReveal) == "deltaReveal");
   CHECK(!isNodeRecord(DbId{95}));
   CHECK(isNodeRecord(DbId::blockConfirm));
   CHECK(isNodeRecord(DbId::firstBlock));
   CHECK(isNodeRecord(DbId::deltaReveal));
   CHECK(!isNodeRecord(DbId{100}));
   CHECK(!isNodeRecord(DbId::blockProof));
   CHECK(ProducerChangeRecord::db == DbId::producerChange);
}

TEST_CASE("the node record databases: a key is a block number, most significant byte first")
{
   auto key = [](BlockNum n)
   {
      auto k = psio::to_key(n);
      return std::vector<char>(k.begin(), k.end());
   };
   CHECK(key(2) == bytes({0x00, 0x00, 0x00, 0x02}));
   CHECK(key(16909060) == bytes({0x01, 0x02, 0x03, 0x04}));
}

TEST_CASE("ProducerChangeRecord: the bytes")
{
   ProducerChangeRecord record{
       .start        = 5,
       .commit       = 6,
       .end          = 7,
       .startHeader  = bytes({0x05, 0x05, 0x05}),
       .commitHeader = bytes({0x06, 0x06}),
       .endHeader    = bytes({0x07}),
       .proofKind    = ProducerChangeRecord::blockConfirm,
       .proof        = bytes({0xcc, 0xcc, 0xcc, 0xcc}),
   };
   auto expected = bytes({
       0x1d, 0x00, 0x00, 0x00,  // the fixed part is 29 bytes long
       0x05, 0x00, 0x00, 0x00,  // start
       0x06, 0x00, 0x00, 0x00,  // commit
       0x07, 0x00, 0x00, 0x00,  // end
       0x1d, 0x00, 0x00, 0x00,  // startHeader
       0x20, 0x00, 0x00, 0x00,  // commitHeader
       0x22, 0x00, 0x00, 0x00,  // endHeader
       0x01,                    // proofKind
       0x23, 0x00, 0x00, 0x00,  // proof
       0x05, 0x05, 0x05, 0x06, 0x06, 0x07, 0xcc, 0xcc, 0xcc, 0xcc,
   });
   CHECK(psio::to_pssz(record) == expected);
   CHECK(psio::from_pssz<ProducerChangeRecord>(expected) == record);
}

TEST_CASE("ProducerChangeRecord: the bytes with the finality part")
{
   ProducerChangeRecord record{
       .start        = 5,
       .commit       = 6,
       .end          = 7,
       .startHeader  = bytes({0x05, 0x05, 0x05}),
       .commitHeader = bytes({0x06, 0x06}),
       .endHeader    = bytes({0x07}),
       .proofKind    = ProducerChangeRecord::blockConfirm,
       .proof        = bytes({0xcc, 0xcc, 0xcc, 0xcc}),
       .finality     = ProducerChangeFinality{.blockNum = 9,
                                              .headers  = {bytes({0x08, 0x08}), bytes({0x09})},
                                              .confirm  = bytes({0xdd, 0xdd, 0xdd})},
   };
   auto expected = bytes({
       0x21, 0x00, 0x00, 0x00,  // the fixed part is 33 bytes long
       0x05, 0x00, 0x00, 0x00,  // start
       0x06, 0x00, 0x00, 0x00,  // commit
       0x07, 0x00, 0x00, 0x00,  // end
       0x21, 0x00, 0x00, 0x00,  // startHeader
       0x24, 0x00, 0x00, 0x00,  // commitHeader
       0x26, 0x00, 0x00, 0x00,  // endHeader
       0x01,                    // proofKind
       0x27, 0x00, 0x00, 0x00,  // proof
       0x2b, 0x00, 0x00, 0x00,  // finality
       0x05, 0x05, 0x05, 0x06, 0x06, 0x07, 0xcc, 0xcc, 0xcc, 0xcc,
       // ProducerChangeFinality
       0x0c, 0x00, 0x00, 0x00,  // its fixed part is 12 bytes long
       0x09, 0x00, 0x00, 0x00,  // blockNum
       0x0c, 0x00, 0x00, 0x00,  // headers
       0x17, 0x00, 0x00, 0x00,  // confirm
       0x08, 0x00, 0x00, 0x00,  // headers, entry 0
       0x0a, 0x00, 0x00, 0x00,  // entry 1
       0x08, 0x08, 0x09, 0xdd, 0xdd, 0xdd,
   });
   CHECK(psio::to_pssz(record) == expected);
   CHECK(psio::from_pssz<ProducerChangeRecord>(expected) == record);
}

// Who may read and write blockProof and the node's records: a service reads
// them outside blocks (the block log's rule) and no service writes them.
// The texts are what a query service is told; the Rust node gives the same
// (db_mode.rs, open_rules_in_order).
TEST_CASE("the node record databases: the access rule")
{
   using Catch::Matchers::Message;
   const char* nodeOnly = "database is written by the node only";
   const char* noRead   = "service may not read this db, or must use another intrinsic";
   for (DbId db : {DbId::blockProof, DbId::blockConfirm, DbId::producerChange, DbId::firstBlock,
                   DbId::deltaReveal})
   {
      INFO(to_string(db));
      for (DbMode mode : {DbMode::rpc(), DbMode::callback()})
         CHECK_NOTHROW(checkDbAccess(mode, db, true, false));
      for (DbMode mode : {DbMode::transaction(), DbMode::speculative(), DbMode::verify()})
         CHECK_THROWS_MATCHES(checkDbAccess(mode, db, true, false), std::exception,
                              Message(noRead));
      for (DbMode mode : {DbMode::transaction(), DbMode::speculative(), DbMode::verify(),
                          DbMode::callback(), DbMode::rpc()})
      {
         CHECK_THROWS_MATCHES(checkDbAccess(mode, db, false, true), std::exception,
                              Message(nodeOnly));
         CHECK_THROWS_MATCHES(checkDbAccess(mode, db, true, true), std::exception,
                              Message(nodeOnly));
      }
   }
   // the numbers beside them are no database
   for (std::uint32_t db : {95u, 100u})
      CHECK_THROWS_MATCHES(checkDbAccess(DbMode::rpc(), DbId{db}, true, false), std::exception,
                           Message(noRead));
   // the block log is read where they are
   CHECK_NOTHROW(checkDbAccess(DbMode::rpc(), DbId::blockLog, true, false));
   CHECK_THROWS(checkDbAccess(DbMode::transaction(), DbId::blockLog, true, false));
}
