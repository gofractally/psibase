#pragma once

// An app's site, kept in the Files app (the `ipfs` service) as the folder
// `site` of the app account's files (gofractally/psibase#2443). The C++ twin
// of rust/psibase/src/site_files.rs and of the part of the Files format
// (packages/user/Ipfs/core, FORMAT.md; the IPFS profile unixfs-v1-2025) that
// it needs: a file's chunks and
// tree, a folder's block, and their content ids, which are the ids the IPFS
// tools give the same bytes (packages/user/Ipfs/vectors).
//
// A package whose service says `site-store = "files"` carries its pages
// under `site/<account>/` in its archive. PackagedService::storeSite makes
// the actions that put them on a chain that is being booted.

#include <psibase/AccountNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>

#include <array>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace psibase::site_files
{
   inline constexpr std::size_t  chunkSize          = 1048576;
   // The IPFS profile unixfs-v1-2025: a file node has at most 1,024 links,
   // and a folder is one node while its bytes are at most 262,144.
   inline constexpr std::size_t  maxLinks           = 1024;
   inline constexpr std::size_t  maxFolderBytes     = 262144;
   inline constexpr std::size_t  maxChunksPerAction = 2;
   inline constexpr std::size_t  maxDepth           = 16;
   inline constexpr std::size_t  nameMax            = 255;
   inline constexpr std::uint8_t objective          = 0;
   inline constexpr std::uint8_t replicated         = 1;
   inline constexpr std::uint8_t codecRaw           = 0x55;
   inline constexpr std::uint8_t codecDagPb         = 0x70;

   // Where the bytes of an installed site are kept: the replicated tier.
   inline constexpr std::uint8_t siteTier = replicated;
   // The folder of an app account's files that is its site.
   inline constexpr std::string_view sitePath = "/site";

   // A content id: CIDv1, sha2-256, of a chunk (raw) or of a node (dag-pb).
   struct Cid
   {
      std::uint8_t codec = codecRaw;
      Checksum256  digest{};
      friend bool  operator==(const Cid&, const Cid&) = default;
   };
   // The 36 bytes: 1, codec, 0x12, 32, digest.
   std::vector<unsigned char> cidBytes(const Cid& cid);
   // The text form: multibase "b" (base32, lower case, no padding).
   std::string cidToString(const Cid& cid);

   // A handle as a record or an action holds it: the 36 bytes of a content
   // id (cidBytes), in an array. The record of an installed package names
   // the package file by one (the Rust twin: psibase::PackageHandle).
   using Handle = std::array<std::uint8_t, 36>;
   Handle handleOf(const Cid& cid);
   // The content id these bytes are, if they are one: version 1, raw or
   // dag-pb, sha2-256 of 32 bytes.
   std::optional<Cid> cidOf(const Handle& handle);
   // The text of a handle (cidToString).  Bytes that are no content id are
   // written in hex, so that the text still tells two of them apart.
   std::string handleToString(const Handle& handle);
   // The handle a text is, read strictly: `b` and 58 base32 characters in
   // lower case that are a content id's 36 bytes (cidOf), written the one
   // way handleToString writes them.  Any other text (hex, capitals, another
   // length, another codec or hash, bits left over) is none.
   std::optional<Handle> handleFromString(std::string_view text) noexcept;

   // A node of a file's tree: depth 1 links chunks, a deeper one links
   // nodes of the depth below.
   struct NodeSpec
   {
      Checksum256              digest;
      std::uint8_t             depth;
      std::vector<Checksum256> children;
      std::uint64_t            size;
      std::uint64_t            tsize;
   };

   // A file's tree over its chunks (digest, length), in order: its handle
   // and the nodes to make, children before parents. One chunk: no node,
   // and the handle is the chunk's own id.
   std::pair<Cid, std::vector<NodeSpec>> buildTree(
       std::span<const std::pair<Checksum256, std::uint32_t>> chunks);

   // The handle of a file of these bytes and the bytes of every block of
   // it (dag-pb Tsize).
   std::pair<Cid, std::uint64_t> fileLink(std::span<const char> bytes);
   // The handle of a file of these bytes (fileLink), as a record holds it.
   Handle fileHandle(std::span<const char> bytes);

   struct Entry
   {
      std::string   name;
      Cid           cid;
      std::uint64_t tsize;
   };
   // The bytes of a UnixFS directory node over entries in the order of
   // their names' bytes. A folder's content id is the hash of these.
   std::vector<unsigned char> folderNode(std::span<const Entry> entries);

   struct FolderSpec
   {
      Cid                cid;
      std::uint64_t      tsize;
      std::vector<Entry> entries;
   };
   struct FileLink
   {
      std::string   path;
      Cid           cid;
      std::uint64_t tsize;
   };
   // The folders of a whole tree: each once, every folder after the
   // folders it names; the last is the top. `empty`: folders to make
   // though nothing is in them. Aborts with the fault's words.
   std::vector<FolderSpec> buildFolders(std::span<const FileLink>    files,
                                        std::span<const std::string> empty = {});

   // A site, as it will be stored: everything it is made of, and its id.
   struct SitePlan
   {
      // The app account whose `site` folder this is.
      AccountNumber account;
      // The site folder's content id.
      Cid id;
      // Every chunk of every file, once.
      std::vector<std::pair<Checksum256, std::vector<char>>> chunks;
      // The nodes of the files of more than one chunk, children first, once.
      std::vector<NodeSpec> nodes;
      // The folders; the last is the site.
      std::vector<FolderSpec> folders;

      // `files`: (path within the site, bytes); a path is `/index.html`.
      SitePlan(AccountNumber account, std::vector<std::pair<std::string, std::vector<char>>> files);

      // Everything, in order, sent by the app's account: the chunks (at
      // most two in an action), the file trees, the folders, and then
      // setPath("/site", id). What a boot or a test chain sends.
      void actions(std::vector<Action>& out) const;
   };
}  // namespace psibase::site_files
