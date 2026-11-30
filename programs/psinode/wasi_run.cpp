// psibase-wasi-run: runs one WebAssembly (WASI preview 1) command over a
// folder taken from the node's file store, and puts what it produced back
// (gofractally/psibase#2320).
//
//   psibase-wasi-run --store DIR --scratch DIR --wasm CID --result FILE
//                    [--root CID] [--keep GLOB]... [--env NAME=VALUE]...
//                    [--memory BYTES] [--clock NANOSECONDS] [--seed HEX]
//                    [--time-limit MILLISECONDS] -- NAME [ARGUMENT]...
//
// The command sees one folder, "/", which starts as the directory --root
// names (empty without it) and is the only thing it can reach. It has no
// network. Its clock always reads --clock and its random bytes come from
// --seed; the result says whether it asked for either. Directory listings
// come back in name order and file times read as zero, so that the same
// job gives the same output wherever it runs.
//
// When it ends, files it added or changed whose path matches a --keep glob
// (all of them without one), and deletions of such paths, are applied to
// the input directory, and the new directory is written to the store. Its
// content id is the result; everything else in the scratch folder was
// temporary.
//
// The store is the directory the node keeps x-ipfs's files in. Formats are
// IPFS's: CIDv1, sha2-256, raw leaves, parts of exactly 1 MiB.
//
// What the command writes to standard output and error goes to this
// process's; the caller captures it. --result gets a JSON description of
// the run. The exit status is 0 if the run could be described, whatever
// the command itself returned.
//
// The node starts one of these per command, so that a command that runs
// away or brings the engine down takes nothing else with it.

#include <psibase/AccountNumber.hpp>
#include <psibase/FileStore.hpp>
#include <psibase/crypto.hpp>
#include <psizam/detail/wasi_host.hpp>
#include <psizam/wasmtime_backend.hpp>
#include <services/local/IpfsFormat.hpp>

#include <openssl/evp.h>
#include <sys/stat.h>
#include <algorithm>
#include <atomic>
#include <charconv>
#include <chrono>
#include <condition_variable>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <map>
#include <mutex>
#include <optional>
#include <set>
#include <string>
#include <thread>
#include <vector>

namespace fs = std::filesystem;
namespace wt = psizam::wasmtime;
using namespace LocalService::ipfs;
using psibase::Checksum256;

namespace
{
   constexpr std::uint64_t partSize    = 1 << 20;
   constexpr std::uint64_t maxNodeSize = 2 << 20;
   auto                    service     = psibase::AccountNumber{"x-ipfs"};

   struct Failure : std::runtime_error
   {
      using std::runtime_error::runtime_error;
   };

   // SHA-256 of bytes given a piece at a time.
   struct Sha256Stream
   {
      EVP_MD_CTX* ctx = EVP_MD_CTX_new();
      Sha256Stream() { EVP_DigestInit_ex(ctx, EVP_sha256(), nullptr); }
      Sha256Stream(const Sha256Stream&) = delete;
      ~Sha256Stream() { EVP_MD_CTX_free(ctx); }
      void        write(const char* data, std::size_t size) { EVP_DigestUpdate(ctx, data, size); }
      Checksum256 finalize()
      {
         Checksum256 out{};
         unsigned    len = 0;
         EVP_DigestFinal_ex(ctx, reinterpret_cast<unsigned char*>(out.data()), &len);
         return out;
      }
   };

   // ------------------------------------------------------------ the store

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

   std::string hexOf(const Checksum256& digest)
   {
      return nameOf('x', digest).substr(1);
   }

   ByteView bytesOf(const std::vector<char>& v)
   {
      return {reinterpret_cast<const unsigned char*>(v.data()), v.size()};
   }

   struct Store
   {
      psibase::FileStore files;
      fs::path           root;

      explicit Store(const fs::path& dir) : files(dir), root(dir) {}

      fs::path pathOf(const std::string& name) const
      {
         return root / service.str() / "files" / name.substr(0, 2) / name;
      }
      bool has(const std::string& name) { return files.size(service, name, false).has_value(); }

      std::vector<char> node(const Cid& cid)
      {
         auto data = files.read(service, nameOf('n', cid.digest), 0, maxNodeSize);
         if (!data)
            throw Failure("the store does not have block " + cidToString(cid));
         return *data;
      }

      // Puts `data` in the store under `name` unless it is there.
      void put(const std::string& name, std::span<const char> data)
      {
         if (has(name))
            return;
         auto pending = "p" + name.substr(1) + "r";
         files.remove(service, pending, true);
         if (!data.empty() && !files.append(service, pending, data))
            throw Failure("could not write to the store");
         if (data.empty())
         {
            // Nothing to append: make the empty file directly.
            auto to = pathOf(name);
            fs::create_directories(to.parent_path());
            std::ofstream{to, std::ios::binary};
            return;
         }
         if (!files.commit(service, pending, name))
            throw Failure("could not write to the store");
      }

      // Puts a copy of the file at `from` in the store under `name`.
      void putFile(const std::string& name, const fs::path& from)
      {
         if (has(name))
            return;
         auto to  = pathOf(name);
         auto tmp = root / service.str() / "pending" / name.substr(0, 2) / (name + "r");
         fs::create_directories(to.parent_path());
         fs::create_directories(tmp.parent_path());
         std::error_code ec;
         fs::remove(tmp, ec);
         fs::copy_file(from, tmp);
         fs::permissions(tmp, fs::perms::owner_read | fs::perms::owner_write |
                                  fs::perms::group_read | fs::perms::others_read);
         fs::rename(tmp, to);
      }
   };

   // ------------------------------------------------------------ the tree

   // One entry of the folder the command works in.
   struct Entry
   {
      bool          directory = false;
      Cid           cid;       // what it was in the input, if it was there
      std::uint64_t size = 0;  // of the file, or of everything under a directory
      // What the file looked like on disk when it was put there, to tell
      // whether the command touched it.
      std::uint64_t diskSize = 0;
      std::int64_t  diskTime = 0;
   };
   using Tree = std::map<std::string, Entry>;  // by path, "a/b/c"; directories too

   std::int64_t timeOf(const struct stat& st)
   {
#ifdef __APPLE__
      return std::int64_t(st.st_mtimespec.tv_sec) * 1'000'000'000 + st.st_mtimespec.tv_nsec;
#else
      return std::int64_t(st.st_mtim.tv_sec) * 1'000'000'000 + st.st_mtim.tv_nsec;
#endif
   }

   bool safeName(std::string_view name)
   {
      return !name.empty() && name != "." && name != ".." &&
             name.find('/') == std::string_view::npos && name.find('\0') == std::string_view::npos;
   }

   // Writes the file `cid` to `to`. Returns its size.
   std::uint64_t materializeFile(Store& store, const Cid& cid, const fs::path& to)
   {
      if (cid.codec == codecRaw)
      {
         auto from = store.pathOf(nameOf('f', cid.digest));
         if (!fs::exists(from))
            throw Failure("the store does not have file " + cidToString(cid));
         fs::copy_file(from, to);
         return fs::file_size(to);
      }
      auto block = store.node(cid);
      auto node  = parseDagPb(bytesOf(block));
      auto ufs   = node ? parseUnixFs(node->data) : std::nullopt;
      if (!ufs || ufs->type != UnixFsType::file)
         throw Failure(cidToString(cid) + " is not a file");
      if (node->links.empty())
      {
         std::ofstream out{to, std::ios::binary};
         out.write(reinterpret_cast<const char*>(ufs->data.data()), ufs->data.size());
         return ufs->data.size();
      }
      auto from = store.pathOf(nameOf('f', cid.digest));
      if (!fs::exists(from))
         throw Failure("the store does not have all of file " + cidToString(cid));
      fs::copy_file(from, to);
      return fs::file_size(to);
   }

   // Lays the directory `cid` out under `dir`, recording each entry.
   std::uint64_t materialize(Store&             store,
                             const Cid&         cid,
                             const fs::path&    dir,
                             const std::string& prefix,
                             Tree&              tree)
   {
      if (cid.codec != codecDagPb)
         throw Failure("the root is not a directory");
      auto block = store.node(cid);
      auto node  = parseDagPb(bytesOf(block));
      auto ufs   = node ? parseUnixFs(node->data) : std::nullopt;
      if (!ufs || ufs->type != UnixFsType::directory)
         throw Failure(cidToString(cid) + " is not a directory");
      std::uint64_t total = 0;
      for (const auto& link : node->links)
      {
         if (!safeName(link.name))
            throw Failure("a directory entry has a name that cannot be used: " + link.name);
         auto path = prefix.empty() ? link.name : prefix + "/" + link.name;
         auto to   = dir / link.name;
         bool sub  = false;
         if (link.cid.codec == codecDagPb)
         {
            auto inner     = store.node(link.cid);
            auto innerNode = parseDagPb(bytesOf(inner));
            auto innerFs   = innerNode ? parseUnixFs(innerNode->data) : std::nullopt;
            if (!innerFs)
               throw Failure(path + " is not a file or directory");
            if (innerFs->type == UnixFsType::directory)
               sub = true;
            else if (innerFs->type != UnixFsType::file)
               throw Failure(path + ": only files and directories are supported");
         }
         Entry entry{.directory = sub, .cid = link.cid};
         if (sub)
         {
            fs::create_directory(to);
            entry.size = materialize(store, link.cid, to, path, tree);
         }
         else
         {
            entry.size = materializeFile(store, link.cid, to);
            struct stat st;
            if (::stat(to.c_str(), &st) == 0)
            {
               entry.diskSize = st.st_size;
               entry.diskTime = timeOf(st);
            }
         }
         total += entry.size;
         tree[path] = entry;
      }
      return total;
   }

   // --------------------------------------------------------------- globs

   // `*` matches within one path segment, `**` across segments, `?` one
   // character that is not a slash. Nothing else is special.
   bool globMatch(std::string_view pattern, std::string_view path)
   {
      if (pattern.empty())
         return path.empty();
      if (pattern.starts_with("**"))
      {
         auto rest = pattern.substr(2);
         if (rest.starts_with("/"))
         {
            // "**/" also matches no segments at all
            if (globMatch(rest.substr(1), path))
               return true;
         }
         for (std::size_t i = 0; i <= path.size(); ++i)
            if (globMatch(rest, path.substr(i)))
               return true;
         return false;
      }
      if (pattern.front() == '*')
      {
         auto rest = pattern.substr(1);
         for (std::size_t i = 0;; ++i)
         {
            if (globMatch(rest, path.substr(i)))
               return true;
            if (i == path.size() || path[i] == '/')
               return false;
         }
      }
      if (path.empty())
         return false;
      if (pattern.front() == '?' ? path.front() != '/' : pattern.front() == path.front())
         return globMatch(pattern.substr(1), path.substr(1));
      return false;
   }

   bool kept(const std::vector<std::string>& globs, std::string_view path)
   {
      if (globs.empty())
         return true;
      for (const auto& g : globs)
         if (globMatch(g, path))
            return true;
      return false;
   }

   // ------------------------------------------------------- writing IPFS

   void field(std::vector<unsigned char>& out, unsigned number, std::span<const unsigned char> bytes)
   {
      writeVarint(out, (number << 3) | 2);
      writeVarint(out, bytes.size());
      out.insert(out.end(), bytes.begin(), bytes.end());
   }

   struct OutLink
   {
      std::string   name;
      Cid           cid;
      std::uint64_t size;  // of the block and everything under it
      std::size_t   entries = 0;  // of a directory: how many it lists
   };

   // A dag-pb node as the IPFS tools write it: links, then the data.
   std::vector<char> dagPb(const std::vector<OutLink>& links, const std::vector<unsigned char>& data)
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
      field(out, 1, data);
      return {out.begin(), out.end()};
   }

   struct Stored
   {
      Cid           cid;
      std::uint64_t size   = 0;  // bytes of the file
      Checksum256   sha256 = {}; // of the whole file
   };

   // Puts the file at `from` in the store. A file of one part is a raw
   // block; a larger one is a node listing its 1 MiB parts.
   Stored storeFile(Store& store, const fs::path& from)
   {
      std::ifstream in{from, std::ios::binary};
      if (!in)
         throw Failure("could not read " + from.string());
      std::vector<char>          buffer(partSize);
      std::vector<OutLink>       parts;
      std::vector<std::uint64_t> sizes;
      std::uint64_t              total = 0;
      Sha256Stream               whole;
      std::vector<char>          first;
      while (true)
      {
         in.read(buffer.data(), buffer.size());
         auto got = static_cast<std::size_t>(in.gcount());
         if (got == 0 && !parts.empty())
            break;
         whole.write(buffer.data(), got);
         parts.push_back({"", Cid{codecRaw, psibase::sha256(buffer.data(), got)}, got});
         sizes.push_back(got);
         total += got;
         if (parts.size() == 1)
            first.assign(buffer.begin(), buffer.begin() + got);
         if (got < buffer.size())
            break;
      }
      Stored result{.size = total, .sha256 = whole.finalize()};
      if (parts.size() == 1)
      {
         result.cid = parts[0].cid;
         store.put(nameOf('f', result.cid.digest), first);
         return result;
      }
      std::vector<unsigned char> ufs;
      writeVarint(ufs, (1 << 3) | 0);
      writeVarint(ufs, 2);  // file
      writeVarint(ufs, (3 << 3) | 0);
      writeVarint(ufs, total);
      for (auto size : sizes)
      {
         writeVarint(ufs, (4 << 3) | 0);
         writeVarint(ufs, size);
      }
      auto block = dagPb(parts, ufs);
      result.cid = Cid{codecDagPb, psibase::sha256(block.data(), block.size())};
      store.put(nameOf('n', result.cid.digest), block);
      store.putFile(nameOf('f', result.cid.digest), from);
      return result;
   }

   // A directory of the entries given, which must be in name order.
   OutLink storeDirectory(Store& store, const std::string& name, const std::vector<OutLink>& entries)
   {
      std::vector<unsigned char> ufs;
      writeVarint(ufs, (1 << 3) | 0);
      writeVarint(ufs, 1);  // directory
      auto block = dagPb(entries, ufs);
      if (block.size() > maxNodeSize)
         throw Failure("a directory has too many entries for one node");
      Cid cid{codecDagPb, psibase::sha256(block.data(), block.size())};
      store.put(nameOf('n', cid.digest), block);
      std::uint64_t size = block.size();
      for (const auto& e : entries)
         size += e.size;
      return {name, cid, size, entries.size()};
   }

   // ----------------------------------------------------------- the host

   // psizam's WASI host, with the parts that would make two runs differ
   // replaced: the clock, random bytes, the order of directory listings and
   // the times of files.
   struct Host : psizam::detail::wasi_host
   {
      wt::instance<Host>* instance = nullptr;
      std::uint64_t       clock    = 0;
      Checksum256         seed     = {};
      std::uint64_t       drawn    = 0;
      bool                clockUsed  = false;
      bool                randomUsed = false;

      // Listings in progress, by descriptor: the names in order.
      std::map<std::uint32_t, std::vector<std::pair<std::string, std::uint8_t>>> listings;

      void sync()
      {
         if (instance)
            memory = instance->memory().data();
      }

      template <auto Base, typename R, typename... A>
      R call(A... a)
      {
         sync();
         return (this->*Base)(a...);
      }

      std::uint32_t det_clock_time_get(std::uint32_t, std::uint64_t, std::uint32_t out)
      {
         sync();
         clockUsed = true;
         write_u64(out, clock);
         return psizam::detail::WASI_ESUCCESS;
      }
      std::uint32_t det_clock_res_get(std::uint32_t, std::uint32_t out)
      {
         sync();
         write_u64(out, 1000);
         return psizam::detail::WASI_ESUCCESS;
      }
      std::uint32_t det_random_get(std::uint32_t buf, std::uint32_t len)
      {
         sync();
         randomUsed = true;
         std::uint32_t done = 0;
         while (done < len)
         {
            char block[40];
            std::memcpy(block, seed.data(), 32);
            std::memcpy(block + 32, &drawn, 8);
            ++drawn;
            auto          hash = psibase::sha256(block, sizeof(block));
            std::uint32_t n    = std::min<std::uint32_t>(32, len - done);
            std::memcpy(mem(buf + done, n), hash.data(), n);
            done += n;
         }
         return psizam::detail::WASI_ESUCCESS;
      }
      // Waiting for a time is answered at once: there is nothing to wait for
      // on a clock that does not move.
      std::uint32_t det_sched_yield()
      {
         return psizam::detail::WASI_ESUCCESS;
      }

      // Starting other programs is not offered (a shell that does is a
      // separate design; gofractally/psibase#2320). Compilers built for a
      // host that has it still import these; here each answers "not
      // supported", which is only reached if the compiler tries to start
      // something, such as its linker.
      std::uint32_t no_process3(std::uint32_t, std::uint32_t, std::uint32_t)
      {
         return psizam::detail::WASI_ENOSYS;
      }
      std::uint32_t no_process1(std::uint32_t)
      {
         return psizam::detail::WASI_ENOSYS;
      }

      // A file's times, as the command sees them: none.
      void blankTimes(std::uint32_t buf)
      {
         std::memset(mem(buf + 40, 24), 0, 24);
      }
      std::uint32_t det_fd_filestat_get(std::uint32_t fd, std::uint32_t buf)
      {
         sync();
         auto r = fd_filestat_get(fd, buf);
         if (r == psizam::detail::WASI_ESUCCESS)
            blankTimes(buf);
         return r;
      }
      std::uint32_t det_path_filestat_get(std::uint32_t fd,
                                          std::uint32_t flags,
                                          std::uint32_t path,
                                          std::uint32_t pathLen,
                                          std::uint32_t buf)
      {
         sync();
         auto r = path_filestat_get(fd, flags, path, pathLen, buf);
         if (r == psizam::detail::WASI_ESUCCESS)
            blankTimes(buf);
         return r;
      }

      // The entries of an open directory in name order. A listing is read
      // once when it starts (cookie 0) and continued by position.
      std::uint32_t det_fd_readdir(std::uint32_t fd,
                                   std::uint32_t buf,
                                   std::uint32_t bufLen,
                                   std::uint64_t cookie,
                                   std::uint32_t usedOut)
      {
         sync();
         if (!valid_fd(fd) || fds[fd].filetype != psizam::detail::WASI_FILETYPE_DIRECTORY)
            return psizam::detail::WASI_EBADF;
         auto& names = listings[fd];
         if (cookie == 0)
         {
            names.clear();
            int dfd = ::openat(fds[fd].host_fd, ".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
            if (dfd < 0)
               return psizam::detail::WASI_EIO;
            DIR* dir = ::fdopendir(dfd);
            if (!dir)
            {
               ::close(dfd);
               return psizam::detail::WASI_EIO;
            }
            while (auto* ent = ::readdir(dir))
            {
               std::uint8_t type = psizam::detail::WASI_FILETYPE_UNKNOWN;
               if (ent->d_type == DT_REG)
                  type = psizam::detail::WASI_FILETYPE_REGULAR_FILE;
               else if (ent->d_type == DT_DIR)
                  type = psizam::detail::WASI_FILETYPE_DIRECTORY;
               else if (ent->d_type == DT_LNK)
                  type = psizam::detail::WASI_FILETYPE_SYMBOLIC_LINK;
               names.emplace_back(ent->d_name, type);
            }
            ::closedir(dir);
            std::sort(names.begin(), names.end());
         }
         std::uint32_t used = 0;
         for (std::uint64_t i = cookie; i < names.size() && used < bufLen; ++i)
         {
            const auto&   name    = names[i].first;
            std::uint32_t nameLen = name.size();
            char          header[24] = {};
            std::uint64_t next       = i + 1;
            // The position in the listing stands for the file's number too:
            // the real one differs from machine to machine.
            std::uint64_t ino = i + 1;
            std::memcpy(header, &next, 8);
            std::memcpy(header + 8, &ino, 8);
            std::memcpy(header + 16, &nameLen, 4);
            header[20]          = names[i].second;
            std::uint32_t hcopy = std::min<std::uint32_t>(24, bufLen - used);
            std::memcpy(mem(buf + used, hcopy), header, hcopy);
            used += hcopy;
            if (hcopy < 24)
               break;
            std::uint32_t ncopy = std::min<std::uint32_t>(nameLen, bufLen - used);
            std::memcpy(mem(buf + used, ncopy), name.data(), ncopy);
            used += ncopy;
            if (ncopy < nameLen)
               break;
         }
         write_u32(usedOut, used);
         return psizam::detail::WASI_ESUCCESS;
      }
   };

   template <auto Base>
   struct Bound;
   template <typename R, typename... A, R (psizam::detail::wasi_host::*Base)(A...)>
   struct Bound<Base>
   {
      static constexpr auto fn = &Host::call<Base, R, A...>;
   };

   void bind(wt::runtime<Host>& rt)
   {
      using W               = psizam::detail::wasi_host;
      constexpr auto module = "wasi_snapshot_preview1";
#define BASE(name) rt.add<Bound<&W::name>::fn>(module, #name)
#define OURS(name) rt.add<&Host::det_##name>(module, #name)
      BASE(args_get);
      BASE(args_sizes_get);
      BASE(environ_get);
      BASE(environ_sizes_get);
      OURS(clock_res_get);
      OURS(clock_time_get);
      BASE(fd_advise);
      BASE(fd_allocate);
      BASE(fd_close);
      BASE(fd_datasync);
      BASE(fd_fdstat_get);
      BASE(fd_fdstat_set_flags);
      BASE(fd_fdstat_set_rights);
      OURS(fd_filestat_get);
      BASE(fd_filestat_set_size);
      BASE(fd_filestat_set_times);
      BASE(fd_pread);
      BASE(fd_prestat_get);
      BASE(fd_prestat_dir_name);
      BASE(fd_pwrite);
      BASE(fd_read);
      OURS(fd_readdir);
      BASE(fd_renumber);
      BASE(fd_seek);
      BASE(fd_sync);
      BASE(fd_tell);
      BASE(fd_write);
      BASE(path_create_directory);
      OURS(path_filestat_get);
      BASE(path_filestat_set_times);
      BASE(path_link);
      BASE(path_open);
      BASE(path_readlink);
      BASE(path_remove_directory);
      BASE(path_rename);
      BASE(path_symlink);
      BASE(path_unlink_file);
      BASE(poll_oneoff);
      BASE(proc_exit);
      BASE(proc_raise);
      OURS(random_get);
      OURS(sched_yield);
#undef BASE
#undef OURS
      rt.add<&Host::no_process3>("psiserve_process", "poll");
      rt.add<&Host::no_process1>("psiserve_process", "kill");
      rt.add<&Host::no_process3>("psiserve_process", "wait");
      rt.add<&Host::no_process3>("psiserve_process", "spawn");
   }

   // -------------------------------------------------------------- output

   std::string jsonText(std::string_view text)
   {
      std::string out = "\"";
      for (unsigned char c : text)
      {
         if (c == '"' || c == '\\')
         {
            out += '\\';
            out += static_cast<char>(c);
         }
         else if (c < 0x20)
         {
            char buf[8];
            std::snprintf(buf, sizeof(buf), "\\u%04x", c);
            out += buf;
         }
         else
            out += static_cast<char>(c);
      }
      return out + "\"";
   }

   struct Options
   {
      fs::path                 store;
      fs::path                 scratch;
      fs::path                 result;
      std::string              wasm;
      std::string              root;
      std::vector<std::string> keep;
      // Read-only folders beside "/": where in the command's view, and the
      // directory's content id. Toolchains come this way.
      std::vector<std::pair<std::string, std::string>> mounts;
      std::vector<std::string> env;
      std::vector<std::string> args;
      std::uint64_t            memory    = std::uint64_t{1} << 30;
      std::uint64_t            clock     = 0;
      std::string              seed;
      std::uint64_t            timeLimit = 0;
   };

   std::uint64_t number(std::string_view text, const char* what)
   {
      std::uint64_t value{};
      auto [end, ec] = std::from_chars(text.data(), text.data() + text.size(), value);
      if (ec != std::errc{} || end != text.data() + text.size())
         throw Failure(std::string{what} + " takes a number");
      return value;
   }

   Options parse(int argc, char** argv)
   {
      Options o;
      int     i = 1;
      auto    value = [&](const char* name) -> std::string
      {
         if (i + 1 >= argc)
            throw Failure(std::string{name} + " needs a value");
         return argv[++i];
      };
      for (; i < argc; ++i)
      {
         std::string_view a = argv[i];
         if (a == "--")
         {
            ++i;
            break;
         }
         else if (a == "--store")
            o.store = value("--store");
         else if (a == "--service")
            service = psibase::AccountNumber{value("--service")};
         else if (a == "--scratch")
            o.scratch = value("--scratch");
         else if (a == "--result")
            o.result = value("--result");
         else if (a == "--wasm")
            o.wasm = value("--wasm");
         else if (a == "--root")
            o.root = value("--root");
         else if (a == "--mount")
         {
            auto item  = value("--mount");
            auto equal = item.find('=');
            if (equal == std::string::npos || !item.starts_with("/") || equal < 2)
               throw Failure("--mount takes /path=CID");
            o.mounts.emplace_back(item.substr(0, equal), item.substr(equal + 1));
         }
         else if (a == "--keep")
            o.keep.push_back(value("--keep"));
         else if (a == "--env")
            o.env.push_back(value("--env"));
         else if (a == "--memory")
            o.memory = number(value("--memory"), "--memory");
         else if (a == "--clock")
            o.clock = number(value("--clock"), "--clock");
         else if (a == "--seed")
            o.seed = value("--seed");
         else if (a == "--time-limit")
            o.timeLimit = number(value("--time-limit"), "--time-limit");
         else
            throw Failure("unknown option " + std::string{a});
      }
      for (; i < argc; ++i)
         o.args.push_back(argv[i]);
      if (o.store.empty() || o.scratch.empty() || o.result.empty() || o.wasm.empty())
         throw Failure("--store, --scratch, --wasm and --result are required");
      if (o.args.empty())
         o.args.push_back("command");
      return o;
   }

   std::vector<char> readWholeFile(const fs::path& path)
   {
      std::ifstream in{path, std::ios::binary};
      if (!in)
         throw Failure("could not read " + path.string());
      return {std::istreambuf_iterator<char>(in), {}};
   }

   struct Outcome
   {
      std::string  status = "exited";  // exited, trapped, time-limit, refused
      std::int32_t exitCode = 0;
      std::string  message;
      bool         clockUsed  = false;
      bool         randomUsed = false;
      std::uint64_t elapsedNs = 0;
   };

   // A directory from the store laid out once and left in place, read-only,
   // for every command that mounts it: `<store>/<service>/mounts/<cid>`.
   fs::path mounted(Store& store, const std::string& cidText)
   {
      auto cid = parseCid(cidText);
      if (!cid)
         throw Failure("a mount is not a content id: " + cidText);
      auto base = store.root / service.str() / "mounts";
      auto dir  = base / cidText;
      if (fs::exists(dir))
         return dir;
      fs::create_directories(base);
      auto            building = base / (cidText + ".part" + std::to_string(::getpid()));
      std::error_code ec;
      fs::remove_all(building, ec);
      fs::create_directory(building);
      Tree unused;
      materialize(store, *cid, building, "", unused);
      // Nothing a command does may change what the next one sees.
      for (auto it = fs::recursive_directory_iterator{building}; it != fs::recursive_directory_iterator{}; ++it)
         fs::permissions(it->path(),
                         it->is_directory()
                             ? fs::perms::owner_read | fs::perms::owner_exec | fs::perms::group_read |
                                   fs::perms::group_exec | fs::perms::others_read | fs::perms::others_exec
                             : fs::perms::owner_read | fs::perms::group_read | fs::perms::others_read);
      fs::rename(building, dir, ec);
      // The folder itself last: a folder that cannot be written cannot be
      // renamed either.
      if (!ec)
         fs::permissions(dir, fs::perms::owner_read | fs::perms::owner_exec | fs::perms::group_read |
                                  fs::perms::group_exec | fs::perms::others_read | fs::perms::others_exec);
      if (ec)
      {
         // Someone else laid it out at the same moment; theirs will do.
         fs::permissions(building, fs::perms::owner_all, ec);
         fs::remove_all(building, ec);
      }
      return dir;
   }

   // The engine's compiled form of a program, kept beside the store so the
   // next run of the same program starts at once. The name says which
   // program (its content id) and which engine settings.
   constexpr std::string_view engineTag = "wt1";

   Outcome execute(const Options&                                         o,
                   const std::vector<char>&                               wasm,
                   const fs::path&                                        folder,
                   const std::vector<std::pair<std::string, fs::path>>&   mounts,
                   const fs::path&                                        compiled)
   {
      Outcome out;
      Host    host;
      host.args  = o.args;
      host.env   = o.env;
      host.clock = o.clock;
      host.seed  = psibase::sha256(o.seed.data(), o.seed.size());
      host.add_preopen("/", folder.string());
      for (const auto& [where, dir] : mounts)
         host.add_preopen(where, dir.string());

      wt::engine_options options;
      options.features |= wt::feature::multi_value | wt::feature::reference_types;
      wt::runtime<Host> rt{options};
      bind(rt);

      std::optional<wt::module> module;
      try
      {
         if (fs::exists(compiled))
         {
            try
            {
               auto bytes = readWholeFile(compiled);
               module     = rt.load(std::span{reinterpret_cast<const std::uint8_t*>(bytes.data()), bytes.size()});
            }
            catch (const std::exception&)
            {
               // From another build of the engine: compile again.
            }
         }
         if (!module)
         {
            module = rt.compile(std::span{reinterpret_cast<const std::uint8_t*>(wasm.data()), wasm.size()});
            std::error_code ec;
            fs::create_directories(compiled.parent_path(), ec);
            auto artifact = module->serialize();
            auto tmp      = compiled;
            tmp += ".part" + std::to_string(::getpid());
            {
               std::ofstream out{tmp, std::ios::binary};
               out.write(reinterpret_cast<const char*>(artifact.data()), artifact.size());
            }
            fs::rename(tmp, compiled, ec);
         }
      }
      catch (const wt::error& e)
      {
         out.status  = "refused";
         out.message = e.what();
         return out;
      }

      std::mutex              mutex;
      std::condition_variable wake;
      bool                    finished = false;
      std::atomic<bool>       timedOut = false;
      std::thread             watchdog;
      auto                    start = std::chrono::steady_clock::now();
      try
      {
         wt::instance_limits limits;
         limits.max_memory_bytes = o.memory;
         // A compiler has tens of thousands of functions reachable through its table.
         limits.max_table_elements = 4000000;
         wt::instance<Host> instance{rt, *module, host, limits};
         host.instance = &instance;
         if (o.timeLimit)
         {
            auto stop = instance.make_interrupter();
            watchdog  = std::thread{[&, stop]
                                   {
                                      std::unique_lock lock{mutex};
                                      if (!wake.wait_for(lock, std::chrono::milliseconds{o.timeLimit},
                                                         [&] { return finished; }))
                                      {
                                         timedOut = true;
                                         stop.fire();
                                      }
                                   }};
         }
         try
         {
            instance.call_discarding_results("_start");
            out.exitCode = host.exit_code;
         }
         catch (const psizam::detail::wasi_host::wasi_exit_exception& e)
         {
            out.exitCode = e.code;
         }
         catch (const wt::trap& e)
         {
            out.status   = timedOut ? "time-limit" : "trapped";
            out.message  = e.what();
            out.exitCode = 1;
         }
         host.instance = nullptr;
      }
      catch (const wt::error& e)
      {
         out.status   = timedOut ? "time-limit" : "refused";
         out.message  = e.what();
         out.exitCode = 1;
      }
      {
         std::lock_guard lock{mutex};
         finished = true;
      }
      wake.notify_all();
      if (watchdog.joinable())
         watchdog.join();
      out.elapsedNs = std::chrono::duration_cast<std::chrono::nanoseconds>(
                          std::chrono::steady_clock::now() - start)
                          .count();
      out.clockUsed  = host.clockUsed;
      out.randomUsed = host.randomUsed;
      return out;
   }

   struct Change
   {
      std::string   path;
      std::string   what;  // added, changed, removed
      Stored        file;
   };

   // What the folder holds now, against what was put there. Returns the
   // root of the directory to keep.
   OutLink collect(Store&                         store,
                   const fs::path&                dir,
                   const std::string&             prefix,
                   const Tree&                    before,
                   const std::vector<std::string>& keep,
                   std::vector<Change>&           changes,
                   std::set<std::string>&         seen)
   {
      std::map<std::string, OutLink> entries;  // in name order
      std::vector<fs::directory_entry> listing;
      for (const auto& e : fs::directory_iterator{dir})
         listing.push_back(e);
      for (const auto& e : listing)
      {
         auto name = e.path().filename().string();
         auto path = prefix.empty() ? name : prefix + "/" + name;
         auto was  = before.find(path);
         seen.insert(path);
         if (e.is_symlink())
            continue;  // not kept: links are not supported yet
         if (e.is_directory())
         {
            auto sub = collect(store, e.path(), path, before, keep, changes, seen);
            sub.name = name;
            // A directory the command made is kept only if something in it is.
            bool existed = was != before.end() && was->second.directory;
            if (existed || sub.entries > 0 || kept(keep, path))
               entries[name] = sub;
            continue;
         }
         if (!e.is_regular_file())
            continue;
         struct stat st;
         bool        touched = true;
         if (was != before.end() && !was->second.directory && ::stat(e.path().c_str(), &st) == 0)
            touched = static_cast<std::uint64_t>(st.st_size) != was->second.diskSize ||
                      timeOf(st) != was->second.diskTime;
         if (!touched)
         {
            entries[name] = {name, was->second.cid, was->second.size};
            continue;
         }
         if (!kept(keep, path))
         {
            // Temporary. A file that was there before stays as it was.
            if (was != before.end() && !was->second.directory)
               entries[name] = {name, was->second.cid, was->second.size};
            continue;
         }
         auto stored = storeFile(store, e.path());
         if (was != before.end() && !was->second.directory && was->second.cid == stored.cid)
         {
            entries[name] = {name, was->second.cid, was->second.size};
            continue;
         }
         // The size a link carries covers the node that lists the parts too.
         std::uint64_t linked = stored.size;
         if (stored.cid.codec == codecDagPb)
            linked += fs::file_size(store.pathOf(nameOf('n', stored.cid.digest)));
         entries[name] = {name, stored.cid, linked};
         changes.push_back({path, was == before.end() ? "added" : "changed", stored});
      }
      // What was there and is gone: removed if the filter keeps the path,
      // otherwise it stays as it was.
      for (const auto& [path, entry] : before)
      {
         auto slash  = path.rfind('/');
         auto parent = slash == std::string::npos ? std::string{} : path.substr(0, slash);
         if (parent != prefix || seen.count(path))
            continue;
         auto name = path.substr(slash == std::string::npos ? 0 : slash + 1);
         if (kept(keep, path))
            changes.push_back({path, "removed", {}});
         else
            entries[name] = {name, entry.cid, entry.size};
      }
      std::vector<OutLink> ordered;
      for (auto& [name, link] : entries)
         ordered.push_back(link);
      return storeDirectory(store, "", ordered);
   }

   int run(int argc, char** argv)
   {
      auto  o = parse(argc, argv);
      Store store{o.store};

      auto wasmCid = parseCid(o.wasm);
      if (!wasmCid)
         throw Failure("--wasm is not a content id");
      auto folder = o.scratch / "root";
      fs::remove_all(o.scratch);
      fs::create_directories(folder);

      Tree tree;
      if (!o.root.empty())
      {
         auto rootCid = parseCid(o.root);
         if (!rootCid)
            throw Failure("--root is not a content id");
         materialize(store, *rootCid, folder, "", tree);
      }
      // The program itself, read through the same code as any file
      auto program = o.scratch / "program.wasm";
      materializeFile(store, *wasmCid, program);
      auto wasm = readWholeFile(program);

      std::vector<std::pair<std::string, fs::path>> mounts;
      for (const auto& [where, cid] : o.mounts)
         mounts.emplace_back(where, mounted(store, cid));
      auto compiled = store.root / service.str() / "cache" /
                      (o.wasm + "." + std::string{engineTag} + ".cwasm");
      auto outcome = execute(o, wasm, folder, mounts, compiled);
      std::cout.flush();
      std::cerr.flush();

      std::vector<Change>   changes;
      std::set<std::string> seen;
      auto                  root = collect(store, folder, "", tree, o.keep, changes, seen);
      std::sort(changes.begin(), changes.end(),
                [](const Change& a, const Change& b) { return a.path < b.path; });

      std::string json = "{\n";
      json += "  \"status\": " + jsonText(outcome.status) + ",\n";
      json += "  \"exitCode\": " + std::to_string(outcome.exitCode) + ",\n";
      json += "  \"message\": " + jsonText(outcome.message) + ",\n";
      json += "  \"clockUsed\": " + std::string{outcome.clockUsed ? "true" : "false"} + ",\n";
      json += "  \"randomUsed\": " + std::string{outcome.randomUsed ? "true" : "false"} + ",\n";
      json += "  \"elapsedNs\": " + std::to_string(outcome.elapsedNs) + ",\n";
      json += "  \"outputRoot\": " + jsonText(cidToString(root.cid)) + ",\n";
      json += "  \"outputSize\": " + std::to_string(root.size) + ",\n";
      json += "  \"changes\": [";
      bool first = true;
      for (const auto& c : changes)
      {
         json += first ? "\n" : ",\n";
         first = false;
         json += "    {\"path\": " + jsonText(c.path) + ", \"change\": " + jsonText(c.what);
         if (c.what != "removed")
            json += ", \"size\": " + std::to_string(c.file.size) + ", \"cid\": " +
                    jsonText(cidToString(c.file.cid)) + ", \"sha256\": " + jsonText(hexOf(c.file.sha256));
         json += "}";
      }
      json += first ? "]\n" : "\n  ]\n";
      json += "}\n";

      auto          tmp = o.result;
      tmp += ".tmp";
      {
         std::ofstream out{tmp, std::ios::binary};
         out << json;
      }
      fs::rename(tmp, o.result);
      fs::remove_all(o.scratch);
      return 0;
   }
}  // namespace

int main(int argc, char** argv)
{
   try
   {
      return run(argc, argv);
   }
   catch (const std::exception& e)
   {
      std::cerr << "psibase-wasi-run: " << e.what() << "\n";
      return 2;
   }
}
