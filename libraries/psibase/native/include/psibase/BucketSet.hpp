#pragma once

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/db.hpp>
#include <string_view>
#include <vector>

namespace psibase
{
   struct Bucket
   {
      DbId                              db;
      std::vector<char>                 prefix;
      KvMode                            mode = KvMode::none;
      explicit                          operator bool() const { return mode != KvMode::none; }
      std::vector<char>                 key(std::span<const char>) const;
      std::optional<Database::KVResult> trimResult(std::optional<Database::KVResult> result) const;

      bool isRead() const { return mode == KvMode::read || mode == KvMode::readWrite; }
      bool isWrite() const { return mode == KvMode::write || mode == KvMode::readWrite; }

      std::string to_string() const;

      friend bool operator==(const Bucket&, const Bucket&) = default;
   };

   // How kvClose refuses a handle the table started with
   // (doc/consensus/host-api.md, "The two handles a service starts with").
   // Rust: STARTING_HANDLES_STAY of psinode-native's bucket_set.rs.
   inline constexpr std::string_view startingHandlesStay =
       "the handles a service starts with cannot be closed";

   struct BucketSet
   {
      std::vector<Bucket> buckets;
      // How many handles the table started with (startingWith). They have
      // the numbers below this, and they are never closed, so those
      // numbers are never free.
      std::size_t started = 0;

      // The table of an instance that starts with `entries` open: they have
      // the numbers from 0, in their order, for the life of the table. What
      // the entries are is not decided here (startingHandles).
      static BucketSet startingWith(std::vector<Bucket> entries);

      KvHandle open(DbId db, std::vector<char> prefix, KvMode mode, std::uint32_t limit);
      std::vector<KvHandle> add(std::vector<Bucket>&& buckets, std::uint32_t limit);
      void                  close(KvHandle handle);

      const Bucket& operator[](KvHandle handle) const;
   };

   struct DbMode;

   // The handles an instance of `account` starts with, in the run mode it
   // is made in (doc/consensus/host-api.md, "The two handles a service
   // starts with"). They are the first entries of its table, numbers 0 and
   // 1, before any of its code runs:
   //
   // - 0: the service's own rows, read and write. The prefix is the
   //   account's number as 8 bytes, most significant first.
   // - 1: its family's rows, read only. The prefix is the first 7 of those
   //   bytes: the account whose last byte is 0 and its sub-accounts.
   //
   // Both are of the service database; on an index thread, of that
   // thread's `events` database in its place. A verify run has neither:
   // such code reads no database.
   //
   // Nothing is asked and nothing is read to make them: they follow from
   // the account and the run mode. What may be done through them is
   // decided where it is for every handle, at each use.
   // Rust: starting_handles of psinode-native's db_mode.rs.
   std::vector<Bucket> startingHandles(AccountNumber account, const DbMode& dbMode);
}  // namespace psibase
