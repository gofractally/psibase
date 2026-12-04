#pragma once

// The process statistics of /native/admin/perf on macOS: resident memory by
// group and the processor time of each thread. Node-local; not consensus.
//
// The algorithm, with the reason for every step and what differs from the
// Linux numbers, is described ONCE: in the module comment of
// rust/node/psinode-http/src/perf.rs ("macOS"). The Rust node's
// implementation is in that file; this is the same one, and the step
// numbers in the comments below are that comment's. Change the two
// together.
//
// Header only, and without anything of psinode's, so that it can be built
// alone (programs/psinode/tests/mach_perf_main.cpp prints the numbers of
// its own process).

#ifdef __APPLE__

#include <libproc.h>
#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <pthread.h>
#include <sys/proc_info.h>
#include <sys/sysctl.h>
#include <unistd.h>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

// XNU bsd/sys/proc_info.h; not in the SDK's copy. The next region at or
// after an address that maps a file.
#ifndef PROC_PIDREGIONPATHINFO2
#define PROC_PIDREGIONPATHINFO2 22
#endif

namespace psibase::mach_perf
{
   enum class Group
   {
      database,
      code,
      data,
      wasmMemory,
      wasmCode,
   };

   // An address range the caller knows the group of.
   struct Range
   {
      std::uint64_t begin;
      std::uint64_t end;
      Group         group;
   };

   // Resident bytes per group, by pages_resident (steps 1 to 3).
   struct RegionSums
   {
      std::uint64_t database   = 0;
      std::uint64_t code       = 0;
      std::uint64_t data       = 0;
      std::uint64_t wasmMemory = 0;
      std::uint64_t wasmCode   = 0;
      // Regions that map a file, as step 2 found them. 0: step 3.
      std::uint32_t files = 0;

      void add(Group group, std::uint64_t bytes)
      {
         switch (group)
         {
            case Group::database:
               database += bytes;
               break;
            case Group::code:
               code += bytes;
               break;
            case Group::data:
               data += bytes;
               break;
            case Group::wasmMemory:
               wasmMemory += bytes;
               break;
            case Group::wasmCode:
               wasmCode += bytes;
               break;
         }
      }
   };

   // What the endpoint reports (the node's MemStats). Bytes.
   struct Memory
   {
      // No value: attribution "unavailable" (step 3).
      std::optional<std::uint64_t> database;
      std::uint64_t                code         = 0;
      std::uint64_t                data         = 0;
      std::uint64_t                wasmMemory   = 0;
      std::uint64_t                wasmCode     = 0;
      std::uint64_t                unclassified = 0;
      // What the measurement was made from.
      std::uint64_t residentSize = 0;
      RegionSums    sums;

      std::uint64_t sum() const
      {
         return database.value_or(0) + code + data + wasmMemory + wasmCode + unclassified;
      }
   };

   // `file` is inside `directory`, by path components (as
   // psibase::storage::databaseMapping, without what only /proc/self/smaps
   // needs: its escapes and its " (deleted)").
   inline bool databaseMapping(const std::filesystem::path& file,
                               const std::filesystem::path& directory)
   {
      if (!directory.is_absolute())
         return false;
      auto filePart = file.begin();
      for (auto part = directory.begin(); part != directory.end(); ++part, ++filePart)
         if (filePart == file.end() || *filePart != *part)
            return false;
      return filePart != file.end();
   }

   // Step 0: footprint mode is on from construction to destruction.
   // `ok()` is false if the kernel does not have it.
   class FootprintMode
   {
     public:
      FootprintMode() : _one(mutex()) { _ok = set(1, _before); }
      ~FootprintMode()
      {
         int ignored;
         if (_ok)
            set(_before, ignored);
      }
      FootprintMode(const FootprintMode&)            = delete;
      FootprintMode& operator=(const FootprintMode&) = delete;
      bool           ok() const { return _ok; }

     private:
      // The flag is the process's: one measurement at a time, or the end
      // of one would turn it off under another.
      static std::mutex& mutex()
      {
         static std::mutex m;
         return m;
      }
      static bool set(int value, int& before)
      {
         std::size_t beforeSize = sizeof(before);
         return ::sysctlbyname("vm.self_region_footprint", &before, &beforeSize, &value,
                               sizeof(value)) == 0;
      }
      std::lock_guard<std::mutex> _one;
      int                         _before = 0;
      bool                        _ok     = false;
   };

   // A region with the full info: where it is and what the kernel counted
   // in it.
   struct Region
   {
      std::uint64_t                   address;
      std::uint64_t                   size;
      vm_region_submap_info_data_64_t info;
   };

   // The region at or after `address`, looking into submaps from `depth`
   // down.
   inline std::optional<Region> regionAt(std::uint64_t address, natural_t depth)
   {
      mach_vm_address_t at = address;
      while (true)
      {
         mach_vm_size_t                  size = 0;
         vm_region_submap_info_data_64_t info;
         mach_msg_type_number_t          count = VM_REGION_SUBMAP_INFO_COUNT_64;
         if (::mach_vm_region_recurse(mach_task_self(), &at, &size, &depth,
                                      reinterpret_cast<vm_region_recurse_info_t>(&info),
                                      &count) != KERN_SUCCESS)
            return std::nullopt;
         if (info.is_submap)
         {
            ++depth;
            continue;
         }
         return Region{at, size, info};
      }
   }

   struct FileRegion
   {
      std::uint64_t address;
      std::uint64_t size;
      std::string   file;
   };

   // The next region at or after `address` that maps a file.
   inline std::optional<FileRegion> fileRegionAt(std::uint64_t address)
   {
      struct proc_regionwithpathinfo info;
      int n = ::proc_pidinfo(::getpid(), PROC_PIDREGIONPATHINFO2, address, &info, sizeof(info));
      if (n < static_cast<int>(sizeof(info)))
         return std::nullopt;
      const char* path = info.prp_vip.vip_path;
      return FileRegion{info.prp_prinfo.pri_address, info.prp_prinfo.pri_size,
                        std::string(path, ::strnlen(path, sizeof(info.prp_vip.vip_path)))};
   }

   // Steps 1 to 3. `ranges` must be sorted by `begin`. `directory`: the
   // database directory, resolved (weakly_canonical). Call it in
   // footprint mode.
   inline RegionSums walkRegions(const std::vector<Range>&    ranges,
                                 const std::filesystem::path& directory)
   {
      RegionSums          sums;
      const std::uint64_t page = static_cast<std::uint64_t>(::getpagesize());

      // Step 1.
      std::uint64_t cursor = 0;
      for (const auto& range : ranges)
      {
         cursor = std::max(cursor, range.begin);
         while (cursor < range.end)
         {
            auto region = regionAt(cursor, 0);
            if (!region || region->address >= range.end || region->size == 0)
               break;
            sums.add(range.group, std::uint64_t{region->info.pages_resident} * page);
            cursor = region->address + region->size;
         }
      }

      // Step 2.
      std::uint64_t address = 0;
      while (auto found = fileRegionAt(address))
      {
         ++sums.files;
         const std::uint64_t start = found->address;
         const std::uint64_t end   = start + found->size;
         if (found->size == 0 || end <= address)
            break;
         address    = end;
         auto first = std::partition_point(ranges.begin(), ranges.end(),
                                           [start](const Range& r) { return r.end <= start; });
         if (first != ranges.end() && first->begin < end)
            continue;
         // Another thread may have changed the map in between: the answer
         // counts only if it is for the same region.
         auto region = regionAt(start, 0);
         if (!region || region->address != start)
            continue;
         Group group;
         if (databaseMapping(std::filesystem::path(found->file), directory))
            group = Group::database;
         else if (region->info.protection & VM_PROT_EXECUTE)
            group = Group::code;
         else
            group = Group::data;
         sums.add(group, std::uint64_t{region->info.pages_resident} * page);
      }
      return sums;
   }

   // Steps 3 and 4.
   inline Memory combine(const RegionSums& sums, std::uint64_t residentSize)
   {
      Memory result;
      if (sums.files != 0)
         result.database = sums.database;
      result.code       = sums.code;
      result.data       = sums.data;
      result.wasmMemory = sums.wasmMemory;
      result.wasmCode   = sums.wasmCode;
      const std::uint64_t grouped =
          sums.database + sums.code + sums.data + sums.wasmMemory + sums.wasmCode;
      result.unclassified = residentSize > grouped ? residentSize - grouped : 0;
      result.residentSize = residentSize;
      result.sums         = sums;
      return result;
   }

   // One measurement, not cached. No value: step 0 failed, or the task's
   // totals cannot be read.
   inline std::optional<Memory> measureMemory(const std::vector<Range>&    ranges,
                                              const std::filesystem::path& directory)
   {
      RegionSums sums;
      {
         FootprintMode mode;
         if (!mode.ok())
            return std::nullopt;
         sums = walkRegions(ranges, directory);
      }
      // Step 4.
      task_vm_info_data_t    info;
      mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
      if (::task_info(mach_task_self(), TASK_VM_INFO, reinterpret_cast<task_info_t>(&info),
                      &count) != KERN_SUCCESS)
         return std::nullopt;
      return combine(sums, info.resident_size);
   }

   // A thread of this process. Times in microseconds.
   struct Thread
   {
      std::uint64_t id = 0;
      std::string   name;
      std::uint64_t user   = 0;
      std::uint64_t system = 0;
   };

   // The id of the calling thread, as Thread::id.
   inline std::uint64_t currentThreadId()
   {
      std::uint64_t id = 0;
      ::pthread_threadid_np(nullptr, &id);
      return id;
   }

   inline std::optional<Thread> readThread(thread_act_t port)
   {
      Thread                 result;
      thread_identifier_info ident;
      mach_msg_type_number_t count = THREAD_IDENTIFIER_INFO_COUNT;
      if (::thread_info(port, THREAD_IDENTIFIER_INFO, reinterpret_cast<thread_info_t>(&ident),
                        &count) != KERN_SUCCESS)
         return std::nullopt;
      result.id = ident.thread_id;

      thread_basic_info basic;
      count = THREAD_BASIC_INFO_COUNT;
      if (::thread_info(port, THREAD_BASIC_INFO, reinterpret_cast<thread_info_t>(&basic),
                        &count) != KERN_SUCCESS)
         return std::nullopt;
      auto micros = [](const time_value_t& t)
      {
         return static_cast<std::uint64_t>(std::max(t.seconds, 0)) * 1000000 +
                static_cast<std::uint64_t>(std::max(t.microseconds, 0));
      };
      result.user   = micros(basic.user_time);
      result.system = micros(basic.system_time);

      thread_extended_info extended;
      count = THREAD_EXTENDED_INFO_COUNT;
      if (::thread_info(port, THREAD_EXTENDED_INFO, reinterpret_cast<thread_info_t>(&extended),
                        &count) == KERN_SUCCESS)
         result.name.assign(extended.pth_name,
                            ::strnlen(extended.pth_name, sizeof(extended.pth_name)));
      return result;
   }

   // "Threads". A thread that ended between the list and its query is left
   // out. Every port the kernel hands out is released, and the list.
   inline std::optional<std::vector<Thread>> threads()
   {
      thread_act_array_t     list  = nullptr;
      mach_msg_type_number_t count = 0;
      if (::task_threads(mach_task_self(), &list, &count) != KERN_SUCCESS)
         return std::nullopt;
      std::vector<Thread> result;
      result.reserve(count);
      for (mach_msg_type_number_t i = 0; i < count; ++i)
      {
         if (auto thread = readThread(list[i]))
            result.push_back(std::move(*thread));
         ::mach_port_deallocate(mach_task_self(), list[i]);
      }
      ::mach_vm_deallocate(mach_task_self(), reinterpret_cast<mach_vm_address_t>(list),
                           mach_vm_size_t{count} * sizeof(thread_act_t));
      return result;
   }

   // The group of a thread: the Linux rule (getThreadInfo), with the
   // node's own thread named by the caller.
   inline std::string_view threadGroup(bool isChain, std::string_view name)
   {
      if (isChain)
         return "chain";
      if (name.starts_with("http"))
         return "http";
      if (name.starts_with("swap"))
         return "database";
      return "";
   }
}  // namespace psibase::mach_perf

#endif  // __APPLE__
