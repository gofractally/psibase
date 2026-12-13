#pragma once

#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <mutex>
#include <optional>
#include <psibase/storage.hpp>
#include <span>
#include <string>
#include <vector>

namespace psibase
{
   // Where compiled-module records are kept. A store holds opaque records by
   // key and promises nothing about their content: NativeAotCache checks every
   // record it reads. All members may be called from any thread at once.
   struct NativeArtifactStore
   {
      using Key                      = std::array<std::uint8_t, 32>;
      virtual ~NativeArtifactStore() = default;
      virtual bool                             usable() const noexcept          = 0;
      virtual std::optional<std::vector<char>> read(const Key& key) noexcept    = 0;
      virtual void write(const Key& key, std::span<const char> record) noexcept = 0;
      virtual void erase(const Key& key) noexcept                               = 0;
      // For the one log line about a store that is not usable: what was
      // found where a usable store was expected. Empty if the store is
      // usable or has nothing to say.
      virtual std::string unusableBecause() const { return {}; }
      // For a log line: a record that read() found under a key it was asked
      // for, did not return and erased, because nobody vouches for what it
      // holds. Each such record is returned once.
      virtual std::optional<std::string> takeRefusedRecord() noexcept { return std::nullopt; }
   };

   // Records as files in a directory private to the user. Any number of
   // processes may share one directory: a record becomes visible by rename.
   //
   // What a record holds is native code that is executed as it is, and the
   // digest NativeAotCache adds shows that a record is whole, not who wrote
   // it. So the rule is about who can write, and it is the same rule as the
   // Rust node's and tools' (rust/node/psizam, engine/cache.rs), which share
   // the directory:
   //
   //  - The directory is used only if it is a directory, reached through no
   //    link but the system's own, that belongs to the user the process runs
   //    as (the effective user) and that neither group nor others can write
   //    to. One that meets this with another mode (0755, as a program that
   //    did not know the rule made it) is set to 0700 and used. A missing
   //    one is made, 0700. Anything else is not used: usable() is false,
   //    nothing is read or written, and unusableBecause() says what was
   //    found.
   //  - A record is used only if it is a regular file of that user that
   //    neither group nor others can write to, has no other name and is
   //    neither empty nor larger than maxRecordSize. It is opened without
   //    following a link and judged by what the open file says. One that
   //    meets this with another mode (0644) is set to 0600 and used. One
   //    that belongs to somebody else or that others can write to is erased
   //    and not loaded (takeRefusedRecord). Records are written 0600, under
   //    a name of their own, and renamed into place.
   class NativeAotDirectory final : public NativeArtifactStore
   {
     public:
      // Largest record read or written.
      static constexpr std::size_t maxRecordSize = 256u * 1024u * 1024u + 64u;
      // What a directory must be, for the log line about one that is not.
      static constexpr const char* requirement =
          "it must be a directory of this user that nobody else can write to (mode 0700)";

      explicit NativeAotDirectory(const std::filesystem::path& directory) noexcept;
      ~NativeAotDirectory();
      NativeAotDirectory(const NativeAotDirectory&)            = delete;
      NativeAotDirectory& operator=(const NativeAotDirectory&) = delete;

      bool                             usable() const noexcept override;
      std::optional<std::vector<char>> read(const Key& key) noexcept override;
      void write(const Key& key, std::span<const char> record) noexcept override;
      void erase(const Key& key) noexcept override;
      std::string                unusableBecause() const override;
      std::optional<std::string> takeRefusedRecord() noexcept override;

     private:
      void refuse(const char* name, unsigned mode, unsigned owner) noexcept;

      int directory = -1;
      // The directory's path, for what is said about it.
      std::string where;
      // What the constructor found, if it found no directory to use.
      std::string found;
      // Records erased and not yet reported.
      std::mutex               refusedMutex;
      std::vector<std::string> refused;
   };

   // Records under a root of the node's own database: what a node uses. The
   // root (storage::cache_root, engine root 2) is beside the chain's roots and
   // no part of the chain: it is in no state hash, snapshot, revision or fork,
   // a reverted block reverts nothing here, and clearing it costs recompiles
   // and nothing else. storage.hpp says how it is written beside the chain's
   // writer without either waiting for the other, how it is read without
   // waiting for a writer, and that it is never flushed.
   //
   // Size. An entry is not removed when its code is: the row can be removed
   // by a speculative run that never lands or by a block that is later
   // reverted, the same code can be a node-local service, and one code has
   // an entry per set of limits it was compiled under, which the removal
   // does not name. Instead the store is bounded: what it holds never
   // exceeds maxBytes, and making room evicts the least recently used
   // records (read or written in this run; those not yet touched since the
   // database was opened go first). A record larger than maxBytes is not
   // kept. The space of an evicted record goes back to the database's
   // allocator and is reused by later writes, of the chain or of the cache;
   // the files do not shrink. The engine stores a value of any size up to
   // 4 GiB as chunks of just under 32 MiB, so no artifact needs splitting.
   //
   // The accounting (what is held, how large, how recently used) is in
   // memory, rebuilt from the root when the store is made, and guarded by a
   // mutex a reader only ever tries: it is never what a read waits for.
   class NativeAotDatabase final : public NativeArtifactStore
   {
     public:
      static constexpr std::uint64_t defaultMaxBytes = std::uint64_t(4) << 30;

      explicit NativeAotDatabase(storage::cache_root root,
                                 std::uint64_t       maxBytes = defaultMaxBytes) noexcept;
      ~NativeAotDatabase();
      NativeAotDatabase(const NativeAotDatabase&)            = delete;
      NativeAotDatabase& operator=(const NativeAotDatabase&) = delete;

      bool                             usable() const noexcept override;
      std::optional<std::vector<char>> read(const Key& key) noexcept override;
      void write(const Key& key, std::span<const char> record) noexcept override;
      void erase(const Key& key) noexcept override;
      // Removes every record.
      void clear() noexcept;

      // Bytes of records held, and how many.
      std::uint64_t bytes() const noexcept;
      std::size_t   entries() const noexcept;

     private:
      struct Impl;
      std::unique_ptr<Impl> impl;
   };

   // Compiled modules kept between runs: native code an engine executes as it
   // is. The cache therefore returns only content it has verified. A record is
   //
   //    artifact || key || SHA-256(artifact || key)
   //
   // and load() returns the artifact only if the digest matches and the key is
   // the one asked for. Anything else (truncated, altered, written before
   // records carried a digest, moved from another key) is erased and reported
   // with one log line, and the caller compiles again. The digest detects
   // damage; it is not a signature, so the store must still be writable only
   // by the user the node runs as.
   //
   // What the key covers (the code, the limits it was admitted under, the
   // engine's options and build) is the caller's: an artifact loaded under a
   // key is exactly what was stored under it.
   class NativeAotCache
   {
     public:
      using Key                                    = NativeArtifactStore::Key;
      static constexpr std::size_t maxArtifactSize = 256u * 1024u * 1024u;

      explicit NativeAotCache(const std::filesystem::path& directory) noexcept;
      explicit NativeAotCache(std::unique_ptr<NativeArtifactStore> store) noexcept;
      ~NativeAotCache();
      NativeAotCache(const NativeAotCache&)            = delete;
      NativeAotCache& operator=(const NativeAotCache&) = delete;

      bool                             usable() const noexcept;
      // NativeArtifactStore::unusableBecause.
      std::string                      unusableBecause() const;
      std::optional<std::vector<char>> load(const Key& key) const noexcept;
      void store(const Key& key, std::span<const char> artifact) const noexcept;
      void remove(const Key& key) const noexcept;

      // Records load() found damaged and erased, since this object was made.
      std::uint64_t discarded() const noexcept { return discardedCount.load(); }

     private:
      std::unique_ptr<NativeArtifactStore> records;
      mutable std::atomic<std::uint64_t>   discardedCount{0};
   };
}  // namespace psibase
