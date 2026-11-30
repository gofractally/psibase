#include <services/local/XIpfs.hpp>

#include <psibase/dispatch.hpp>
#include <services/local/IpfsFormat.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/XKeys.hpp>
#include <services/local/XTimer.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/RTransact.hpp>
#include <services/user/Ipfs.hpp>

#include <charconv>

using namespace psibase;
using namespace LocalService;
using namespace LocalService::ipfs;
using SystemService::RTransact;

namespace
{
   // --- the node's file store, as this service uses it -------------------
   //
   // Names: "f" + hash is a file's bytes, "n" + hash a node as uploaded,
   // "p" + hash a file while it is being written. The hash is the digest in
   // the content id.

   std::string nameOf(char kind, const Checksum256& digest)
   {
      static constexpr char hex[] = "0123456789abcdef";
      std::string           out(1, kind);
      for (unsigned char b : digest)
      {
         out += hex[b >> 4];
         out += hex[b & 15];
      }
      return out;
   }

   std::optional<std::uint64_t> fileSize(const std::string& name, bool pending = false)
   {
      auto n = raw::fileSize(name.data(), name.size(), pending);
      if (n == 0xffffffffu)
         return std::nullopt;
      auto          bytes = getResult(n);
      std::uint64_t size  = 0;
      for (int i = 0; i < 8 && i < static_cast<int>(bytes.size()); ++i)
         size |= std::uint64_t(static_cast<unsigned char>(bytes[i])) << (8 * i);
      return size;
   }

   std::optional<std::vector<char>> fileRead(const std::string& name,
                                             std::uint64_t      offset,
                                             std::uint32_t      length)
   {
      auto n = raw::fileRead(name.data(), name.size(), offset, length);
      if (n == 0xffffffffu)
         return std::nullopt;
      return getResult(n);
   }

   bool fileAppend(const std::string& name, const std::vector<char>& data)
   {
      return raw::fileAppend(name.data(), name.size(), data.data(), data.size()) == 0;
   }

   bool fileCommit(const std::string& pending, const std::string& name)
   {
      return raw::fileCommit(pending.data(), pending.size(), name.data(), name.size()) == 0;
   }

   // --- replies ------------------------------------------------------------

   // Content here is public and never changes, so any page may read it.
   std::vector<HttpHeader> publicHeaders()
   {
      return {{"Access-Control-Allow-Origin", "*"},
              {"Access-Control-Allow-Methods", "GET, HEAD, PUT, POST, DELETE, OPTIONS"},
              {"Access-Control-Allow-Headers", "Authorization, Content-Type, Range"},
              {"Access-Control-Expose-Headers", "Content-Range, Accept-Ranges, ETag"}};
   }

   HttpReply text(HttpStatus status, std::string_view message)
   {
      return HttpReply{.status      = status,
                       .contentType = "text/plain",
                       .body        = std::vector(message.begin(), message.end()),
                       .headers     = publicHeaders()};
   }

   ByteView bytesOf(const std::vector<char>& v)
   {
      return {reinterpret_cast<const unsigned char*>(v.data()), v.size()};
   }

   std::string_view contentTypeOf(std::string_view name)
   {
      auto dot = name.rfind('.');
      auto ext = dot == std::string_view::npos ? std::string_view{} : name.substr(dot + 1);
      static constexpr std::pair<std::string_view, std::string_view> types[] = {
          {"html", "text/html"},      {"js", "text/javascript"},  {"mjs", "text/javascript"},
          {"css", "text/css"},        {"json", "application/json"}, {"wasm", "application/wasm"},
          {"svg", "image/svg+xml"},   {"png", "image/png"},       {"jpg", "image/jpeg"},
          {"jpeg", "image/jpeg"},     {"ico", "image/x-icon"},    {"txt", "text/plain"},
          {"map", "application/json"}, {"woff2", "font/woff2"},
      };
      for (const auto& [e, type] : types)
         if (e == ext)
            return type;
      return "application/octet-stream";
   }

   // What a content id names cannot change: a reply may be kept for ever.
   void immutableHeaders(std::vector<HttpHeader>& headers, const Cid& cid)
   {
      headers.push_back({"Cache-Control", "public, max-age=31536000, immutable"});
      headers.push_back({"ETag", "\"" + cidToString(cid) + "\""});
   }

   // One range, "bytes=a-b", "bytes=a-" or "bytes=-n". Anything else is
   // answered with the whole file, which a client must accept.
   struct Range
   {
      std::uint64_t offset;
      std::uint64_t length;
   };
   std::optional<Range> rangeOf(const HttpRequest& req, std::uint64_t size)
   {
      auto header = req.getHeader("range");
      if (!header || !header->starts_with("bytes=") || header->find(',') != std::string_view::npos)
         return std::nullopt;
      auto spec = header->substr(6);
      auto dash = spec.find('-');
      if (dash == std::string_view::npos)
         return std::nullopt;
      auto number = [](std::string_view s) -> std::optional<std::uint64_t>
      {
         std::uint64_t v{};
         auto [end, ec] = std::from_chars(s.data(), s.data() + s.size(), v);
         if (s.empty() || ec != std::errc{} || end != s.data() + s.size())
            return std::nullopt;
         return v;
      };
      auto first = number(spec.substr(0, dash));
      auto last  = number(spec.substr(dash + 1));
      if (!first && last)  // the final n bytes
      {
         auto n = std::min(*last, size);
         return Range{size - n, n};
      }
      if (!first || *first >= size)
         return std::nullopt;
      auto end = last ? std::min(*last, size - 1) : size - 1;
      if (end < *first)
         return std::nullopt;
      return Range{*first, end - *first + 1};
   }

   // `?filename=report.pdf` on a file's address says what to call it, as on
   // IPFS gateways. A content id says nothing about what kind of file it
   // is, so this is how a link gets a type a browser can show.
   struct NameQuery
   {
      std::string filename;
      PSIO_REFLECT(NameQuery, attr(filename, utf8))
   };

   // The type for a name the requester chose. Only kinds a browser shows
   // without running anything: a page or script under this service's
   // address could act as whoever opens the link.
   std::string_view shownTypeOf(std::string_view name)
   {
      auto dot = name.rfind('.');
      auto ext = dot == std::string_view::npos ? std::string_view{} : name.substr(dot + 1);
      static constexpr std::pair<std::string_view, std::string_view> types[] = {
          {"png", "image/png"},   {"jpg", "image/jpeg"},  {"jpeg", "image/jpeg"},
          {"gif", "image/gif"},   {"webp", "image/webp"}, {"avif", "image/avif"},
          {"mp4", "video/mp4"},   {"webm", "video/webm"}, {"mov", "video/quicktime"},
          {"mp3", "audio/mpeg"},  {"wav", "audio/wav"},   {"ogg", "audio/ogg"},
          {"m4a", "audio/mp4"},   {"pdf", "application/pdf"},
          {"txt", "text/plain"},  {"md", "text/plain"},   {"csv", "text/plain"},
          {"log", "text/plain"},  {"json", "application/json"},
      };
      for (const auto& [e, type] : types)
         if (e.size() == ext.size() &&
             std::equal(e.begin(), e.end(), ext.begin(),
                        [](char a, char b) { return a == (b >= 'A' && b <= 'Z' ? b + 32 : b); }))
            return type;
      return "application/octet-stream";
   }

   // The reply that has the node send (part of) one of this service's files.
   HttpReply sendFile(const HttpRequest& req,
                      const std::string& name,
                      std::uint64_t      size,
                      std::string_view   contentType,
                      const Cid&         cid)
   {
      auto headers = publicHeaders();
      immutableHeaders(headers, cid);
      headers.push_back({"Accept-Ranges", "bytes"});
      auto  range  = rangeOf(req, size);
      auto  offset = range ? range->offset : 0;
      auto  length = range ? range->length : size;
      HttpReply reply{.status      = range ? HttpStatus::partialContent : HttpStatus::ok,
                      .contentType = std::string{contentType}};
      if (range)
         headers.push_back({"Content-Range", "bytes " + std::to_string(offset) + "-" +
                                                 std::to_string(offset + length - 1) + "/" +
                                                 std::to_string(size)});
      // HEAD: the headers of the same reply, and no bytes
      if (req.method != "HEAD")
         headers.push_back({std::string{sendFileHeader}, name + ";" + std::to_string(offset) + ";" +
                                                             std::to_string(length)});
      reply.headers = std::move(headers);
      return reply;
   }

   // --- what is stored -----------------------------------------------------

   std::optional<std::vector<char>> loadNode(const Cid& cid)
   {
      return fileRead(nameOf('n', cid.digest), 0, XIpfs::maxNodeSize);
   }

   // A larger file's root node: its parts, each `partSize` but the last.
   struct Parts
   {
      std::vector<Link> links;
      std::uint64_t     size = 0;
   };
   std::optional<Parts> partsOf(const Node& node, const UnixFs& fs)
   {
      if (fs.type != UnixFsType::file || node.links.empty())
         return std::nullopt;
      Parts parts{.links = node.links};
      for (std::size_t i = 0; i < parts.links.size(); ++i)
      {
         const auto& link = parts.links[i];
         bool        last = i + 1 == parts.links.size();
         if (link.cid.codec != codecRaw || link.size == 0 || link.size > XIpfs::partSize ||
             (!last && link.size != XIpfs::partSize))
            return std::nullopt;
         parts.size += link.size;
      }
      return parts;
   }

   // Whether this node will take the bytes of `cid`, a file of `size` bytes.
   //
   // A file is taken when an account has pinned it on chain (the `ipfs`
   // service) and stated the size the file really has. Who sends the bytes
   // does not matter: they are checked against the content id, so nobody
   // can send anything but the file that was pinned. Stating a smaller size
   // than the file has gets it refused here, so it buys nothing.
   //
   // The node's administrator may store anything, pinned or not; that is
   // also how a node whose chain has not been started is filled.
   //
   // Returns why not, or nothing if the file is taken.
   std::optional<HttpReply> refusal(const HttpRequest&           req,
                                    std::optional<std::int32_t>  socket,
                                    const Cid&                   cid,
                                    std::optional<std::uint64_t> size)
   {
      if (!to<XAdmin>().checkAuth(req, socket))
         return std::nullopt;
      if (!size)
         return text(HttpStatus::forbidden,
                     "Only files can be pinned, and this node stores only what is pinned.");
      if (!to<SystemService::Accounts>().getAccount(UserService::Ipfs::service))
         return text(HttpStatus::forbidden, "This network has no pin service.");
      auto pinned = to<UserService::Ipfs>().heldSize(cidToString(cid));
      if (!pinned)
         return text(HttpStatus::forbidden,
                     "Pin this file first: this node stores only what an account has pinned.");
      if (*pinned != *size)
         return text(HttpStatus::conflict, "This file is pinned as " + std::to_string(*pinned) +
                                               " bytes, but it has " + std::to_string(*size) + ".");
      return std::nullopt;
   }

   // Writes a whole small file under `name` if it is not there yet.
   bool storeWhole(const std::string& name, const Checksum256& digest, const std::vector<char>& data)
   {
      if (fileSize(name))
         return true;
      auto pending = nameOf('p', digest);
      // What an interrupted attempt left behind is not continued.
      raw::fileRemove(pending.data(), pending.size(), 1);
      return fileAppend(pending, data) && fileCommit(pending, name);
   }

   std::optional<HttpReply> serveBlock(const HttpRequest&          req,
                                       std::optional<std::int32_t> socket,
                                       std::string_view            id)
   {
      auto cid = parseCid(id);
      if (!cid)
         return text(HttpStatus::badRequest, "not a content id this node stores");
      auto name = nameOf(cid->codec == codecRaw ? 'f' : 'n', cid->digest);
      if (req.method == "GET" || req.method == "HEAD")
      {
         auto size = fileSize(name);
         if (!size)
            return text(HttpStatus::notFound, "no such block");
         return sendFile(req, name, *size, "application/vnd.ipld.raw", *cid);
      }
      if (req.method != "PUT")
         return HttpReply::methodNotAllowed(req);

      auto limit = cid->codec == codecRaw ? XIpfs::partSize : XIpfs::maxNodeSize;
      if (req.body.size() > limit)
         return text(HttpStatus::contentTooLarge,
                     cid->codec == codecRaw
                         ? "a file larger than one part is uploaded as its root node and its parts"
                         : "a node is at most 2 MiB");
      if (sha256(req.body.data(), req.body.size()) != cid->digest)
         return text(HttpStatus::badRequest, "the bytes do not match the content id");
      // The size of the file this block is, or stands for; nothing for a
      // directory, which cannot be pinned yet.
      std::optional<std::uint64_t> fileBytes = req.body.size();
      if (cid->codec == codecDagPb)
      {
         // A node has to be one this service can serve from: a directory, a
         // small file, or the list of a larger file's parts.
         auto node = parseDagPb(bytesOf(req.body));
         auto fs   = node ? parseUnixFs(node->data) : std::nullopt;
         if (!fs)
            return text(HttpStatus::badRequest, "not a file or directory node");
         if (fs->type == UnixFsType::hamtShard)
            return text(HttpStatus::badRequest, "very large directories are not supported");
         fileBytes.reset();
         if (fs->type == UnixFsType::file)
         {
            if (node->links.empty())
               fileBytes = fs->data.size();
            else if (auto parts = partsOf(*node, *fs))
               fileBytes = parts->size;
            else
               return text(HttpStatus::badRequest,
                           "this node stores files in parts of exactly 1 MiB (the last may be "
                           "shorter), each a raw block");
         }
      }
      if (auto no = refusal(req, socket, *cid, fileBytes))
         return no;
      bool existed = fileSize(name).has_value();
      if (!existed && !storeWhole(name, cid->digest, req.body))
         return text(HttpStatus::internalServerError, "could not store the block");
      return text(existed ? HttpStatus::ok : HttpStatus::created, cidToString(*cid));
   }

   // The parts of a larger file, in order.
   std::optional<HttpReply> servePart(const HttpRequest&          req,
                                      std::optional<std::int32_t> socket,
                                      std::string_view            rest)
   {
      auto slash = rest.find('/');
      auto cid   = parseCid(rest.substr(0, slash));
      if (!cid || cid->codec != codecDagPb)
         return text(HttpStatus::badRequest, "not the content id of a file in parts");
      auto block = loadNode(*cid);
      if (!block)
         return text(HttpStatus::notFound, "upload the file's root node first");
      auto node  = parseDagPb(bytesOf(*block));
      auto fs    = node ? parseUnixFs(node->data) : std::nullopt;
      auto parts = fs ? partsOf(*node, *fs) : std::nullopt;
      if (!parts)
         return text(HttpStatus::badRequest, "not a file in parts");

      auto final_  = nameOf('f', cid->digest);
      auto pending = nameOf('p', cid->digest);
      auto done    = fileSize(final_).has_value();
      auto have    = done ? parts->size : fileSize(pending, true).value_or(0);
      // Whole parts only: a part that was cut short is written again.
      auto next = static_cast<std::size_t>(have / XIpfs::partSize);

      if (slash == std::string_view::npos)
      {
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         return text(HttpStatus::ok, done ? "complete" : std::to_string(next));
      }
      if (req.method != "PUT")
         return HttpReply::methodNotAllowed(req);
      if (done)
         return text(HttpStatus::ok, "complete");
      if (auto no = refusal(req, socket, *cid, parts->size))
         return no;

      std::size_t index{};
      auto        indexText   = rest.substr(slash + 1);
      auto [end, ec]          = std::from_chars(indexText.data(), indexText.data() + indexText.size(), index);
      if (ec != std::errc{} || end != indexText.data() + indexText.size() ||
          index >= parts->links.size())
         return text(HttpStatus::badRequest, "no such part");
      if (have % XIpfs::partSize != 0)
      {
         // An append that was cut short: start the file again.
         raw::fileRemove(pending.data(), pending.size(), 1);
         next = 0;
      }
      if (index != next)
         return text(HttpStatus::conflict, std::to_string(next));
      const auto& link = parts->links[index];
      if (req.body.size() != link.size ||
          sha256(req.body.data(), req.body.size()) != link.cid.digest)
         return text(HttpStatus::badRequest, "the bytes do not match this part's content id");
      if (!fileAppend(pending, req.body))
         return text(HttpStatus::internalServerError, "could not store the part");
      if (index + 1 == parts->links.size())
      {
         if (!fileCommit(pending, final_))
            return text(HttpStatus::internalServerError, "could not finish the file");
         return text(HttpStatus::created, "complete");
      }
      return text(HttpStatus::ok, std::to_string(index + 1));
   }

   std::optional<HttpReply> serveFile(const HttpRequest& req, std::string_view rest)
   {
      if (req.method != "GET" && req.method != "HEAD")
         return HttpReply::methodNotAllowed(req);
      auto slash = rest.find('/');
      auto cid   = parseCid(rest.substr(0, slash));
      if (!cid)
         return text(HttpStatus::badRequest, "not a content id this node stores");
      auto        path = slash == std::string_view::npos ? std::string_view{} : rest.substr(slash + 1);
      std::string name{rest.substr(0, slash)};
      // The name a link gives a single file (not an entry of a directory,
      // which has its own).
      std::string shownAs = path.empty() ? req.query<NameQuery>().filename : std::string{};
      auto typeOf = [&](std::string_view entry)
      { return shownAs.empty() ? contentTypeOf(entry) : shownTypeOf(shownAs); };

      // Walk down directories, one path segment at a time.
      auto current = *cid;
      while (true)
      {
         if (current.codec == codecRaw)
         {
            if (!path.empty())
               return text(HttpStatus::notFound, "no such file");
            auto file = nameOf('f', current.digest);
            auto size = fileSize(file);
            if (!size)
               return text(HttpStatus::notFound, "missing block " + cidToString(current));
            return sendFile(req, file, *size, typeOf(name), current);
         }
         auto block = loadNode(current);
         if (!block)
            return text(HttpStatus::notFound, "missing block " + cidToString(current));
         auto node = parseDagPb(bytesOf(*block));
         auto fs   = node ? parseUnixFs(node->data) : std::nullopt;
         if (!fs)
            return text(HttpStatus::badRequest, "not a file or directory");
         if (fs->type != UnixFsType::directory)
         {
            if (!path.empty())
               return text(HttpStatus::notFound, "no such file");
            if (node->links.empty())
            {
               // A small file whose bytes are in the node itself
               auto headers = publicHeaders();
               immutableHeaders(headers, current);
               return HttpReply{.contentType = std::string{typeOf(name)},
                                .body        = req.method == "HEAD"
                                                   ? std::vector<char>{}
                                                   : std::vector<char>(fs->data.begin(), fs->data.end()),
                                .headers     = std::move(headers)};
            }
            auto parts = partsOf(*node, *fs);
            auto file  = nameOf('f', current.digest);
            if (!parts || fileSize(file) != parts->size)
               return text(HttpStatus::notFound,
                           "the upload of " + cidToString(current) + " is not complete");
            return sendFile(req, file, parts->size, typeOf(name), current);
         }
         // A directory: the next segment names an entry; with no segment
         // left, its index.html stands for it.
         while (!path.empty() && path.front() == '/')
            path.remove_prefix(1);
         auto        end     = path.find('/');
         auto        segment = path.empty() ? std::string_view{"index.html"} : path.substr(0, end);
         const Link* found   = nullptr;
         for (const auto& link : node->links)
            if (link.name == segment)
               found = &link;
         if (!found)
            return text(HttpStatus::notFound, "no such file");
         name    = std::string{segment};
         current = found->cid;
         path    = (path.empty() || end == std::string_view::npos) ? std::string_view{}
                                                                    : path.substr(end + 1);
      }
   }
}  // namespace

namespace
{
   // --- running a command ---------------------------------------------------
   //
   // POST /run starts a WebAssembly command over a directory in the store
   // and answers with its number; GET /run/<number>?offset=N says how it is
   // doing and returns console output from N; DELETE /run/<number> stops it
   // and removes what it left. The work is done by a process the node
   // starts (psibase-wasi-run); this service only starts it and reports.
   // gofractally/psibase#2320.

   struct RunRequest
   {
      std::string                  wasm;  // content id of the program
      std::string                  root;  // content id of the folder; empty for none
      std::vector<std::string>     args;  // the command line; the first is the name
      std::vector<std::string>     env;   // NAME=VALUE
      std::vector<std::string>     keep;  // globs; empty keeps every change
      std::optional<std::uint64_t> memory;
      std::optional<std::uint64_t> clock;
      std::optional<std::string>   seed;
      std::optional<std::uint64_t> timeLimitMs;
      PSIO_REFLECT(RunRequest,
                   attr(wasm, utf8),
                   attr(root, utf8),
                   args,
                   env,
                   keep,
                   memory,
                   clock,
                   seed,
                   timeLimitMs)
   };

   struct RunStarted
   {
      std::string id;
      PSIO_REFLECT(RunStarted, attr(id, utf8))
   };

   struct RunStatus
   {
      std::string   state;  // running, finished, failed
      std::uint64_t consoleSize = 0;
      std::string   console;  // from the offset asked for
      // When finished: what the runner reported, as JSON text. When failed: why.
      std::string result;
      PSIO_REFLECT(RunStatus, attr(state, utf8), consoleSize, attr(console, utf8), attr(result, utf8))
   };

   struct OffsetQuery
   {
      std::string offset;  // a number, as text
      PSIO_REFLECT(OffsetQuery, attr(offset, utf8))
   };

   template <typename T>
   HttpReply jsonReply(const T& value, HttpStatus status = HttpStatus::ok)
   {
      HttpReply reply{.status = status, .contentType = "application/json", .headers = publicHeaders()};
      reply.headers.push_back({"Cache-Control", "no-store"});
      psio::to_ijson(value, reply.body);
      return reply;
   }

   void pack(std::vector<char>& out, std::string_view value)
   {
      out.insert(out.end(), value.begin(), value.end());
      out.push_back(0);
   }

   bool noZeroBytes(const std::vector<std::string>& values)
   {
      for (const auto& v : values)
         if (v.find('\0') != std::string::npos)
            return false;
      return true;
   }

   std::optional<HttpReply> serveRun(const HttpRequest&          req,
                                     std::optional<std::int32_t> socket,
                                     std::string_view            rest)
   {
      // Until requests are tied to an account on chain, running is for the
      // node's administrator.
      if (auto denied = to<XAdmin>().checkAuth(req, socket))
         return text(HttpStatus::forbidden, "Running commands is not open on this node yet.");

      if (rest.empty())
      {
         if (req.method != "POST")
            return HttpReply::methodNotAllowed(req);
         if (req.contentType != "application/json")
            return text(HttpStatus::unsupportedMediaType, "Content-Type must be application/json");
         auto run     = psio::from_ijson<RunRequest>(req.body);
         auto program = parseCid(run.wasm);
         if (!program)
            return text(HttpStatus::badRequest, "wasm is not a content id");
         if (!fileSize(nameOf('f', program->digest)))
            return text(HttpStatus::notFound, "this node does not have the program " + run.wasm);
         if (!run.root.empty())
         {
            auto root = parseCid(run.root);
            if (!root || root->codec != codecDagPb || !loadNode(*root))
               return text(HttpStatus::notFound, "this node does not have the folder " + run.root);
         }
         if (!noZeroBytes(run.args) || !noZeroBytes(run.env) || !noZeroBytes(run.keep))
            return text(HttpStatus::badRequest, "arguments cannot contain a zero byte");
         for (const auto& item : run.env)
            if (item.find('=') == std::string::npos || item.starts_with("="))
               return text(HttpStatus::badRequest, "env entries are NAME=VALUE");

         std::vector<char> options, arguments;
         auto              option = [&](std::string_view name, std::string_view value)
         {
            pack(options, name);
            pack(options, value);
         };
         option("--wasm", run.wasm);
         if (!run.root.empty())
            option("--root", run.root);
         for (const auto& glob : run.keep)
            option("--keep", glob);
         for (const auto& item : run.env)
            option("--env", item);
         if (run.memory)
            option("--memory", std::to_string(*run.memory));
         if (run.clock)
            option("--clock", std::to_string(*run.clock));
         if (run.seed)
            option("--seed", *run.seed);
         if (run.args.empty())
            run.args.push_back("command");
         for (const auto& arg : run.args)
            pack(arguments, arg.empty() ? std::string_view{""} : std::string_view{arg});

         auto rc     = raw::commandStart(options.data(), options.size(), arguments.data(),
                                         arguments.size(), run.timeLimitMs.value_or(0));
         auto result = getResult();
         if (rc != 0)
            return text(HttpStatus::serviceUnavailable, std::string_view{result.data(), result.size()});
         std::uint64_t id = 0;
         for (int i = 0; i < 8 && i < static_cast<int>(result.size()); ++i)
            id |= std::uint64_t(static_cast<unsigned char>(result[i])) << (8 * i);
         return jsonReply(RunStarted{std::to_string(id)}, HttpStatus::accepted);
      }

      std::uint64_t id{};
      auto [end, ec] = std::from_chars(rest.data(), rest.data() + rest.size(), id);
      if (ec != std::errc{} || end != rest.data() + rest.size())
         return text(HttpStatus::badRequest, "not a command number");
      if (req.method == "DELETE")
      {
         if (raw::commandRemove(id) != 0)
            return text(HttpStatus::notFound, "no such command");
         return text(HttpStatus::ok, "removed");
      }
      if (req.method != "GET")
         return HttpReply::methodNotAllowed(req);
      std::uint64_t offset = 0;
      if (auto from = req.query<OffsetQuery>().offset; !from.empty())
      {
         auto [stop, bad] = std::from_chars(from.data(), from.data() + from.size(), offset);
         if (bad != std::errc{} || stop != from.data() + from.size())
            return text(HttpStatus::badRequest, "offset is a number");
      }
      auto n = raw::commandStatus(id, offset, 256 * 1024);
      if (n == 0xffffffffu)
         return text(HttpStatus::notFound, "no such command");
      auto bytes = getResult(n);
      if (bytes.size() < 13)
         return text(HttpStatus::internalServerError, "could not read the command's state");
      RunStatus status;
      status.state = bytes[0] == 0 ? "running" : bytes[0] == 1 ? "finished" : "failed";
      for (int i = 0; i < 8; ++i)
         status.consoleSize |= std::uint64_t(static_cast<unsigned char>(bytes[1 + i])) << (8 * i);
      std::uint32_t resultLen = 0;
      for (int i = 0; i < 4; ++i)
         resultLen |= std::uint32_t(static_cast<unsigned char>(bytes[9 + i])) << (8 * i);
      if (13 + std::size_t{resultLen} > bytes.size())
         return text(HttpStatus::internalServerError, "could not read the command's state");
      status.result.assign(bytes.data() + 13, resultLen);
      status.console.assign(bytes.data() + 13 + resultLen, bytes.size() - 13 - resultLen);
      return jsonReply(status);
   }

   // --- jobs ---------------------------------------------------------------
   //
   // This node as a provider (gofractally/psibase#2320). A job is reserved
   // on chain with the account this node runs as. Whoever reserved it tells
   // the node it is there (POST /jobs/<number>); the node checks the chain,
   // starts the command, and when it has ended posts the result from its
   // own account. Nothing is done while a connection waits: a job is
   // looked at when someone asks about it and on a timer.
   //
   //   GET  /provider              which account this node runs as, its key
   //   PUT  /provider              (administrator) {account}: choose it
   //   POST /provider/domain       (administrator) {domain}: say on chain
   //                               where this provider is reached
   //   POST /jobs/<number>         take up a reserved job
   //   GET  /jobs/<number>?offset= how it is doing, with console output

   using UserService::Ipfs;
   namespace IpfsTypes = UserService::IpfsTypes;

   struct ProviderInfo
   {
      std::string account;
      std::string key;  // PEM
      PSIO_REFLECT(ProviderInfo, attr(account, utf8), attr(key, utf8))
   };
   struct ProviderChoice
   {
      std::string account;
      PSIO_REFLECT(ProviderChoice, attr(account, utf8))
   };
   struct ToolsChoice
   {
      std::string   root;
      std::uint64_t size = 0;
      PSIO_REFLECT(ToolsChoice, attr(root, utf8), size)
   };
   struct DomainChoice
   {
      std::string domain;
      PSIO_REFLECT(DomainChoice, attr(domain, utf8))
   };

   // What psibase-wasi-run reports.
   struct RunnerChange
   {
      std::string                  path;
      std::string                  change;
      std::optional<std::uint64_t> size;
      std::optional<std::string>   cid;
      std::optional<std::string>   sha256;
      PSIO_REFLECT(RunnerChange, attr(path, utf8), attr(change, utf8), size, cid, sha256)
   };
   struct RunnerResult
   {
      std::string               status;
      std::int32_t              exitCode = 0;
      std::string               message;
      bool                      clockUsed  = false;
      bool                      randomUsed = false;
      std::uint64_t             elapsedNs  = 0;
      std::string               outputRoot;
      std::uint64_t             outputSize = 0;
      std::vector<RunnerChange> changes;
      PSIO_REFLECT(RunnerResult,
                   attr(status, utf8),
                   exitCode,
                   attr(message, utf8),
                   clockUsed,
                   randomUsed,
                   elapsedNs,
                   attr(outputRoot, utf8),
                   outputSize,
                   changes)
   };

   struct JobStatus
   {
      // unknown (this node has not taken it up), running, posted, failed
      std::string   state;
      std::string   status;  // as posted on chain
      std::string   detail;
      std::string   outputRoot;
      std::uint64_t runMs       = 0;
      std::uint64_t consoleSize = 0;
      std::string   console;
      // The job as the chain has it now: waiting, complete, failed,
      // cancelled, or gone; and whether completing it moved the home.
      std::string chain;
      bool        applied = false;
      PSIO_REFLECT(JobStatus,
                   attr(chain, utf8),
                   applied,
                   attr(state, utf8),
                   attr(status, utf8),
                   attr(detail, utf8),
                   attr(outputRoot, utf8),
                   runMs,
                   consoleSize,
                   attr(console, utf8))
   };

   std::optional<IpfsProviderRow> provider()
   {
      std::optional<IpfsProviderRow> row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = XIpfs{}.open<IpfsProviderTable>().get({});
      }
      return row;
   }

   std::optional<IpfsRunRow> runOf(std::uint64_t job)
   {
      std::optional<IpfsRunRow> row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = XIpfs{}.open<IpfsRunTable>().get(job);
      }
      return row;
   }

   void save(const IpfsRunRow& row)
   {
      PSIBASE_SUBJECTIVE_TX
      {
         XIpfs{}.open<IpfsRunTable>().put(row);
      }
   }

   std::string hexOf(const Checksum256& digest)
   {
      return nameOf('x', digest).substr(1);
   }

   // Signs an action of this node's account and queues it.
   void post(const IpfsProviderRow& self, MethodNumber method, std::vector<char> arguments)
   {
      Action action{.sender  = self.account,
                    .service = Ipfs::service,
                    .method  = method,
                    .rawData = std::move(arguments)};
      auto   trx = to<XKeys>().signTx(std::vector<Action>{std::move(action)});
      to<RTransact>().submit(trx);
   }

   struct CommandState
   {
      std::uint8_t      state       = 0;  // 0 running, 1 finished, 2 failed
      std::uint64_t     consoleSize = 0;
      std::string       result;
      std::vector<char> console;
   };
   std::optional<CommandState> commandState(std::uint64_t id, std::uint64_t offset, std::uint32_t length)
   {
      auto n = raw::commandStatus(id, offset, length);
      if (n == 0xffffffffu)
         return std::nullopt;
      auto bytes = getResult(n);
      if (bytes.size() < 13)
         return std::nullopt;
      CommandState out;
      out.state = static_cast<std::uint8_t>(bytes[0]);
      for (int i = 0; i < 8; ++i)
         out.consoleSize |= std::uint64_t(static_cast<unsigned char>(bytes[1 + i])) << (8 * i);
      std::uint32_t resultLen = 0;
      for (int i = 0; i < 4; ++i)
         resultLen |= std::uint32_t(static_cast<unsigned char>(bytes[9 + i])) << (8 * i);
      if (13 + std::size_t{resultLen} > bytes.size())
         return std::nullopt;
      out.result.assign(bytes.data() + 13, resultLen);
      out.console.assign(bytes.begin() + 13 + resultLen, bytes.end());
      return out;
   }

   // The whole console output of a command, up to a limit.
   std::vector<char> wholeConsole(std::uint64_t id, std::uint64_t size)
   {
      constexpr std::uint64_t most = 8 * 1024 * 1024;
      std::vector<char>       out;
      while (out.size() < std::min(size, most))
      {
         auto part = commandState(id, out.size(), 1024 * 1024);
         if (!part || part->console.empty())
            break;
         out.insert(out.end(), part->console.begin(), part->console.end());
      }
      return out;
   }

   void watch()
   {
      auto when = std::chrono::time_point_cast<MicroSeconds>(std::chrono::steady_clock::now()) +
                  std::chrono::seconds(2);
      PSIBASE_SUBJECTIVE_TX
      {
         to<XTimer>().runAt(when, MethodNumber{"onTimer"});
      }
   }

   // Looks at a job this node is running; if its command has ended, posts
   // the result and keeps a record. Returns the record as it now stands.
   IpfsRunRow advance(IpfsRunRow run)
   {
      if (run.state != 0)
         return run;
      auto self = provider();
      auto now  = commandState(run.command, 0, 0);
      if (!self || !now)
      {
         // The node was restarted, or stopped being a provider, mid-run.
         run.state  = 2;
         run.detail = "the node lost track of the command; reserve the job again";
         save(run);
         return run;
      }
      run.consoleSize = now->consoleSize;
      if (now->state == 0)
         return run;

      auto job     = to<Ipfs>().getJob(run.job);
      auto console = wholeConsole(run.command, now->consoleSize);
      run.console.assign(console.data(), std::min(console.size(), XIpfs::keptConsole));
      auto consoleHash = hexOf(sha256(console.data(), console.size()));

      std::string   status = "refused";
      std::int32_t  exitCode = 1;
      std::string   outputRoot;
      std::uint64_t outputSize = 0, growth = 0, runMs = 0;
      if (now->state == 1)
      {
         auto result = psio::from_ijson<RunnerResult>(std::vector<char>(now->result.begin(), now->result.end()));
         status      = result.status;
         exitCode    = result.exitCode;
         run.detail  = result.message;
         runMs       = (result.elapsedNs + 999'999) / 1'000'000;
         if (status == "exited")
         {
            outputRoot = result.outputRoot;
            outputSize = result.outputSize;
            auto before = job ? to<Ipfs>().heldSize(job->root).value_or(0) : 0;
            growth      = outputSize > before ? outputSize - before : 0;
            if (job && growth > job->max_growth)
            {
               // Nothing it made is kept.
               status     = "over-storage";
               run.detail = "the output adds " + std::to_string(growth) + " bytes; the job allowed " +
                            std::to_string(job->max_growth);
               outputRoot.clear();
               outputSize = 0;
               growth     = 0;
            }
         }
      }
      else
         run.detail = now->result;
      if (job)
         runMs = std::min(runMs, job->max_run_ms);

      run.status     = status;
      run.outputRoot = outputRoot;
      run.runMs      = runMs;
      raw::commandRemove(run.command);
      if (!job || job->state != Ipfs::pending)
      {
         run.state  = 2;
         run.detail = "the job is no longer waiting on chain; its result was not posted";
      }
      else
      {
         post(*self, MethodNumber{"complete"},
              psio::to_pssz(std::tuple{run.job, status, exitCode, outputRoot, outputSize, consoleHash,
                                       runMs, growth, std::optional<std::uint64_t>{}}));
         run.state = 1;
      }
      save(run);
      return run;
   }

   std::optional<HttpReply> serveProvider(const HttpRequest&          req,
                                          std::optional<std::int32_t> socket,
                                          std::string_view            rest)
   {
      if (rest.empty() && req.method == "GET")
      {
         auto self = provider();
         if (!self)
            return text(HttpStatus::notFound, "This node does not run jobs.");
         return jsonReply(ProviderInfo{
             self->account.str(), SystemService::AuthSig::SubjectPublicKeyInfoText::text(self->key)});
      }
      if (auto denied = to<XAdmin>().checkAuth(req, socket))
         return text(HttpStatus::forbidden, "Only the node's administrator sets this.");
      if (req.contentType != "application/json")
         return text(HttpStatus::unsupportedMediaType, "Content-Type must be application/json");
      if (rest.empty() && req.method == "PUT")
      {
         auto          choice = psio::from_ijson<ProviderChoice>(req.body);
         AccountNumber account{choice.account};
         if (account == AccountNumber{} || account.str() != choice.account)
            return text(HttpStatus::badRequest, "not an account name");
         auto            old = provider();
         IpfsProviderRow row{.account = account,
                             .key     = old ? old->key : to<XKeys>().newKey()};
         PSIBASE_SUBJECTIVE_TX
         {
            XIpfs{}.open<IpfsProviderTable>().put(row);
         }
         return jsonReply(ProviderInfo{
             row.account.str(), SystemService::AuthSig::SubjectPublicKeyInfoText::text(row.key)});
      }
      if (rest == "domain" && req.method == "POST")
      {
         auto self = provider();
         if (!self)
            return text(HttpStatus::notFound, "Choose the provider account first.");
         auto choice = psio::from_ijson<DomainChoice>(req.body);
         post(*self, MethodNumber{"setDomain"}, psio::to_pssz(std::tuple{choice.domain}));
         return text(HttpStatus::accepted, "submitted");
      }
      if (rest == "tools" && req.method == "POST")
      {
         auto self = provider();
         if (!self)
            return text(HttpStatus::notFound, "Choose the provider account first.");
         auto choice = psio::from_ijson<ToolsChoice>(req.body);
         post(*self, MethodNumber{"setTools"}, psio::to_pssz(std::tuple{choice.root, choice.size}));
         return text(HttpStatus::accepted, "submitted");
      }
      return HttpReply::methodNotAllowed(req);
   }

   std::optional<HttpReply> serveJob(const HttpRequest& req, std::string_view rest)
   {
      std::uint64_t id{};
      auto [end, ec] = std::from_chars(rest.data(), rest.data() + rest.size(), id);
      if (ec != std::errc{} || end != rest.data() + rest.size())
         return text(HttpStatus::badRequest, "not a job number");

      auto run = runOf(id);
      if (req.method == "POST")
      {
         if (run)
            return text(HttpStatus::ok, "already taken up");
         auto self = provider();
         if (!self)
            return text(HttpStatus::notFound, "This node does not run jobs.");
         auto job = to<Ipfs>().getJob(id);
         if (!job)
            return text(HttpStatus::notFound, "No such job on chain yet. If you just reserved it, try again in a moment.");
         if (job->provider != self->account)
            return text(HttpStatus::forbidden, "That job is for " + job->provider.str() + ", not this node (" +
                                                   self->account.str() + ").");
         if (job->state != Ipfs::pending)
            return text(HttpStatus::conflict, "That job is not waiting.");

         auto program = parseCid(job->wasm);
         if (!program || !fileSize(nameOf('f', program->digest)))
            return text(HttpStatus::notFound, "This node does not have the program " + job->wasm + ". Upload it first.");
         if (!job->root.empty())
         {
            auto root = parseCid(job->root);
            if (!root || root->codec != codecDagPb || !loadNode(*root))
               return text(HttpStatus::notFound, "This node does not have the folder " + job->root + ". Upload it first.");
         }

         std::vector<char> options, arguments;
         auto              option = [&](std::string_view name, std::string_view value)
         {
            pack(options, name);
            pack(options, value);
         };
         option("--wasm", job->wasm);
         if (!job->root.empty())
            option("--root", job->root);
         for (const auto& glob : job->keep)
            option("--keep", glob);
         for (const auto& item : job->env)
            option("--env", item);
         for (const auto& mount : job->mounts)
         {
            auto dir = parseCid(mount.root);
            if (!dir || dir->codec != codecDagPb || !loadNode(*dir))
               return text(HttpStatus::notFound, "This node does not have the folder " + mount.root +
                                                     " that the job mounts at " + mount.path + ".");
            option("--mount", mount.path + "=" + mount.root);
         }
         option("--memory", std::to_string(job->memory));
         // The clock reads the time the job was reserved, and random bytes
         // follow from the job: the same for every provider.
         option("--clock", std::to_string(std::uint64_t{job->created} * 1'000'000'000));
         option("--seed", job->job_hash);
         if (job->args.empty())
            pack(arguments, "command");
         for (const auto& arg : job->args)
            pack(arguments, arg);

         auto rc     = raw::commandStart(options.data(), options.size(), arguments.data(),
                                         arguments.size(), job->max_run_ms);
         auto result = getResult();
         if (rc != 0)
            return text(HttpStatus::serviceUnavailable, std::string_view{result.data(), result.size()});
         std::uint64_t command = 0;
         for (int i = 0; i < 8 && i < static_cast<int>(result.size()); ++i)
            command |= std::uint64_t(static_cast<unsigned char>(result[i])) << (8 * i);
         save(IpfsRunRow{.job = id, .account = job->account, .command = command});
         watch();
         return text(HttpStatus::accepted, "taken up");
      }
      if (req.method != "GET")
         return HttpReply::methodNotAllowed(req);
      auto onChain = to<Ipfs>().getJob(id);
      auto chain   = [&]() -> std::string
      {
         if (!onChain)
            return "gone";
         constexpr std::string_view names[] = {"waiting", "complete", "failed", "cancelled"};
         return std::string{onChain->state < 4 ? names[onChain->state] : "unknown"};
      }();
      if (!run)
         return jsonReply(JobStatus{.state = "unknown", .chain = chain});

      std::uint64_t offset = 0;
      if (auto from = req.query<OffsetQuery>().offset; !from.empty())
         std::from_chars(from.data(), from.data() + from.size(), offset);
      auto      command = run->command;
      bool      wasRunning = run->state == 0;
      // Console output from the command itself while it runs
      std::optional<CommandState> live = wasRunning ? commandState(command, offset, 256 * 1024) : std::nullopt;
      *run = advance(*run);
      JobStatus status{.state       = run->state == 0 ? "running" : run->state == 1 ? "posted" : "failed",
                       .status      = run->status,
                       .detail      = run->detail,
                       .outputRoot  = run->outputRoot,
                       .runMs       = run->runMs,
                       .consoleSize = run->consoleSize,
                       .chain       = chain,
                       .applied     = onChain && onChain->applied};
      if (run->state == 0 && live)
         status.console.assign(live->console.data(), live->console.size());
      else if (offset < run->console.size())
         status.console = run->console.substr(offset);
      return jsonReply(status);
   }
}  // namespace

void XIpfs::onTimer(std::uint64_t)
{
   check(getSender() == XTimer::service, "Wrong sender");
   std::vector<IpfsRunRow> running;
   PSIBASE_SUBJECTIVE_TX
   {
      // A node runs a handful of commands at a time; the table is small.
      for (auto row : XIpfs{}.open<IpfsRunTable>().getIndex<0>())
         if (row.state == 0)
            running.push_back(std::move(row));
   }
   bool more = false;
   for (auto& run : running)
      more |= advance(std::move(run)).state == 0;
   if (more)
      watch();
}

std::optional<HttpReply> XIpfs::serveSys(HttpRequest req, std::optional<std::int32_t> socket)
{
   check(getSender() == XHttp::service, "Wrong sender");

   if (req.method == "OPTIONS")
      return HttpReply{.headers = publicHeaders()};

   auto                       target      = req.path();
   std::string_view           view{target};
   constexpr std::string_view blockPrefix = "/block/";
   constexpr std::string_view partPrefix  = "/file/";
   constexpr std::string_view filePrefix  = "/ipfs/";
   if (view.starts_with(blockPrefix))
      return serveBlock(req, socket, view.substr(blockPrefix.size()));
   if (view.starts_with(partPrefix))
      return servePart(req, socket, view.substr(partPrefix.size()));
   if (view.starts_with(filePrefix))
      return serveFile(req, view.substr(filePrefix.size()));
   if (view == "/provider")
      return serveProvider(req, socket, {});
   if (view.starts_with("/provider/"))
      return serveProvider(req, socket, view.substr(10));
   if (view.starts_with("/jobs/"))
      return serveJob(req, view.substr(6));
   if (view == "/run")
      return serveRun(req, socket, {});
   if (view.starts_with("/run/"))
      return serveRun(req, socket, view.substr(5));
   return {};
}

PSIBASE_DISPATCH(XIpfs)
