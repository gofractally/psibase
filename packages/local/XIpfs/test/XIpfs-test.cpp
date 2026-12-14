// x-ipfs: files stored by content id in the node's file store, and files and
// directories served from them. The content ids used here are the ones the IPFS tools give the
// same bytes (CIDv1, sha2-256, raw leaves).
#include <services/local/IpfsFormat.hpp>
#include <services/local/XIpfs.hpp>
#include <services/system/Accounts.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>

using namespace psibase;
using namespace LocalService;
using namespace LocalService::ipfs;

namespace
{
   struct Bytes
   {
      static std::string contentType() { return "application/octet-stream"; }
      std::vector<char>  body() const { return value; }
      std::vector<char>  value;
   };

   std::vector<char> chars(std::string_view s)
   {
      return {s.begin(), s.end()};
   }

   Cid idOf(std::uint64_t codec, const std::vector<char>& data)
   {
      return Cid{.codec = codec, .digest = sha256(data.data(), data.size())};
   }

   void field(std::vector<unsigned char>& out, unsigned number, std::span<const unsigned char> bytes)
   {
      writeVarint(out, (number << 3) | 2);
      writeVarint(out, bytes.size());
      out.insert(out.end(), bytes.begin(), bytes.end());
   }

   // A dag-pb node as the IPFS tools write it: links first, then the data.
   std::vector<char> node(const std::vector<Link>& links, UnixFsType type)
   {
      std::vector<unsigned char> out;
      for (const auto& link : links)
      {
         std::vector<unsigned char> inner;
         auto                       id = cidBytes(link.cid);
         field(inner, 1, id);
         field(inner, 2,
               {reinterpret_cast<const unsigned char*>(link.name.data()), link.name.size()});
         writeVarint(inner, (3 << 3) | 0);
         writeVarint(inner, link.size);
         field(out, 2, inner);
      }
      std::vector<unsigned char> fs;
      writeVarint(fs, (1 << 3) | 0);
      writeVarint(fs, static_cast<std::uint64_t>(type));
      field(out, 1, fs);
      return {out.begin(), out.end()};
   }

   // What a link of a file node is told about what is under it
   struct Under
   {
      Cid           cid;
      std::uint64_t size;   // bytes of the file
      std::uint64_t tsize;  // bytes of every block, the nodes included
   };

   Under part(const std::vector<char>& data)
   {
      return {idOf(codecRaw, data), data.size(), data.size()};
   }

   // A file node as the IPFS tools write it: each link (its id, an empty
   // name, the size of all under it), then the file's size and the size of
   // the file under each link.
   std::vector<char> fileNode(const std::vector<Under>& links,
                              std::optional<std::uint64_t> statedSize = {})
   {
      std::vector<unsigned char> out;
      std::uint64_t              size = 0;
      for (const auto& link : links)
      {
         std::vector<unsigned char> inner;
         auto                       id = cidBytes(link.cid);
         field(inner, 1, id);
         field(inner, 2, {});
         writeVarint(inner, (3 << 3) | 0);
         writeVarint(inner, link.tsize);
         field(out, 2, inner);
         size += link.size;
      }
      std::vector<unsigned char> fs;
      writeVarint(fs, (1 << 3) | 0);
      writeVarint(fs, static_cast<std::uint64_t>(UnixFsType::file));
      writeVarint(fs, (3 << 3) | 0);
      writeVarint(fs, statedSize.value_or(size));
      for (const auto& link : links)
      {
         writeVarint(fs, (4 << 3) | 0);
         writeVarint(fs, link.size);
      }
      field(out, 1, fs);
      return {out.begin(), out.end()};
   }

   Under under(const std::vector<Under>& links, const std::vector<char>& bytes)
   {
      Under out{idOf(codecDagPb, bytes), 0, bytes.size()};
      for (const auto& link : links)
      {
         out.size += link.size;
         out.tsize += link.tsize;
      }
      return out;
   }

   // The inputs of packages/user/Ipfs/vectors/vectors.json
   std::vector<char> pattern(std::uint64_t offset, std::size_t size)
   {
      std::vector<char> out(size);
      for (std::size_t i = 0; i < size; ++i)
         out[i] = static_cast<char>((static_cast<std::uint32_t>(offset + i) * 2654435761u) >> 24);
      return out;
   }

   struct Store
   {
      DefaultTestChain t;
      auto             client() { return t.http(XIpfs::service); }
      HttpStatus       put(const Cid& cid, const std::vector<char>& data)
      {
         return client().put<HttpReply>("/block/" + cidToString(cid), Bytes{data}).status;
      }
      Cid add(std::uint64_t codec, const std::vector<char>& data)
      {
         auto cid = idOf(codec, data);
         REQUIRE(put(cid, data) == HttpStatus::created);
         return cid;
      }
      HttpReply get(const std::string& path) { return client().get<HttpReply>(path); }
      std::string header(const HttpReply& reply, std::string_view name)
      {
         for (const auto& h : reply.headers)
            if (h.matches(name))
               return h.value;
         return {};
      }
   };
}  // namespace

TEST_CASE("x-ipfs: content ids match the IPFS tools")
{
   // `echo "hello world" | ipfs add --cid-version=1 --raw-leaves`
   auto hello = idOf(codecRaw, chars("hello world\n"));
   CHECK(cidToString(hello) == "bafkreifjjcie6lypi6ny7amxnfftagclbuxndqonfipmb64f2km2devei4");
   // The empty directory
   auto empty = idOf(codecDagPb, node({}, UnixFsType::directory));
   CHECK(cidToString(empty) == "bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354");

   CHECK(parseCid(cidToString(hello)) == hello);
   CHECK(parseCid(cidToString(empty)) == empty);
   // Not ours: version 0, upper case, another base, trailing bits, wrong length
   CHECK(!parseCid("QmUNLLsPACCz1vLxQVkXqqLX5R1X345qqfHbsf67hvA3Nn"));
   CHECK(!parseCid("BAFKREIFJJCIE6LYPI6NY7AMXNFFTAGCLBUXNDQONFIPMB64F2KM2DEVEI4"));
   CHECK(!parseCid("bafkreifjjcie6lypi6ny7amxnfftagclbuxndqonfipmb64f2km2devei5"));
   CHECK(!parseCid("bafkreifjjcie6lypi6ny7amxnfftagclbuxndqonfipmb64f2km2devei"));
   CHECK(!parseCid(""));
}

TEST_CASE("x-ipfs: a block is stored only under the id of its bytes")
{
   Store s;
   auto  data = chars("hello world\n");
   auto  cid  = idOf(codecRaw, data);

   CHECK(s.get("/block/" + cidToString(cid)).status == HttpStatus::notFound);
   CHECK(s.put(cid, chars("something else")) == HttpStatus::badRequest);
   CHECK(s.get("/block/" + cidToString(cid)).status == HttpStatus::notFound);
   CHECK(s.put(cid, data) == HttpStatus::created);
   // Again: already here, nothing changes
   CHECK(s.put(cid, data) == HttpStatus::ok);

   auto reply = s.get("/block/" + cidToString(cid));
   CHECK(reply.status == HttpStatus::ok);
   CHECK(reply.body == data);
   CHECK(s.header(reply, "cache-control").find("immutable") != std::string::npos);

   CHECK(s.client().put<HttpReply>("/block/not-a-cid", Bytes{data}).status ==
         HttpStatus::badRequest);
   // A block that says it is a node has to be one
   auto junk = chars("\xff\xff\xff");
   CHECK(s.put(idOf(codecDagPb, junk), junk) == HttpStatus::badRequest);
   // A file larger than one part does not go in as one block
   std::vector<char> big(XIpfs::partSize + 1, 'x');
   CHECK(s.put(idOf(codecRaw, big), big) == HttpStatus::contentTooLarge);
}

TEST_CASE("x-ipfs: a larger file is uploaded in parts, in order, each checked")
{
   Store             s;
   std::vector<char> partA(XIpfs::partSize, 'a');
   auto              partB = chars("tail");
   auto              idA   = idOf(codecRaw, partA);
   auto              idB   = idOf(codecRaw, partB);
   auto              root  = node({{idA, "", partA.size()}, {idB, "", partB.size()}}, UnixFsType::file);
   auto              cid   = idOf(codecDagPb, root);
   auto              base  = "/file/" + cidToString(cid);
   auto part = [&](unsigned i, const std::vector<char>& data)
   { return s.client().put<HttpReply>(base + "/" + std::to_string(i), Bytes{data}); };
   auto textOf = [](const HttpReply& r) { return std::string(r.body.begin(), r.body.end()); };

   // Nothing can be said about a file whose list of parts is not here
   CHECK(s.get(base).status == HttpStatus::notFound);
   CHECK(part(0, partA).status == HttpStatus::notFound);
   CHECK(s.put(cid, root) == HttpStatus::created);
   CHECK(textOf(s.get(base)) == "0");
   CHECK(s.get("/ipfs/" + cidToString(cid)).status == HttpStatus::notFound);

   // Out of order, and wrong bytes
   auto reply = part(1, partB);
   CHECK(reply.status == HttpStatus::conflict);
   CHECK(textOf(reply) == "0");
   CHECK(part(0, std::vector<char>(XIpfs::partSize, 'b')).status == HttpStatus::badRequest);
   CHECK(part(0, chars("short")).status == HttpStatus::badRequest);
   CHECK(part(2, partB).status == HttpStatus::badRequest);
   CHECK(textOf(s.get(base)) == "0");

   reply = part(0, partA);
   CHECK(reply.status == HttpStatus::ok);
   CHECK(textOf(reply) == "1");
   CHECK(textOf(s.get(base)) == "1");
   // The same part again is not the next one
   CHECK(part(0, partA).status == HttpStatus::conflict);
   // Not served until it is whole
   CHECK(s.get("/ipfs/" + cidToString(cid)).status == HttpStatus::notFound);

   reply = part(1, partB);
   CHECK(reply.status == HttpStatus::created);
   CHECK(textOf(s.get(base)) == "complete");
   CHECK(part(1, partB).status == HttpStatus::ok);

   reply = s.get("/ipfs/" + cidToString(cid));
   CHECK(reply.status == HttpStatus::ok);
   REQUIRE(reply.body.size() == partA.size() + partB.size());
   CHECK(std::equal(partA.begin(), partA.end(), reply.body.begin()));
   CHECK(std::string(reply.body.end() - 4, reply.body.end()) == "tail");
   CHECK(s.header(reply, "accept-ranges") == "bytes");

   // A range across the two parts
   auto ranged = s.client();
   auto range  = s.t.http(XIpfs::service, {{"Range", "bytes=1048574-1048577"}})
                    .get<HttpReply>("/ipfs/" + cidToString(cid));
   CHECK(range.status == HttpStatus::partialContent);
   CHECK(std::string(range.body.begin(), range.body.end()) == "aata");
   CHECK(s.header(range, "content-range") == "bytes 1048574-1048577/1048580");
   range = s.t.http(XIpfs::service, {{"Range", "bytes=-4"}})
              .get<HttpReply>("/ipfs/" + cidToString(cid));
   CHECK(std::string(range.body.begin(), range.body.end()) == "tail");

   // Parts of another size are not this node's layout
   std::vector<char> quarter(262144, 'q');
   auto              idQ = idOf(codecRaw, quarter);
   auto other = node({{idQ, "", quarter.size()}, {idQ, "", quarter.size()}}, UnixFsType::file);
   CHECK(s.put(idOf(codecDagPb, other), other) == HttpStatus::badRequest);
}

TEST_CASE("x-ipfs: files and directories are served from the file store")
{
   Store s;
   auto  hello = s.add(codecRaw, chars("hello world\n"));

   // A file by itself
   auto reply = s.get("/ipfs/" + cidToString(hello));
   CHECK(reply.status == HttpStatus::ok);
   CHECK(reply.body == chars("hello world\n"));

   // Directories
   auto page = s.add(codecRaw, chars("<html>index</html>"));
   auto sub  = s.add(codecDagPb,
                     node({{hello, "copy.txt", 12}, {page, "index.html", 18}},
                          UnixFsType::directory));
   auto root = s.add(codecDagPb,
                     node({{hello, "hello.txt", 12}, {sub, "sub", 0}}, UnixFsType::directory));
   auto base = "/ipfs/" + cidToString(root);

   reply = s.get(base + "/hello.txt");
   CHECK(reply.status == HttpStatus::ok);
   CHECK(reply.body == chars("hello world\n"));
   CHECK(reply.contentType == "text/plain");
   CHECK(s.header(reply, "cache-control") == "public, max-age=31536000, immutable");
   CHECK(s.header(reply, "access-control-allow-origin") == "*");
   // The header that asks the node to send the file does not reach the client
   CHECK(s.header(reply, "x-psibase-send-file").empty());

   CHECK(s.get(base + "/sub/copy.txt").body == chars("hello world\n"));
   // A directory stands for its index.html
   reply = s.get(base + "/sub/");
   CHECK(reply.body == chars("<html>index</html>"));
   CHECK(reply.contentType == "text/html");
   CHECK(s.get(base + "/sub").body == chars("<html>index</html>"));

   CHECK(s.get(base + "/missing.txt").status == HttpStatus::notFound);
   CHECK(s.get(base + "/hello.txt/more").status == HttpStatus::notFound);
   CHECK(s.get(base).status == HttpStatus::notFound);  // no index.html at the top
   CHECK(s.get("/ipfs/nonsense").status == HttpStatus::badRequest);

   // A directory whose entry was never uploaded says which block is missing
   auto absent = idOf(codecRaw, chars("never uploaded"));
   auto holey  = s.add(codecDagPb, node({{absent, "gone.txt", 14}}, UnixFsType::directory));
   reply       = s.get("/ipfs/" + cidToString(holey) + "/gone.txt");
   CHECK(reply.status == HttpStatus::notFound);
   CHECK(std::string(reply.body.begin(), reply.body.end()).find(cidToString(absent)) !=
         std::string::npos);
}

// The ids here are those of packages/user/Ipfs/vectors (vectors.json, deep.json), which two
// IPFS implementations computed; vectors/xipfs-check.py fails if they are not there.
TEST_CASE("x-ipfs: a file of more than 1024 parts is the tree the IPFS tools build")
{
   Store s;
   // 1025 MiB of the vectors' pattern: a root over a node of 1024 parts and a node of one
   const std::size_t  count = 1025;
   std::vector<Under> parts;
   for (std::size_t i = 0; i < count; ++i)
      parts.push_back(part(pattern(i * XIpfs::partSize, XIpfs::partSize)));
   std::vector<Under> firstLinks(parts.begin(), parts.begin() + 1024);
   std::vector<Under> lastLinks(parts.begin() + 1024, parts.end());
   auto               firstNode = fileNode(firstLinks);
   auto               lastNode  = fileNode(lastLinks);
   std::vector<Under> rootLinks{under(firstLinks, firstNode), under(lastLinks, lastNode)};
   auto               root = fileNode(rootLinks);
   auto               cid  = idOf(codecDagPb, root);
   CHECK(cidToString(cid) == "bafybeiglr6g7k36bgguxa2t4767oyxd5m2wbsm5u7ca5ufymvxsuqo3vmm");

   auto base   = "/file/" + cidToString(cid);
   auto textOf = [](const HttpReply& r) { return std::string(r.body.begin(), r.body.end()); };
   auto put    = [&](std::size_t i)
   {
      return s.client().put<HttpReply>(base + "/" + std::to_string(i),
                                       Bytes{pattern(i * XIpfs::partSize, XIpfs::partSize)});
   };

   // From the bottom up: a node is not taken before the nodes it links
   CHECK(s.put(cid, root) == HttpStatus::badRequest);
   CHECK(s.put(rootLinks[0].cid, firstNode) == HttpStatus::created);
   CHECK(s.put(cid, root) == HttpStatus::badRequest);
   CHECK(s.put(rootLinks[1].cid, lastNode) == HttpStatus::created);

   // Nodes that are not the tools' tree
   {
      // the node that is not full is not the last
      std::vector<Under> swapped{rootLinks[1], rootLinks[0]};
      auto               bad = fileNode(swapped);
      CHECK(s.put(idOf(codecDagPb, bad), bad) == HttpStatus::badRequest);
      // a size that is not the size of what is under the node
      bad = fileNode(rootLinks, 1025 * XIpfs::partSize + 1);
      CHECK(s.put(idOf(codecDagPb, bad), bad) == HttpStatus::badRequest);
      // parts and nodes under one node
      std::vector<Under> mixed{rootLinks[0], parts[1024]};
      bad = fileNode(mixed);
      CHECK(s.put(idOf(codecDagPb, bad), bad) == HttpStatus::badRequest);
      // more than 1024 nodes under a node
      std::vector<Under> many(1025, rootLinks[0]);
      bad = fileNode(many);
      CHECK(s.put(idOf(codecDagPb, bad), bad) == HttpStatus::badRequest);
   }

   CHECK(s.put(cid, root) == HttpStatus::created);
   CHECK(textOf(s.get(base)) == "0");
   CHECK(put(1).status == HttpStatus::conflict);
   CHECK(put(1025).status == HttpStatus::badRequest);
   for (std::size_t i = 0; i < count; ++i)
   {
      auto reply = put(i);
      REQUIRE(reply.status == (i + 1 == count ? HttpStatus::created : HttpStatus::ok));
      if (i == 1023)
      {
         // the part after the last of the first node is the first of the second
         CHECK(textOf(reply) == "1024");
         CHECK(s.client()
                   .put<HttpReply>(base + "/1024", Bytes{pattern(0, XIpfs::partSize)})
                   .status == HttpStatus::badRequest);
         CHECK(s.get("/ipfs/" + cidToString(cid)).status == HttpStatus::notFound);
      }
   }
   CHECK(textOf(s.get(base)) == "complete");

   // Served as one file; a range across the two nodes
   const std::uint64_t edge = 1024 * XIpfs::partSize;
   auto range = s.t.http(XIpfs::service, {{"Range", "bytes=" + std::to_string(edge - 2) + "-" +
                                                        std::to_string(edge + 1)}})
                    .get<HttpReply>("/ipfs/" + cidToString(cid));
   CHECK(range.status == HttpStatus::partialContent);
   CHECK(range.body == pattern(edge - 2, 4));
   CHECK(s.header(range, "content-range") ==
         "bytes " + std::to_string(edge - 2) + "-" + std::to_string(edge + 1) + "/1074790400");

   // One node that links all 1025 parts is another id for the same file: not taken,
   // and the reply says why
   auto flat      = fileNode(parts);
   auto flatReply = s.client().put<HttpReply>("/block/" + cidToString(idOf(codecDagPb, flat)),
                                              Bytes{flat});
   CHECK(flatReply.status == HttpStatus::badRequest);
   CHECK(textOf(flatReply).find("at most 1024 links") != std::string::npos);
   CHECK(s.get("/file/" + cidToString(idOf(codecDagPb, flat))).status == HttpStatus::notFound);
   // 1024 are one node
   auto most = fileNode(firstLinks);
   CHECK(s.put(idOf(codecDagPb, most), most) == HttpStatus::ok);
}

TEST_CASE("x-ipfs: a tree of three levels, and no more than four")
{
   Store s;
   // 1024 x 1024 + 1 parts of zeros: every full node of a level is the same block
   std::vector<char>  zeros(XIpfs::partSize, 0);
   auto               chunk = part(zeros);
   std::vector<Under> links(1024, chunk);
   auto               full1Bytes = fileNode(links);
   auto               full1      = under(links, full1Bytes);
   std::vector<Under> oneLink{chunk};
   auto               one1Bytes = fileNode(oneLink);
   auto               one1      = under(oneLink, one1Bytes);
   std::vector<Under> full2Links(1024, full1);
   auto               full2Bytes = fileNode(full2Links);
   auto               full2      = under(full2Links, full2Bytes);
   std::vector<Under> one2Links{one1};
   auto               one2Bytes = fileNode(one2Links);
   auto               one2      = under(one2Links, one2Bytes);
   std::vector<Under> rootLinks{full2, one2};
   auto               root = fileNode(rootLinks);
   auto               cid  = idOf(codecDagPb, root);
   CHECK(cidToString(cid) == "bafybeihridvrm2nvexia4tedgnkw5k4bb3k56ee5v4g62s32fec2j3jodi");

   CHECK(s.put(full1.cid, full1Bytes) == HttpStatus::created);
   CHECK(s.put(one1.cid, one1Bytes) == HttpStatus::created);
   CHECK(s.put(full2.cid, full2Bytes) == HttpStatus::created);
   CHECK(s.put(one2.cid, one2Bytes) == HttpStatus::created);
   CHECK(s.put(cid, root) == HttpStatus::created);

   auto base   = "/file/" + cidToString(cid);
   auto textOf = [](const HttpReply& r) { return std::string(r.body.begin(), r.body.end()); };
   CHECK(textOf(s.get(base)) == "0");
   // parts are found through the levels: the last one, and none after it
   CHECK(s.client().put<HttpReply>(base + "/1048576", Bytes{zeros}).status == HttpStatus::conflict);
   CHECK(s.client().put<HttpReply>(base + "/1048577", Bytes{zeros}).status == HttpStatus::badRequest);
   auto reply = s.client().put<HttpReply>(base + "/0", Bytes{zeros});
   CHECK(reply.status == HttpStatus::ok);
   CHECK(textOf(reply) == "1");
   CHECK(s.client().put<HttpReply>(base + "/1", Bytes{std::vector<char>(XIpfs::partSize, 1)}).status ==
         HttpStatus::badRequest);

   // Four levels are taken, five are not
   std::vector<Under> full3Links(1024, full2);
   auto               full3Bytes = fileNode(full3Links);
   auto               full3      = under(full3Links, full3Bytes);
   CHECK(s.put(full3.cid, full3Bytes) == HttpStatus::created);
   std::vector<Under> full4Links(1024, full3);
   auto               full4Bytes = fileNode(full4Links);
   auto               full4      = under(full4Links, full4Bytes);
   CHECK(s.put(full4.cid, full4Bytes) == HttpStatus::created);
   std::vector<Under> fiveLinks{full4};
   auto               five = fileNode(fiveLinks);
   CHECK(s.put(idOf(codecDagPb, five), five) == HttpStatus::badRequest);
}

TEST_CASE("x-ipfs: what it serves never runs as a page of the node's host")
{
   // Anybody's bytes are served here under a host of the node, and a file
   // named .html is answered as text/html. Every answer says that a
   // browser is to give it no origin and run nothing of it, and that its
   // type is the one stated.
   Store s;
   auto  page = s.add(codecRaw, chars("<html><script>fetch('/')</script></html>"));
   auto  root = s.add(codecDagPb, node({{page, "index.html", 40}}, UnixFsType::directory));
   auto  absent = idOf(codecRaw, chars("never uploaded"));
   // (The fault: a stored page acting with the origin of a host of the
   // node, whose pages a browser treats as the admin page's own site.)
   for (auto path : {"/ipfs/" + cidToString(root), "/ipfs/" + cidToString(root) + "/index.html",
                     "/ipfs/" + cidToString(page), "/block/" + cidToString(page),
                     "/block/" + cidToString(root), "/ipfs/" + cidToString(absent),
                     "/block/" + cidToString(absent), std::string{"/ipfs/not-an-id"}})
   {
      INFO(path);
      auto reply = s.get(path);
      CHECK(s.header(reply, "content-security-policy") == "sandbox");
      CHECK(s.header(reply, "x-content-type-options") == "nosniff");
   }
   CHECK(s.get("/ipfs/" + cidToString(root)).contentType == "text/html");
}

TEST_CASE("x-ipfs: the node's administrator stores, and nobody else until storing is charged for")
{
   Store s;
   auto  data  = chars("an account's own file");
   auto  cid   = idOf(codecRaw, data);
   auto  alice = s.t.addAccount("alice");
   auto  token = s.t.login(alice, SystemService::Accounts::service);
   auto  put   = [&](std::vector<HttpHeader> headers)
   {
      return s.t.http(HttpRequest{.host        = "x-ipfs.psibase.io",
                                  .method      = "PUT",
                                  .target      = "/block/" + cidToString(cid),
                                  .contentType = "application/octet-stream",
                                  .headers     = std::move(headers),
                                  .body        = data});
   };
   // From elsewhere (not the node's own connection)
   const HttpHeader remote{"X-Forwarded-For", "203.0.113.9"};
   CHECK(put({remote}).status == HttpStatus::unauthorized);
   // (The fault: any account that is signed in filling the node's disk:
   // what is stored is not counted against anybody, and nothing is charged.)
   CHECK(put({remote, {"Authorization", "Bearer " + token}}).status == HttpStatus::unauthorized);
   CHECK(s.get("/block/" + cidToString(cid)).status == HttpStatus::notFound);
   // The same for a part of a larger file
   {
      std::vector<char> first(XIpfs::partSize, 'a');
      auto              tail = chars("tail");
      auto              fileRoot =
          node({{idOf(codecRaw, first), "", first.size()}, {idOf(codecRaw, tail), "", tail.size()}},
               UnixFsType::file);
      auto rootCid = s.add(codecDagPb, fileRoot);
      auto reply   = s.t.http(HttpRequest{.host        = "x-ipfs.psibase.io",
                                          .method      = "PUT",
                                          .target      = "/file/" + cidToString(rootCid) + "/0",
                                          .contentType = "application/octet-stream",
                                          .headers = {remote, {"Authorization", "Bearer " + token}},
                                          .body        = first});
      CHECK(reply.status == HttpStatus::unauthorized);
   }
   // The administrator (a test node's own connection)
   CHECK(put({}).status == HttpStatus::created);
   // Reading is anybody's, as before
   CHECK(s.t.http(HttpRequest{.host    = "x-ipfs.psibase.io",
                              .method  = "GET",
                              .target  = "/block/" + cidToString(cid),
                              .headers = {remote}})
             .status == HttpStatus::ok);
}
