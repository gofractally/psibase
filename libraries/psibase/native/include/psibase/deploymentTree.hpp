#pragma once

// The deployment tree: native table 33
// (doc/consensus/deployment-directory.md; the twin of
// rust/psibase/src/deployments.rs, the leaf, and of
// rust/node/psinode-native/src/deployments.rs, the tree).
//
// A binary radix tree over the 64 bits of the account number, with no node
// that has one child. An account has a leaf while it has a code row with a
// hash or a row of code entries (native table 34); only the forks that part
// two accounts and the leaves themselves have rows. A fork's row holds what
// names its two children, so changing a leaf never reads the subtrees
// beside its path. The rows are ordinary objective state: undo, forks,
// snapshots and state deltas see the same writes as the block whose header
// carries the root.
//
// A leaf is made of the node's own two rows and of nothing else: no table
// of any service is read here.

#include <psibase/AccountNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>

#include <array>
#include <cstdint>
#include <optional>
#include <set>
#include <span>
#include <stdexcept>
#include <string_view>
#include <utility>
#include <vector>

namespace psibase::deployment
{
   // What the checks of this file fail with: a header, a key, a row or a
   // tree that is not of its form. Whose fault that is depends on where it
   // was met: a block's header and a row of a state delta are the
   // sender's; at the end of a block and in a state of the node's own it
   // is this node's state (finish). Never an exception of the store.
   struct Refusal : std::runtime_error
   {
      using std::runtime_error::runtime_error;
   };

   // A header without the root of the tree
   inline constexpr std::string_view noDeploymentRoot = "the header has no deploymentRoot";

   // THE ONE RULE OF THE MEMBER `deploymentRoot`: every header of every
   // chain has it, the first block's too. No row of a chain's state and no
   // setting of a node turns it on or off: this reads the header and
   // nothing else. The root, or a Refusal with the text above. (Which root
   // a block must have is not asked here: the end of the block makes it,
   // and the block's id is of the header with it.) The twin of
   // deployment_root in rust/node/psinode-native/src/header_validation.rs.
   Checksum256 rootOf(const BlockHeader& header);

   // One account's leaf, as the node holds it and as the root in a block's
   // header is made of it (section 4).
   //
   // AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT, and has no leaf: the
   // numbers 0 to 255 (AccountNumber::base). ofRows gives such a number no
   // leaf whatever rows it is handed, and bytes under the leaf's key of one
   // are no leaf's row (ofRow).
   struct Leaf
   {
      std::uint64_t account = 0;
      // The hash of the entry of kind 1 (site_files::siteKind); zeros
      // where the account has none
      Checksum256 site = {};
      // The code row's hash; zeros where the account has no code row, or
      // one with no hash
      Checksum256 code = {};
      // The code row's vm type and vm version; zeros where `code` is
      std::array<std::uint8_t, 2> vm = {};
      // The entries of the other kinds (2 to 255), in rising order of kind
      std::vector<std::pair<std::uint8_t, Checksum256>> further;

      // The leaf of the account with this code row and this row of code
      // entries (each null where the account has none); none where the
      // account has no leaf: it has no code hash and no entry, or its
      // primary is 0. The row of code entries is one the check of its form
      // admits (codeEntriesRowRefusal).
      static std::optional<Leaf> ofRows(AccountNumber         account,
                                        const CodeRow*        code,
                                        const CodeEntriesRow* entries);
      // The leaf's row of table 33: the site hash, the code hash, the vm
      // type and version (66 bytes), then each further entry as its kind
      // and its hash (33 bytes each)
      std::vector<char> row() const;
      // The leaf's hash: of `40`, the account number least significant
      // byte first, and the row
      Checksum256 hash() const;
      // The leaf that `row` is under the key of `account`. Bytes that are
      // not the row of a leaf (the one form row() writes, under the key of
      // a number that is an account) are a Refusal with the reason.
      static Leaf ofRow(std::uint64_t account, std::span<const char> row);

      friend bool operator==(const Leaf&, const Leaf&) = default;
   };

   // The hash of a fork: of `41`, the bit (0 the least significant of the
   // account number), the left child's hash and the right child's
   Checksum256 forkHash(std::uint8_t bit, const Checksum256& left, const Checksum256& right);
   // The root of the tree with no leaf: the hash of the one byte `42`
   Checksum256 noLeafRoot();

   // The account whose leaf a write of the row under `key` can change: the
   // account of a code row or of a row of code entries. No other write is
   // a reason to make a leaf again.
   std::optional<std::uint64_t> candidate(DbId db, std::span<const char> key);

   // What the ends of blocks have done on this thread since it started:
   // running totals, each thread its own. Each figure is counted where the
   // thing is done, none is worked out from another; a block's end adds
   // its figures when it has ended, and one that stops adds nothing.
   struct Work
   {
      // Accounts whose leaf was made again from their rows
      std::uint64_t candidates = 0;
      // Reads of code rows and of rows of code entries: one of each for a
      // candidate
      std::uint64_t rowReads = 0;
      // Reads of rows of the tree: the root row and forks
      std::uint64_t treeReads = 0;
      // Rows of the tree put or removed
      std::uint64_t treeWrites = 0;

      friend bool operator==(const Work&, const Work&) = default;
   };
   // This thread's totals
   Work work();

   // What names a node of the tree: its prefix, its length in bits and its
   // hash. 41 bytes in a row: the prefix most significant byte first, the
   // length, the hash.
   struct Link
   {
      std::uint64_t prefix = 0;
      std::uint8_t  len    = 0;
      Checksum256   hash   = {};

      // The key of the node's row: `00 21 01`, the length, the prefix most
      // significant byte first
      std::array<char, 12> key() const;
      std::array<char, 41> pack() const;
      static Link          read(std::span<const char> bytes);
      // The fork whose children these two are: its length is the number of
      // highest bits their prefixes share, which is less than each child's
      // length, and the left prefix is the smaller
      static Link parent(const std::array<Link, 2>& children);

      friend bool operator==(const Link&, const Link&) = default;
   };

   // The rows of table 33 as the tree reads and writes them: of a state
   // (finish), or of a test's own memory
   struct Rows
   {
      virtual ~Rows()                                                          = default;
      virtual std::optional<std::vector<char>> read(std::span<const char> key) = 0;
      // (no value: the row is removed)
      virtual void write(std::span<const char> key, std::optional<std::span<const char>> value) = 0;
   };

   // The key of the root row: `00 21 00`
   std::span<const char> rootKey();

   struct Tree
   {
      // Reads the root row: one read
      explicit Tree(Rows& rows);

      // The root: the root node's hash, or the root of the tree with no
      // leaf
      Checksum256 root() const;
      // Makes the leaf of `account` this one (null: the account has no
      // leaf). A leaf that is as it was writes nothing: what names it
      // holds its hash, and neither its row nor a fork above it is put.
      // Otherwise the forks from the root to the leaf are read (at most
      // 64), and the leaf and each of them is put or removed (section
      // 6.3).
      void update(std::uint64_t account, const Leaf* leaf);
      // The root row: put with the link to the root node if the root is
      // not `old`, or removed where no leaf is left
      void finish(const Checksum256& old);

      Rows&               rows;
      std::optional<Link> rootLink;
      // Rows of the tree read and written through this value
      std::uint64_t reads  = 0;
      std::uint64_t writes = 0;

     private:
      std::array<Link, 2> fork(const Link& link);
      void put(std::span<const char> key, std::optional<std::span<const char>> value);
      Link putFork(const std::array<Link, 2>& children);
   };

   // The form of a row of table 33 that a state delta carries, by its key
   // and its bytes alone (section 7.2): the root row is a link; a fork's
   // row is two links whose parent is the fork's key; a leaf's row is the
   // one form a leaf writes. A removal (no value) is held to its key. What
   // is refused here (a Refusal) is the delta's, not this node's.
   void validate(std::span<const char> key, std::optional<std::span<const char>> value);

   // A state that is taken (a store that is opened, a snapshot, a state
   // made by deltas) holds the tree its head names: the root row names
   // `expected`, the root in the head's header, and a tree with no leaf
   // has no root row. The root row alone is read; the tree under it is
   // not walked. A Refusal: "deployment directory disagrees with head
   // commitment", or a root row that is no link.
   void checkRoot(Database& db, const Checksum256& expected);

   // A state that is taken as the state of `head` (a snapshot, a state
   // that is signed): the head's header has the root of the tree, the
   // head's id is that header's, and the root row of the state's tree
   // names that root. The root row is all that is compared. A Refusal,
   // which is laid to what came. The twin of check_deployment_head in
   // rust/node/psinode-native/src/fork_db.rs.
   void checkHead(Database& db, const BlockInfo& head);
   // checkHead of a state of this node's own store: what the store has
   // for a block it executed or took (section 7.4). Nobody else wrote
   // that state, so one that fails the check is damage to this node's own
   // state: a StoreFailure whose text begins `deployment tree: `
   // (section 8). The twin of check_own_deployment_head.
   void checkOwnHead(Database& db, const BlockInfo& head);

   // The end of a block (section 6). `accounts` are those whose code row
   // or row of code entries a transaction the block kept put or removed
   // (Database::takeDeploymentCandidates): the leaf of each is made again
   // from those two rows, in rising order of the numbers, the tree's rows
   // that change are put or removed, and the root is the one the block's
   // header carries. `previous` is the root in the header of the block
   // before; for a chain's first block, the root of the tree with no leaf.
   // A number whose primary is 0 is no account and is not looked at.
   //
   // WHAT IT COSTS IS BOUNDED BY THOSE ACCOUNTS. A block with none reads
   // nothing, writes nothing and has the root of the block before.
   // Otherwise: one read of the root row and at most one write of it; and
   // for each account two row reads, at most 64 reads of forks, one write
   // of its leaf's row and at most 64 writes of forks. work() counts it.
   //
   // THE END OF A BLOCK DOES NOT FAIL FROM WHAT A BLOCK HOLDS (section
   // 6.6). Whatever stops it (a row of the tree that does not decode, a
   // fork that is not there, a tree that is not the one the header before
   // names, a code row or a row of code entries that is not of its form)
   // is this node's own state, and says nothing of the block: it leaves
   // here as a StoreFailure (ExecutionContext.hpp) whose text begins
   // `deployment tree: `. An exception of the store itself goes on as it
   // is.
   Checksum256 finish(Database&                      db,
                      const Checksum256&             previous,
                      const std::set<std::uint64_t>& accounts);
}  // namespace psibase::deployment
