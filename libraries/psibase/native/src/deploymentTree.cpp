#include <psibase/deploymentTree.hpp>

#include <psibase/ExecutionContext.hpp>
#include <psibase/crypto.hpp>
#include <psibase/siteFiles.hpp>

#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <algorithm>
#include <bit>
#include <cstring>
#include <stdexcept>
#include <string>

namespace psibase::deployment
{
   namespace
   {
      // `00 21 00` and `00 21 01`: the table in two bytes, most significant
      // first, then the root row's byte or the nodes'
      constexpr char rootRow[3] = {0, static_cast<char>(deploymentTable), 0};
      constexpr char nodeRow[3] = {0, static_cast<char>(deploymentTable), 1};
      static_assert(deploymentTable < 128);

      constexpr Checksum256 zeros = {};

      // A row, a key or a tree that is not of its form. In a state delta
      // it is the delta's (validate); at the end of a block and in a state
      // of the node's own it is the node's (finish).
      void require(bool held, std::string_view text)
      {
         if (!held) [[unlikely]]
            throw Refusal(std::string(text));
      }

      Checksum256 hashOf(const std::vector<char>& bytes)
      {
         return sha256(bytes.data(), bytes.size());
      }

      // The number of highest bits two numbers share: 64 for one number
      std::uint8_t common(std::uint64_t a, std::uint64_t b)
      {
         return static_cast<std::uint8_t>(std::countl_zero(a ^ b));
      }
      // The `len` highest bits of a number, the bits below them zero
      std::uint64_t mask(std::uint64_t a, std::uint8_t len)
      {
         return len == 0 ? 0 : a & (~std::uint64_t{0} << (64 - len));
      }
      // The side of a fork of length `len` an account is on: its next bit
      unsigned side(std::uint64_t a, std::uint8_t len)
      {
         return static_cast<unsigned>((a >> (63 - len)) & 1);
      }

      std::uint64_t bigEndian(std::span<const char> bytes)
      {
         std::uint64_t value = 0;
         for (char byte : bytes.first(8))
            value = value << 8 | static_cast<unsigned char>(byte);
         return value;
      }
      void putBigEndian(std::uint64_t value, char* out)
      {
         for (int i = 0; i < 8; ++i)
            out[i] = static_cast<char>(value >> (56 - 8 * i));
      }

      std::array<Link, 2> children(std::span<const char> bytes)
      {
         require(bytes.size() == 82, "invalid deployment branch length");
         return {Link::read(bytes.first(41)), Link::read(bytes.subspan(41))};
      }

      bool isAccount(std::uint64_t account)
      {
         return AccountNumber{account}.base().value != 0;
      }

      thread_local Work totals;

      // The rows of a state: the `native` database of a Database
      struct StateRows : Rows
      {
         explicit StateRows(Database& db) : db(db) {}
         std::optional<std::vector<char>> read(std::span<const char> key) override
         {
            auto row = db.kvGetRaw(DbId::native, key);
            if (!row)
               return std::nullopt;
            return std::vector<char>(row->begin(), row->end());
         }
         void write(std::span<const char> key, std::optional<std::span<const char>> value) override
         {
            if (value)
               db.kvPutRaw(DbId::native, key, *value);
            else
               db.kvRemoveRaw(DbId::native, key);
         }
         Database& db;
      };

      // The leaf the rows of a state give an account: of its code row and
      // its row of code entries, two reads of the `native` database, each
      // counted in `reads` where it is made. Each row was held to its form
      // where a block wrote it (a service's put, the first block) and
      // where a state delta brought it. A snapshot's rows are NOT held to
      // their form one by one: the hash of the whole state, which the
      // producers signed, stands for them. So a row here that is not of
      // its form is damage to this node's state, or came in a snapshot the
      // producers signed: either way it is not something the block did.
      std::optional<Leaf> leafOfRows(Database& db, std::uint64_t account, std::uint64_t& reads)
      {
         const AccountNumber id{account};
         auto read = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
         {
            ++reads;
            auto row = db.kvGetRaw(DbId::native, key);
            if (!row)
               return std::nullopt;
            return std::vector<char>(row->begin(), row->end());
         };
         std::optional<CodeRow> code;
         if (auto bytes = read(psio::encode(psio::key{}, codeKey(id))))
         {
            require(psio::validate_pssz<CodeRow>(std::span<const char>{*bytes}).ok(),
                    "the code row of account " + id.str() + " does not decode");
            code = psio::from_pssz<CodeRow>(std::span<const char>{*bytes});
         }
         std::optional<CodeEntriesRow> entries;
         const auto                    key = psio::encode(psio::key{}, codeEntriesKey(id));
         if (auto bytes = read(key))
         {
            if (auto refusal = codeEntriesRowRefusal(key, *bytes))
               throw Refusal("the row of code entries of account " + id.str() + ": " +
                             std::string(to_string(*refusal)));
            entries = psio::from_pssz<CodeEntriesRow>(std::span<const char>{*bytes});
         }
         return Leaf::ofRows(id, code ? &*code : nullptr, entries ? &*entries : nullptr);
      }

      Checksum256 apply(Database&                      db,
                        const Checksum256&             previous,
                        const std::set<std::uint64_t>& accounts)
      {
         StateRows rows{db};
         Tree      tree{rows};
         require(tree.root() == previous, "the root row is not the root of the header before");
         std::uint64_t candidates = 0;
         std::uint64_t rowReads   = 0;
         // An account whose primary is 0 is no account and has no leaf.
         // Such a number is not looked at: its rows are not read. The
         // write checks refuse a code row and a row of code entries of
         // one, so on a state that blocks and state deltas made, what
         // notes one here is the removal of a row that is not there. (A
         // snapshot's rows are held only by the signed hash of the whole
         // state.)
         for (std::uint64_t account : accounts)
         {
            if (!isAccount(account))
               continue;
            ++candidates;
            const auto leaf = leafOfRows(db, account, rowReads);
            tree.update(account, leaf ? &*leaf : nullptr);
         }
         tree.finish(previous);
         totals.candidates += candidates;
         totals.rowReads += rowReads;
         totals.treeReads += tree.reads;
         totals.treeWrites += tree.writes;
         return tree.root();
      }
   }  // namespace

   Checksum256 rootOf(const BlockHeader& header)
   {
      require(header.deploymentRoot.has_value(), noDeploymentRoot);
      return *header.deploymentRoot;
   }

   std::optional<Leaf> Leaf::ofRows(AccountNumber         account,
                                    const CodeRow*        code,
                                    const CodeEntriesRow* entries)
   {
      if (account.base().value == 0)
         return std::nullopt;
      Leaf leaf{.account = account.value};
      if (code && code->codeHash != zeros)
      {
         leaf.code = code->codeHash;
         leaf.vm   = {code->vmType, code->vmVersion};
      }
      if (entries)
      {
         for (const auto& entry : entries->entries)
         {
            if (entry.kind == site_files::siteKind)
               leaf.site = entry.hash;
            else
               leaf.further.emplace_back(entry.kind, entry.hash);
         }
      }
      // Nothing is in it: such an account has no leaf
      if (leaf.site == zeros && leaf.code == zeros && leaf.further.empty())
         return std::nullopt;
      return leaf;
   }

   std::vector<char> Leaf::row() const
   {
      std::vector<char> row;
      row.reserve(66 + 33 * further.size());
      row.insert(row.end(), site.begin(), site.end());
      row.insert(row.end(), code.begin(), code.end());
      row.insert(row.end(), vm.begin(), vm.end());
      for (const auto& [kind, hash] : further)
      {
         row.push_back(static_cast<char>(kind));
         row.insert(row.end(), hash.begin(), hash.end());
      }
      return row;
   }

   Checksum256 Leaf::hash() const
   {
      std::vector<char> data;
      data.reserve(75 + 33 * further.size());
      data.push_back(0x40);
      for (int i = 0; i < 8; ++i)
         data.push_back(static_cast<char>(account >> (8 * i)));
      const auto bytes = row();
      data.insert(data.end(), bytes.begin(), bytes.end());
      return hashOf(data);
   }

   Leaf Leaf::ofRow(std::uint64_t account, std::span<const char> row)
   {
      require(row.size() >= 66 && (row.size() - 66) % 33 == 0, "invalid deployment leaf length");
      require(isAccount(account), "deployment leaf of no account");
      Leaf leaf{.account = account};
      std::memcpy(leaf.site.data(), row.data(), 32);
      std::memcpy(leaf.code.data(), row.data() + 32, 32);
      leaf.vm = {static_cast<std::uint8_t>(row[64]), static_cast<std::uint8_t>(row[65])};
      for (std::size_t at = 66; at < row.size(); at += 33)
      {
         Checksum256 hash;
         std::memcpy(hash.data(), row.data() + at + 1, 32);
         leaf.further.emplace_back(static_cast<std::uint8_t>(row[at]), hash);
      }
      require(!(leaf.site == zeros && leaf.code == zeros && leaf.further.empty()),
              "empty deployment leaf");
      require(!(leaf.code == zeros && leaf.vm != std::array<std::uint8_t, 2>{}),
              "deployment leaf has a vm and no code");
      std::uint8_t before = site_files::siteKind;
      for (const auto& [kind, hash] : leaf.further)
      {
         require(kind > before, "deployment leaf's further kinds do not rise from 2");
         require(hash != zeros, "deployment leaf has a further entry with no hash");
         before = kind;
      }
      return leaf;
   }

   Checksum256 forkHash(std::uint8_t bit, const Checksum256& left, const Checksum256& right)
   {
      char bytes[66];
      bytes[0] = 0x41;
      bytes[1] = static_cast<char>(bit);
      std::memcpy(bytes + 2, left.data(), 32);
      std::memcpy(bytes + 34, right.data(), 32);
      return sha256(bytes, sizeof(bytes));
   }

   Checksum256 noLeafRoot()
   {
      const char byte = 0x42;
      return sha256(&byte, 1);
   }

   std::optional<std::uint64_t> candidate(DbId db, std::span<const char> key)
   {
      if (db != DbId::native || key.size() != 11 ||
          static_cast<std::uint8_t>(key[2]) != nativeTablePrimaryIndex)
         return std::nullopt;
      const auto table = static_cast<NativeTableNum>(static_cast<unsigned char>(key[0]) << 8 |
                                                     static_cast<unsigned char>(key[1]));
      if (table != codeTable && table != codeEntryTable)
         return std::nullopt;
      return bigEndian(key.subspan(3));
   }

   Work work()
   {
      return totals;
   }

   std::array<char, 12> Link::key() const
   {
      std::array<char, 12> key;
      std::memcpy(key.data(), nodeRow, 3);
      key[3] = static_cast<char>(len);
      putBigEndian(prefix, key.data() + 4);
      return key;
   }

   std::array<char, 41> Link::pack() const
   {
      std::array<char, 41> bytes;
      putBigEndian(prefix, bytes.data());
      bytes[8] = static_cast<char>(len);
      std::memcpy(bytes.data() + 9, hash.data(), 32);
      return bytes;
   }

   Link Link::read(std::span<const char> bytes)
   {
      require(bytes.size() == 41, "invalid deployment link length");
      Link link{.prefix = bigEndian(bytes), .len = static_cast<std::uint8_t>(bytes[8])};
      std::memcpy(link.hash.data(), bytes.data() + 9, 32);
      require(link.len <= 64 && link.prefix == mask(link.prefix, link.len),
              "invalid deployment prefix");
      return link;
   }

   Link Link::parent(const std::array<Link, 2>& children)
   {
      const std::uint8_t len = common(children[0].prefix, children[1].prefix);
      require(
          len < children[0].len && len < children[1].len && children[0].prefix < children[1].prefix,
          "invalid deployment fork");
      return Link{.prefix = mask(children[0].prefix, len),
                  .len    = len,
                  .hash   = forkHash(static_cast<std::uint8_t>(63 - len), children[0].hash,
                                     children[1].hash)};
   }

   std::span<const char> rootKey()
   {
      return rootRow;
   }

   Tree::Tree(Rows& rows) : rows(rows), reads(1)
   {
      if (auto row = rows.read(rootRow))
         rootLink = Link::read(*row);
   }

   Checksum256 Tree::root() const
   {
      return rootLink ? rootLink->hash : noLeafRoot();
   }

   std::array<Link, 2> Tree::fork(const Link& link)
   {
      ++reads;
      const auto row = rows.read(link.key());
      require(row.has_value(), "deployment fork missing");
      const auto kids = children(*row);
      require(Link::parent(kids) == link, "deployment subtree does not match previous header");
      return kids;
   }

   void Tree::put(std::span<const char> key, std::optional<std::span<const char>> value)
   {
      ++writes;
      rows.write(key, value);
   }

   Link Tree::putFork(const std::array<Link, 2>& kids)
   {
      const Link           parent = Link::parent(kids);
      std::array<char, 82> row;
      const auto           left  = kids[0].pack();
      const auto           right = kids[1].pack();
      std::memcpy(row.data(), left.data(), 41);
      std::memcpy(row.data() + 41, right.data(), 41);
      put(parent.key(), std::span<const char>{row});
      return parent;
   }

   void Tree::update(std::uint64_t account, const Leaf* leaf)
   {
      struct Above
      {
         Link                link;
         std::array<Link, 2> kids;
         unsigned            edge;
      };
      std::optional<Link> cursor = rootLink;
      std::vector<Above>  parents;
      while (cursor)
      {
         const Link link = *cursor;
         if (link.len == 64 || common(account, link.prefix) < link.len)
            break;
         const auto     kids = fork(link);
         const unsigned edge = side(account, link.len);
         parents.push_back({link, kids, edge});
         cursor = kids[edge];
      }
      const bool          exists = cursor && cursor->len == 64 && cursor->prefix == account;
      std::optional<Link> next;
      if (!leaf)
      {
         if (!exists)
            return;
         put(cursor->key(), std::nullopt);
      }
      else
      {
         const Link fresh{.prefix = account, .len = 64, .hash = leaf->hash()};
         if (cursor && *cursor == fresh)
            return;
         const auto row = leaf->row();
         put(fresh.key(), std::span<const char>{row});
         if (cursor && !exists)
            next = putFork(cursor->prefix < account ? std::array<Link, 2>{*cursor, fresh}
                                                    : std::array<Link, 2>{fresh, *cursor});
         else
            next = fresh;
      }
      for (auto above = parents.rbegin(); above != parents.rend(); ++above)
      {
         if (next)
         {
            above->kids[above->edge] = *next;
            next                     = putFork(above->kids);
         }
         else
         {
            // The fork's other child takes the fork's place
            put(above->link.key(), std::nullopt);
            next = above->kids[1 - above->edge];
         }
      }
      rootLink = next;
   }

   void Tree::finish(const Checksum256& old)
   {
      if (root() == old)
         return;
      if (rootLink)
      {
         const auto link = rootLink->pack();
         put(rootRow, std::span<const char>{link});
      }
      else
         put(rootRow, std::nullopt);
   }

   void validate(std::span<const char> key, std::optional<std::span<const char>> value)
   {
      if (std::ranges::equal(key, rootRow))
      {
         if (value)
            (void)Link::read(*value);
         return;
      }
      require(key.size() == 12 && std::ranges::equal(key.first(3), nodeRow) &&
                  static_cast<std::uint8_t>(key[3]) <= 64,
              "invalid deployment key");
      const auto          len    = static_cast<std::uint8_t>(key[3]);
      const std::uint64_t prefix = bigEndian(key.subspan(4));
      require(mask(prefix, len) == prefix, "invalid deployment prefix");
      if (!value)
         return;
      if (len == 64)
         (void)Leaf::ofRow(prefix, *value);
      else
         require(std::ranges::equal(key, Link::parent(children(*value)).key()),
                 "deployment branch at wrong prefix");
   }

   void checkRoot(Database& db, const Checksum256& expected)
   {
      StateRows  rows{db};
      const Tree tree{rows};
      const bool named = tree.rootLink ? expected != noLeafRoot() && tree.rootLink->hash == expected
                                       : expected == noLeafRoot();
      require(named, "deployment directory disagrees with head commitment");
   }

   void checkHead(Database& db, const BlockInfo& head)
   {
      const auto root = rootOf(head.header);
      require(BlockInfo{head.header}.blockId == head.blockId,
              "deployment header differs from head id");
      checkRoot(db, root);
   }

   void checkOwnHead(Database& db, const BlockInfo& head)
   {
      try
      {
         checkHead(db, head);
      }
      catch (const Refusal& e)
      {
         throw StoreFailure(std::string("deployment tree: ") + e.what());
      }
   }

   Checksum256 finish(Database&                      db,
                      const Checksum256&             previous,
                      const std::set<std::uint64_t>& accounts)
   {
      if (accounts.empty())
         return previous;
      try
      {
         return apply(db, previous, accounts);
      }
      catch (const Refusal& e)
      {
         // (The store's own exception is not caught: it goes on as it is,
         // with its kind, a store with no room among them.)
         throw StoreFailure(std::string("deployment tree: ") + e.what());
      }
   }
}  // namespace psibase::deployment
