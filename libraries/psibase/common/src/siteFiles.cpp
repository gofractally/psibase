#include <psibase/siteFiles.hpp>

#include <psibase/MethodNumber.hpp>
#include <psibase/check.hpp>
#include <psio/pssz.hpp>

#include <algorithm>
#include <map>
#include <set>
#include <tuple>

namespace psibase::site_files
{
   namespace
   {
      using Bytes = std::vector<unsigned char>;

      void varint(Bytes& out, std::uint64_t v)
      {
         while (v >= 0x80)
         {
            out.push_back(static_cast<unsigned char>(v) | 0x80);
            v >>= 7;
         }
         out.push_back(static_cast<unsigned char>(v));
      }

      void append(Bytes& out, const Bytes& in)
      {
         out.insert(out.end(), in.begin(), in.end());
      }

      // One link of a node: a chunk or a node below it.
      struct Link
      {
         Cid           cid;
         std::uint64_t size;   // the bytes of the file under this link
         std::uint64_t tsize;  // the bytes of every block under it, itself included
      };

      // The bytes of a UnixFS file node over `links`, as kubo writes them:
      // each link (Hash, an empty Name, Tsize), then the UnixFS data (type
      // File, the file's size, the size under each link).
      Bytes fileNode(std::span<const Link> links)
      {
         Bytes out;
         for (const auto& link : links)
         {
            Bytes body{0x0a, 36};
            append(body, cidBytes(link.cid));
            body.insert(body.end(), {0x12, 0x00, 0x18});
            varint(body, link.tsize);
            out.push_back(0x12);
            varint(out, body.size());
            append(out, body);
         }
         Bytes         data{0x08, 0x02, 0x18};
         std::uint64_t total = 0;
         for (const auto& link : links)
            total += link.size;
         varint(data, total);
         for (const auto& link : links)
         {
            data.push_back(0x20);
            varint(data, link.size);
         }
         out.push_back(0x0a);
         varint(out, data.size());
         append(out, data);
         return out;
      }

      Checksum256 hash(const Bytes& bytes)
      {
         return sha256(bytes.data(), bytes.size());
      }

      // Why a name cannot be in a folder; empty: it can.
      std::string_view nameFault(std::string_view name)
      {
         if (name.empty() || name.size() > nameMax)
            return "a name is 1 to 255 bytes";
         if (name == "." || name == "..")
            return "a name is not . or ..";
         for (unsigned char b : name)
            if (b == '/' || b < 0x20 || b == 0x7f)
               return "a name has no / and no control character";
         return {};
      }

      // A path's names. "" and "/" are the top folder: no names.
      std::vector<std::string> splitPath(std::string_view path)
      {
         std::vector<std::string> names;
         while (!path.empty())
         {
            auto pos  = path.find('/');
            auto part = path.substr(0, pos);
            if (!part.empty())
               names.emplace_back(part);
            path = pos == std::string_view::npos ? std::string_view{} : path.substr(pos + 1);
         }
         check(names.size() <= maxDepth, "a path has at most 16 names");
         for (const auto& name : names)
            if (auto fault = nameFault(name); !fault.empty())
               abortMessage(fault);
         return names;
      }

      // std::string orders by the bytes of its characters as unsigned
      // values: a folder's order.
      struct Tree
      {
         std::map<std::string, std::pair<Cid, std::uint64_t>> files;
         std::map<std::string, Tree>                          folders;

         Tree& folder(std::span<const std::string> names)
         {
            Tree* at = this;
            for (const auto& name : names)
            {
               check(!at->files.contains(name), "a name is a file and a folder");
               at = &at->folders[name];
            }
            return *at;
         }

         std::pair<Cid, std::uint64_t> build(std::vector<FolderSpec>& out) const
         {
            std::vector<Entry> entries;
            for (const auto& [name, link] : files)
               entries.push_back({name, link.first, link.second});
            for (const auto& [name, tree] : folders)
            {
               auto [cid, tsize] = tree.build(out);
               entries.push_back({name, cid, tsize});
            }
            std::ranges::sort(entries, {}, &Entry::name);
            auto bytes = folderNode(entries);
            check(bytes.size() <= maxFolderBytes,
                  "a folder is too large: as one IPFS directory node it is more than 262144 "
                  "bytes (make folders inside it)");
            Cid           cid{codecDagPb, hash(bytes)};
            std::uint64_t tsize = bytes.size();
            for (const auto& entry : entries)
               tsize += entry.tsize;
            if (std::ranges::find(out, cid, &FolderSpec::cid) == out.end())
               out.push_back({cid, tsize, std::move(entries)});
            return {cid, tsize};
         }
      };

      // The records of the `ipfs` service's actions
      // (packages/user/Ipfs/service/src/lib.rs).
      struct ChunkIn
      {
         Checksum256       hash;
         std::vector<char> data;
         PSIO_REFLECT(ChunkIn, hash, data)
      };
      struct EntryIn
      {
         std::string name;
         std::string id;
         PSIO_REFLECT(EntryIn, name, id)
      };

      inline constexpr AccountNumber ipfs{"ipfs"};
      inline constexpr AccountNumber setcode{"setcode"};

      template <typename... T>
      Action actionOf(AccountNumber           service,
                      AccountNumber           sender,
                      std::string_view        method,
                      const std::tuple<T...>& args)
      {
         return Action{.sender  = sender,
                       .service = service,
                       .method  = MethodNumber{method},
                       .rawData = psio::to_pssz(args)};
      }

      // An action of the `ipfs` service.
      template <typename... T>
      Action action(AccountNumber sender, std::string_view method, const std::tuple<T...>& args)
      {
         return actionOf(ipfs, sender, method, args);
      }
   }  // namespace

   std::vector<unsigned char> cidBytes(const Cid& cid)
   {
      Bytes out{1, cid.codec, 0x12, 32};
      out.insert(out.end(), cid.digest.begin(), cid.digest.end());
      return out;
   }

   Handle handleOf(const Cid& cid)
   {
      Handle out{1, cid.codec, 0x12, 32};
      std::ranges::copy(cid.digest, out.begin() + 4);
      return out;
   }

   std::optional<Cid> cidOf(const Handle& handle)
   {
      if (handle[0] != 1 || (handle[1] != codecRaw && handle[1] != codecDagPb) ||
          handle[2] != 0x12 || handle[3] != 32)
         return std::nullopt;
      Cid cid{.codec = handle[1]};
      std::copy(handle.begin() + 4, handle.end(), cid.digest.begin());
      return cid;
   }

   std::string handleToString(const Handle& handle)
   {
      if (auto cid = cidOf(handle))
         return cidToString(*cid);
      static constexpr std::string_view digits = "0123456789abcdef";
      std::string                       out;
      for (auto b : handle)
      {
         out += digits[b >> 4];
         out += digits[b & 15];
      }
      return out;
   }

   std::optional<Handle> handleFromString(std::string_view text) noexcept
   {
      static constexpr std::string_view alphabet = "abcdefghijklmnopqrstuvwxyz234567";
      if (text.size() != 59 || text[0] != 'b')
         return std::nullopt;
      Handle      out{};
      unsigned    acc = 0, bits = 0;
      std::size_t at = 0;
      for (char c : text.substr(1))
      {
         const auto digit = alphabet.find(c);
         if (digit == std::string_view::npos)
            return std::nullopt;
         acc = (acc << 5) | static_cast<unsigned>(digit);
         bits += 5;
         if (bits >= 8)
         {
            bits -= 8;
            out[at++] = static_cast<std::uint8_t>(acc >> bits);
            acc &= (1u << bits) - 1;
         }
      }
      // 58 characters carry 290 bits: the last 2 must be zero.
      if (acc != 0 || at != out.size() || !cidOf(out))
         return std::nullopt;
      return out;
   }

   std::string cidToString(const Cid& cid)
   {
      static constexpr std::string_view alphabet = "abcdefghijklmnopqrstuvwxyz234567";
      std::string                       out      = "b";
      unsigned                          acc = 0, bits = 0;
      for (auto b : cidBytes(cid))
      {
         acc = ((acc << 8) | b) & 0xfff;
         bits += 8;
         while (bits >= 5)
         {
            out += alphabet[(acc >> (bits - 5)) & 31];
            bits -= 5;
         }
      }
      if (bits)
         out += alphabet[(acc << (5 - bits)) & 31];
      return out;
   }

   std::pair<Cid, std::vector<NodeSpec>> buildTree(
       std::span<const std::pair<Checksum256, std::uint32_t>> chunks)
   {
      check(!chunks.empty(),
            "a file has at least one chunk (an empty file has one empty chunk)");
      if (chunks.size() == 1)
         return {Cid{codecRaw, chunks[0].first}, {}};
      std::vector<Link> level;
      for (const auto& [digest, size] : chunks)
         level.push_back({Cid{codecRaw, digest}, size, size});
      std::vector<NodeSpec> nodes;
      for (std::uint8_t depth = 1;; ++depth)
      {
         std::vector<Link> above;
         for (std::size_t i = 0; i < level.size(); i += maxLinks)
         {
            std::span<const Link> group{level.data() + i, std::min(maxLinks, level.size() - i)};
            auto                  bytes  = fileNode(group);
            auto                  digest = hash(bytes);
            NodeSpec              node{digest, depth, {}, 0, bytes.size()};
            for (const auto& link : group)
            {
               node.children.push_back(link.cid.digest);
               node.size += link.size;
               node.tsize += link.tsize;
            }
            above.push_back({Cid{codecDagPb, digest}, node.size, node.tsize});
            nodes.push_back(std::move(node));
         }
         if (above.size() == 1)
            return {above[0].cid, std::move(nodes)};
         level = std::move(above);
      }
   }

   namespace
   {
      std::vector<std::pair<Checksum256, std::uint32_t>> chunksOf(std::span<const char> bytes)
      {
         std::vector<std::pair<Checksum256, std::uint32_t>> list;
         if (bytes.empty())
            list.push_back({sha256(bytes.data(), 0), 0});
         for (std::size_t i = 0; i < bytes.size(); i += chunkSize)
         {
            auto n = std::min(chunkSize, bytes.size() - i);
            list.push_back({sha256(bytes.data() + i, n), static_cast<std::uint32_t>(n)});
         }
         return list;
      }
   }  // namespace

   std::pair<Cid, std::uint64_t> fileLink(std::span<const char> bytes)
   {
      auto list          = chunksOf(bytes);
      auto [root, nodes] = buildTree(list);
      return {root, nodes.empty() ? list[0].second : nodes.back().tsize};
   }

   Handle fileHandle(std::span<const char> bytes)
   {
      return handleOf(fileLink(bytes).first);
   }

   std::vector<unsigned char> folderNode(std::span<const Entry> entries)
   {
      Bytes out;
      for (const auto& entry : entries)
      {
         Bytes body{0x0a, 36};
         append(body, cidBytes(entry.cid));
         body.push_back(0x12);
         varint(body, entry.name.size());
         body.insert(body.end(), entry.name.begin(), entry.name.end());
         body.push_back(0x18);
         varint(body, entry.tsize);
         out.push_back(0x12);
         varint(out, body.size());
         append(out, body);
      }
      out.insert(out.end(), {0x0a, 0x02, 0x08, 0x01});
      return out;
   }

   std::vector<FolderSpec> buildFolders(std::span<const FileLink>    files,
                                        std::span<const std::string> empty)
   {
      Tree top;
      for (const auto& path : empty)
         top.folder(splitPath(path));
      for (const auto& file : files)
      {
         auto names = splitPath(file.path);
         check(!names.empty(), "a file needs a name");
         auto& folder = top.folder(std::span{names}.first(names.size() - 1));
         check(!folder.folders.contains(names.back()), "a name is a file and a folder");
         folder.files[names.back()] = {file.cid, file.tsize};
      }
      std::vector<FolderSpec> out;
      top.build(out);
      return out;
   }

   SitePlan::SitePlan(AccountNumber                                          account,
                      std::vector<std::pair<std::string, std::vector<char>>> files)
       : account(account)
   {
      std::set<Checksum256> seenChunks;
      std::set<Checksum256> seenNodes;
      std::vector<FileLink> links;
      for (auto& [path, data] : files)
      {
         auto list          = chunksOf(data);
         auto [root, tree]  = buildTree(list);
         std::uint64_t size = tree.empty() ? list[0].second : tree.back().tsize;
         std::size_t   at   = 0;
         for (const auto& [digest, n] : list)
         {
            if (seenChunks.insert(digest).second)
               chunks.push_back({digest, {data.begin() + at, data.begin() + at + n}});
            at += n;
         }
         for (auto& node : tree)
            if (seenNodes.insert(node.digest).second)
               nodes.push_back(std::move(node));
         links.push_back({std::move(path), root, size});
      }
      folders = buildFolders(links);
      id      = folders.back().cid;
   }

   std::vector<Action> publishActions(AccountNumber account, const Cid& id)
   {
      return {
          actionOf(setcode, account, "setEntry", std::tuple{account, siteKind, id.digest}),
          actionOf(ipfs, account, "followEntry", std::tuple{account}),
      };
   }

   std::vector<Action> SitePlan::switchActions() const
   {
      std::vector<Action> out;
      out.push_back(
          action(account, "setPath", std::tuple{std::string{sitePath}, cidToString(id)}));
      for (auto& act : publishActions(account, id))
         out.push_back(std::move(act));
      return out;
   }

   std::size_t SitePlan::actions(std::vector<Action>& out) const
   {
      for (std::size_t i = 0; i < chunks.size(); i += maxChunksPerAction)
      {
         std::vector<ChunkIn> group;
         for (auto j = i; j < std::min(chunks.size(), i + maxChunksPerAction); ++j)
            group.push_back({chunks[j].first, chunks[j].second});
         out.push_back(action(account, "putChunks", std::tuple{std::move(group), siteTier}));
      }
      for (const auto& node : nodes)
         out.push_back(
             action(account, "mkNode", std::tuple{node.digest, node.depth, node.children}));
      for (const auto& folder : folders)
      {
         std::vector<EntryIn> entries;
         for (const auto& entry : folder.entries)
            entries.push_back({entry.name, cidToString(entry.cid)});
         out.push_back(action(account, "putFolder", std::tuple{std::move(entries)}));
      }
      auto last = switchActions();
      for (auto& act : last)
         out.push_back(std::move(act));
      return last.size();
   }
}  // namespace psibase::site_files
