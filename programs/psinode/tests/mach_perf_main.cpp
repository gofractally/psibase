// MachPerf.hpp against a process that knows what it holds: the same checks
// as the macOS tests of rust/node/psinode-http/src/perf.rs. Prints the
// numbers of its own process; exits 1 if a check fails.
//
// Alone:  clang++ -std=c++20 -O2 -I programs/psinode \
//             programs/psinode/tests/mach_perf_main.cpp -o mach_perf && ./mach_perf

#ifndef __APPLE__
int main()
{
   return 0;
}
#else

#include "../MachPerf.hpp"

#include <fcntl.h>
#include <sys/mman.h>

#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <string>
#include <system_error>
#include <thread>

namespace mp = psibase::mach_perf;

namespace
{
   const std::uint64_t MB       = 1 << 20;
   int                 failures = 0;

   void check(bool ok, const char* what)
   {
      std::printf("%s: %s\n", ok ? "ok  " : "FAIL", what);
      if (!ok)
         ++failures;
   }

   // Maps a new file of `len` bytes and reads the pages of its first
   // `touch` bytes.
   void* mapFile(const std::filesystem::path& path, std::size_t len, std::size_t touch)
   {
      int fd = ::open(path.c_str(), O_RDWR | O_CREAT | O_TRUNC, 0600);
      if (fd < 0)
         std::abort();
      std::vector<char> ones(len, 1);
      if (::write(fd, ones.data(), len) != static_cast<ssize_t>(len))
         std::abort();
      void* p = ::mmap(nullptr, len, PROT_READ, MAP_SHARED, fd, 0);
      ::close(fd);
      if (p == MAP_FAILED)
         std::abort();
      volatile const char* bytes = static_cast<const char*>(p);
      long                 sum   = 0;
      for (std::size_t i = 0; i < touch; i += 4096)
         sum += bytes[i];
      if (sum != static_cast<long>(touch / 4096))
         std::abort();
      return p;
   }

   void print(const char* label, const mp::Memory& m)
   {
      std::printf(
          "%s: database %llu code %llu data %llu wasmMemory %llu wasmCode %llu unclassified %llu"
          " | sum %llu resident_size %llu | file regions %u\n",
          label, static_cast<unsigned long long>(m.database.value_or(0)),
          static_cast<unsigned long long>(m.code), static_cast<unsigned long long>(m.data),
          static_cast<unsigned long long>(m.wasmMemory),
          static_cast<unsigned long long>(m.wasmCode),
          static_cast<unsigned long long>(m.unclassified),
          static_cast<unsigned long long>(m.sum()),
          static_cast<unsigned long long>(m.residentSize), m.sums.files);
   }
}  // namespace

int main()
{
   // In the temporary folder ($TMPDIR), and removed however main ends
   struct Folder
   {
      ~Folder()
      {
         std::error_code ec;
         if (!path.empty())
            std::filesystem::remove_all(path, ec);
      }
      std::filesystem::path path;
   } folder;
   auto pattern = (std::filesystem::temp_directory_path() / "psinode-mach-perf.XXXXXX").string();
   if (!::mkdtemp(pattern.data()))
      return 1;
   folder.path      = pattern;
   const auto temp  = std::filesystem::weakly_canonical(folder.path);
   const auto db    = temp / "db";
   const auto other = temp / "db-other";
   std::filesystem::create_directory(db);
   std::filesystem::create_directory(other);

   check(mp::databaseMapping("/a/db/data/segs", "/a/db"), "a file inside the directory");
   check(!mp::databaseMapping("/a/db-other/segs", "/a/db"), "db-other is not inside db");
   check(!mp::databaseMapping("/a/db", "/a/db"), "the directory is not inside itself");

   const std::size_t len    = 4 * MB;
   const auto        before = mp::measureMemory({}, db);
   check(before.has_value(), "footprint mode and the task's totals are available");
   if (!before)
      return 1;
   print("before", *before);
   check(before->database == std::uint64_t{0}, "no database file is mapped yet");

   void* inDb    = mapFile(db / "segs", len, len);
   void* inOther = mapFile(other / "segs", 2 * len, 2 * len);
   // Anonymous memory, written: unclassified. And 8 MB the caller knows
   // the group of.
   const std::size_t anonymousSize = 64 * MB;
   void* anonymous = ::mmap(nullptr, anonymousSize, PROT_READ | PROT_WRITE,
                            MAP_PRIVATE | MAP_ANON, -1, 0);
   void* wasm = ::mmap(nullptr, 2 * len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
   if (anonymous == MAP_FAILED || wasm == MAP_FAILED)
      return 1;
   std::memset(anonymous, 7, anonymousSize);
   std::memset(wasm, 7, 2 * len);
   const auto wasmBegin = reinterpret_cast<std::uint64_t>(wasm);

   const auto start = std::chrono::steady_clock::now();
   const auto after =
       mp::measureMemory({{wasmBegin, wasmBegin + 2 * len, mp::Group::wasmMemory}}, db);
   const auto cost = std::chrono::duration_cast<std::chrono::microseconds>(
       std::chrono::steady_clock::now() - start);
   if (!after)
      return 1;
   print("after ", *after);
   std::printf("one measurement: %lld us\n", static_cast<long long>(cost.count()));
   check(after->database == std::uint64_t{len}, "the 4 MB file in db, all read: database, exactly");
   check(after->data >= before->data + 2 * len - MB, "the 8 MB file in db-other: data");
   check(after->code > 0, "the program's own text: code");
   check(after->wasmMemory >= 2 * len, "the 8 MB range given as wasm memory");
   check(after->wasmCode == 0, "no wasm code");
   check(after->unclassified >= anonymousSize, "64 MB anonymous: unclassified");
   check(after->sum() == after->residentSize, "the groups add up to resident_size");
   check(after->sums.files >= 3 && after->sums.files < 200, "a few file regions, not every region");

   // A file whose pages are all in the file cache and of which this
   // process has read the first quarter: what counts is what the process
   // has mapped. (The kernel maps some neighbours of a page it faults in:
   // 1 MB of allowance. The whole file would be 16 MB more.)
   void*      partly = mapFile(db / "partly", 4 * len, len);
   const auto third  = mp::measureMemory({}, db);
   if (!third)
      return 1;
   print("partly", *third);
   check(*third->database >= 2 * len && *third->database <= 2 * len + MB,
         "a quarter of a 16 MB file read: 4 MB more database, not 16");

   // Threads.
   std::atomic<bool>          stop{false};
   std::atomic<std::uint64_t> busyId{0};
   std::thread                busy(
       [&]
       {
          ::pthread_setname_np("http-perf-test");
          busyId = mp::currentThreadId();
          volatile std::uint64_t x = 0;
          while (!stop)
             x = x * 6364136223846793005ull + 1;
       });
   std::this_thread::sleep_for(std::chrono::milliseconds(100));
   const auto threads = mp::threads();
   stop               = true;
   busy.join();
   check(threads.has_value(), "the threads are listed");
   bool found = false, self = false;
   if (threads)
   {
      for (const auto& t : *threads)
      {
         std::printf("thread %llu \"%s\" user %llu us system %llu us group \"%s\"\n",
                     static_cast<unsigned long long>(t.id), t.name.c_str(),
                     static_cast<unsigned long long>(t.user),
                     static_cast<unsigned long long>(t.system),
                     std::string(mp::threadGroup(t.id == mp::currentThreadId(), t.name)).c_str());
         if (t.name == "http-perf-test")
            found = t.id == busyId && t.user >= 50000 && mp::threadGroup(false, t.name) == "http";
         if (t.id == mp::currentThreadId())
            self = true;
      }
   }
   check(found, "the busy thread, by its name, with at least 50 ms of user time, group http");
   check(self, "the calling thread is listed");

   // task_threads gives a send right per thread on every call: each must
   // be given back, or the count on this thread's port grows without end.
   auto refs = [](mach_port_t port)
   {
      mach_port_urefs_t n = 0;
      ::mach_port_get_refs(mach_task_self(), port, MACH_PORT_RIGHT_SEND, &n);
      return n;
   };
   mach_port_t me          = ::mach_thread_self();
   const auto  refsBefore  = refs(me);
   for (int i = 0; i < 100; ++i)
      mp::threads();
   check(refs(me) == refsBefore, "100 calls leave no thread port reference behind");
   ::mach_port_deallocate(mach_task_self(), me);

   ::munmap(inDb, len);
   ::munmap(inOther, 2 * len);
   ::munmap(partly, 4 * len);
   ::munmap(anonymous, anonymousSize);
   ::munmap(wasm, 2 * len);
   return failures == 0 ? 0 : 1;
}

#endif
