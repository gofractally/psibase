// The Files format as psibase/siteFiles.hpp builds it, against the ids the
// IPFS tools give the same bytes (packages/user/Ipfs/vectors: vectors.json
// for files, folders.json for folders). The Rust twin
// (packages/user/Ipfs/core, rust/psibase/src/site_files.rs) reads the same
// files.
//
// Built for wasm too (psibase-common-tests under the build's tester; the
// build copies the two files beside it). There a refusal ends the program
// instead of throwing, so the line that expects one is the native build's
// alone (#ifndef COMPILING_WASM).
#include <psibase/MethodNumber.hpp>
#include <psibase/siteFiles.hpp>

#include <catch2/catch_all.hpp>
#include <psio/pssz.hpp>
#include <rapidjson/document.h>

#include <algorithm>
#include <fstream>
#include <iterator>
#include <string>
#include <vector>

using namespace psibase;
using namespace psibase::site_files;

namespace
{
   rapidjson::Document load(const char* name)
   {
      std::ifstream in{std::string{PSIBASE_FILES_VECTORS} + "/" + name, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }

   // byte i = (i * 2654435761 mod 2^32) >> 24
   std::vector<char> pattern(std::size_t size)
   {
      std::vector<char> out(size);
      for (std::size_t i = 0; i < size; ++i)
         out[i] = static_cast<char>((static_cast<std::uint32_t>(i) * 2654435761u) >> 24);
      return out;
   }

   std::string hex(const std::vector<unsigned char>& bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (auto b : bytes)
      {
         out += digits[b >> 4];
         out += digits[b & 15];
      }
      return out;
   }
}  // namespace

TEST_CASE("a file's id is the id the IPFS tools give it")
{
   auto doc = load("vectors.json");
   // The largest is 1,025 MiB. Its chunks are hashed once, a chunk at a
   // time (chunk k is the pattern from byte k * 2^20), and every vector's
   // tree is built over those.
   std::uint64_t most = 0;
   for (const auto& v : doc["vectors"].GetArray())
      most = std::max(most, v["size"].GetUint64());
   auto patternAt = [](std::uint64_t at, std::size_t len)
   {
      std::vector<char> out(len);
      for (std::size_t i = 0; i < len; ++i)
         out[i] = static_cast<char>((static_cast<std::uint32_t>(at + i) * 2654435761u) >> 24);
      return out;
   };
   std::vector<Checksum256> whole;
   for (std::uint64_t at = 0; at + chunkSize <= most; at += chunkSize)
   {
      auto bytes = patternAt(at, chunkSize);
      whole.push_back(sha256(bytes.data(), bytes.size()));
   }
   REQUIRE(whole.size() == maxLinks + 1);
   for (const auto& v : doc["vectors"].GetArray())
   {
      auto size = v["size"].GetUint64();
      INFO("size " << size);
      std::vector<std::pair<Checksum256, std::uint32_t>> chunks;
      for (std::uint64_t at = 0; at + chunkSize <= size; at += chunkSize)
         chunks.push_back({whole[at / chunkSize], chunkSize});
      if (size % chunkSize || size == 0)
      {
         auto tail = patternAt(size - size % chunkSize, size % chunkSize);
         chunks.push_back({sha256(tail.data(), tail.size()), static_cast<std::uint32_t>(tail.size())});
      }
      CHECK(chunks.size() == v["chunks"].GetUint64());
      auto [root, nodes] = buildTree(chunks);
      CHECK(cidToString(root) == v["cid"].GetString());
      if (chunks.size() == maxLinks)
         CHECK(nodes.size() == 1);  // 1,024 chunks are one node
      if (chunks.size() == maxLinks + 1)
         CHECK(nodes.size() == 3);  // 1,024 and 1, and a node over the two
      if (size <= 6 * chunkSize)
         CHECK(cidToString(fileLink(pattern(size)).first) == v["cid"].GetString());
   }
}

// THE FAULT THIS HOLDS OFF: the handle a record holds for a file (36 bytes)
// is not the content id of the file, or does not read back as it: a package
// the C++ library installed would be named by something no index and no
// other tool names it by.
TEST_CASE("a file's handle is the 36 bytes of its content id")
{
   auto doc = load("vectors.json");
   for (const auto& v : doc["vectors"].GetArray())
   {
      auto size = v["size"].GetUint64();
      if (size > 6 * chunkSize)
         continue;
      INFO("size " << size);
      auto bytes  = pattern(size);
      auto handle = fileHandle(bytes);
      CHECK(handleToString(handle) == v["cid"].GetString());
      CHECK(handleFromString(v["cid"].GetString()) == handle);
      auto cid = cidOf(handle);
      REQUIRE(cid.has_value());
      CHECK(*cid == fileLink(bytes).first);
      CHECK(handleOf(*cid) == handle);
      CHECK(std::vector<unsigned char>(handle.begin(), handle.end()) == cidBytes(*cid));
   }
   // Bytes that are no content id: another version, another codec, another
   // hash, another digest length. Their text is their hex.
   auto handle = fileHandle(pattern(1000));
   for (std::size_t at : {0, 1, 2, 3})
   {
      auto other = handle;
      other[at] ^= 0x04;
      CHECK(!cidOf(other).has_value());
      CHECK(handleToString(other) == hex(std::vector<unsigned char>(other.begin(), other.end())));
      // Hex is not read back as a handle.
      CHECK(!handleFromString(handleToString(other)).has_value());
   }
   CHECK(!cidOf(Handle{}).has_value());
}

TEST_CASE("a folder's id is the id the IPFS tools give it")
{
   auto        doc     = load("folders.json");
   std::size_t checked = 0;
   for (const auto& v : doc["folders"].GetArray())
   {
      INFO(v["name"].GetString());
      std::vector<FileLink>    files;
      std::vector<std::string> empty;
      if (v.HasMember("repeat"))
      {
         // count files f000000… of 1 byte, and one of 1 byte whose name
         // is `last` times z
         auto one   = fileLink(pattern(1));
         auto count = v["repeat"]["count"].GetUint();
         for (unsigned i = 0; i < count; ++i)
         {
            char name[16];
            std::snprintf(name, sizeof(name), "f%06u", i);
            files.push_back({name, one.first, one.second});
         }
         files.push_back({std::string(v["repeat"]["last"].GetUint(), 'z'), one.first, one.second});
      }
      else
      {
         for (const auto& f : v["files"].GetArray())
         {
            auto link = fileLink(pattern(f[1].GetUint64()));
            files.push_back({f[0].GetString(), link.first, link.second});
         }
         for (const auto& f : v["folders"].GetArray())
            empty.push_back(f.GetString());
      }
      if (v.HasMember("bytes"))
      {
         // The directory as ONE node, whether or not the store takes it
         std::vector<Entry> entries;
         for (const auto& f : files)
            entries.push_back({f.path, f.cid, f.tsize});
         std::ranges::sort(entries, {}, &Entry::name);
         CHECK(folderNode(entries).size() == v["bytes"].GetUint64());
      }
      if (v.HasMember("refused"))
      {
#ifndef COMPILING_WASM
         // (abortMessage throws in a native build)
         CHECK_THROWS(buildFolders(files, empty));
#endif
         continue;
      }
      auto folders = buildFolders(files, empty);
      REQUIRE(!folders.empty());
      CHECK(cidToString(folders.back().cid) == v["cid"].GetString());
      if (v.HasMember("block"))
         CHECK(hex(folderNode(folders.back().entries)) == v["block"].GetString());
      ++checked;
   }
   CHECK(checked >= 5);
}

TEST_CASE("a site's actions: chunks, trees, folders, then the switch")
{
   // Two files share a chunk; one has two chunks.
   auto big = pattern(chunkSize + 1);
   std::vector<std::pair<std::string, std::vector<char>>> files{
       {"/index.html", pattern(9)},
       {"/copy/index.html", pattern(9)},
       {"/assets/big.bin", big},
   };
   SitePlan plan{AccountNumber{"app"}, files};
   CHECK(plan.chunks.size() == 3);  // 9 bytes once, 1 MiB, 1 byte
   CHECK(plan.nodes.size() == 1);
   CHECK(plan.folders.size() == 3);  // assets, copy, the site
   CHECK(plan.id == plan.folders.back().cid);

   // The same tree through the folder builder
   std::vector<FileLink> links;
   for (auto& [path, data] : files)
   {
      auto link = fileLink(data);
      links.push_back({path, link.first, link.second});
   }
   CHECK(buildFolders(links).back().cid == plan.id);

   std::vector<Action>      actions;
   auto                     switched = plan.actions(actions);
   std::vector<std::string> methods;
   std::vector<std::string> services;
   for (const auto& act : actions)
   {
      CHECK(act.sender == AccountNumber{"app"});
      services.push_back(act.service.str());
      methods.push_back(act.method.str());
   }
   // (A method's name is read back in lower case.) THE SWITCH is the last
   // three, in the order of the Rust tools (SitePlan::switch_actions in
   // rust/psibase/src/site_files.rs): the path, the app's own code entry,
   // the file store's follow.
   CHECK(methods == std::vector<std::string>{"putchunks", "putchunks", "mknode", "putfolder",
                                             "putfolder", "putfolder", "setpath", "setentry",
                                             "followentry"});
   CHECK(services == std::vector<std::string>{"ipfs", "ipfs", "ipfs", "ipfs", "ipfs", "ipfs",
                                              "ipfs", "setcode", "ipfs"});
   CHECK(switched == 3);
   CHECK(actions[0].method == MethodNumber{"putChunks"});
   auto n = actions.size();
   CHECK(actions[n - 2].method == MethodNumber{"setEntry"});
   CHECK(actions[n - 1].method == MethodNumber{"followEntry"});
   auto [path, id] = psio::from_pssz<std::tuple<std::string, std::string>>(actions[n - 3].rawData);
   CHECK(path == "/site");
   CHECK(id == cidToString(plan.id));
   // The entry is the app's own, of the kind of an account's pages, and its
   // hash is the digest of the folder's id: read as the id of a folder it
   // is, in text, the id the path was given.
   auto [of, kind, digest] = psio::from_pssz<std::tuple<AccountNumber, std::uint8_t, Checksum256>>(
       actions[n - 2].rawData);
   CHECK(of == AccountNumber{"app"});
   CHECK(kind == siteKind);
   CHECK(cidToString(Cid{codecDagPb, digest}) == id);
   auto [followed] = psio::from_pssz<std::tuple<AccountNumber>>(actions[n - 1].rawData);
   CHECK(followed == AccountNumber{"app"});
   // The switch by itself, and what publishes by itself, are those actions.
   auto whole = plan.switchActions();
   CHECK(whole.size() == 3);
   for (std::size_t i = 0; i < whole.size(); ++i)
      CHECK(whole[i] == actions[n - 3 + i]);
   auto publish = publishActions(AccountNumber{"app"}, plan.id);
   CHECK(publish.size() == 2);
   for (std::size_t i = 0; i < publish.size(); ++i)
      CHECK(publish[i] == actions[n - 2 + i]);
   auto [hash, depth, children] = psio::from_pssz<
       std::tuple<Checksum256, std::uint8_t, std::vector<Checksum256>>>(actions[2].rawData);
   CHECK(Cid{codecDagPb, hash} == fileLink(big).first);
   CHECK(depth == 1);
   CHECK(children.size() == 2);
}
