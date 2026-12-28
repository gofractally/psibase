#pragma once

#include <boost/mp11/algorithm.hpp>
#include <boost/mp11/list.hpp>
#include <compare>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <optional>
#include <psibase/api.hpp>
#include <psibase/blob.hpp>
#include <psibase/serviceState.hpp>
#include <psio/get_type_name.hpp>
#include <psio/buffer.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <span>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

namespace psibase
{
   class UniqueKvHandle
   {
     public:
      UniqueKvHandle() : value(KvHandle::invalid) {}
      explicit UniqueKvHandle(KvHandle value) : value(value) {}
      UniqueKvHandle(UniqueKvHandle&& other) : value(other.value)
      {
         other.value = KvHandle::invalid;
      }
      UniqueKvHandle& operator=(UniqueKvHandle&& other)
      {
         UniqueKvHandle tmp(std::move(other));
         std::swap(value, tmp.value);
         return *this;
      }
      ~UniqueKvHandle()
      {
         if (value != KvHandle::invalid)
         {
            kvClose(value);
         }
      }
      operator KvHandle() const { return value; }

      friend std::uint32_t psibaseExport(const UniqueKvHandle& self, std::vector<KvHandle>& handles)
      {
         auto result = handles.size();
         handles.push_back(self.value);
         return result;
      }

      friend UniqueKvHandle psibaseImport(const UniqueKvHandle*,
                                          std::uint32_t                value,
                                          const std::vector<KvHandle>& handles)
      {
         return UniqueKvHandle{handles.at(value)};
      }

     private:
      KvHandle value;
   };

   // Eventually replace uses with <=> once the standard library
   // catches up with C++20
   // Maybe not; char is signed
   // TODO: consider a global replace of vector<char> with vector<uint8_t>, including in psio
   template <typename T>
   std::weak_ordering compare_wknd(const T& lhs, const T& rhs)
   {
      auto cmp = compare_blob(lhs, rhs);
      if (cmp < 0)
         return std::weak_ordering::less;
      else if (cmp > 0)
         return std::weak_ordering::greater;
      else
         return std::weak_ordering::equivalent;
   }

   namespace detail
   {
      /// Reads the row that `key` of an index names into `row`: the row
      /// itself in a primary index; in a secondary index the row under
      /// `key` is the key of the primary row, which is then read. Returns
      /// false if the index has no such key.
      template <typename C>
      bool readIndexed(KvHandle db, std::span<const char> key, bool isSecondary, C& row)
      {
         if (!isSecondary)
            return kvGetInto(db, key, row);
         // No longer than a key may be
         char primary[128];
         auto size = raw::kvGet(db, key.data(), key.size(), primary, sizeof(primary), 0);
         if (size < 0)
            return false;
         check(static_cast<std::uint64_t>(size) <= sizeof(primary) &&
                   kvGetInto(db, std::span<const char>{primary, static_cast<std::size_t>(size)},
                             row),
               "primary key not found");
         return true;
      }
   }  // namespace detail

   // THE BUFFER RULE OF THE ITERATORS. `free` does nothing in a service
   // linked the default way, so an iterator allocates nothing for a step
   // and asks the node to allocate nothing: every step is one scan of one
   // row, keys only, written into the ONE answer buffer the instance
   // reuses for all its reads (`internal::answerBuffer` in api.hpp, which
   // grows only when a scan's `need` says so; a step never makes it grow:
   // the answer of a one-row scan of keys is at most 151 bytes). The key
   // found is copied from there into the iterator's own key, whose storage
   // is reused from step to step.
   //
   // Nothing of a row is kept: dereferencing reads the row by a point read
   // through the same buffer, and each step is a fresh search from the
   // key the iterator stands at. So an iterator sees every write made
   // since it last moved, as it always has.
   class kv_raw_iterator
   {
     public:
      kv_raw_iterator(KvHandle            db,
                      std::vector<char>&& key,
                      std::size_t         prefix_size,
                      bool                is_secondary,
                      bool                is_end)
          : db(db),
            key(std::move(key)),
            prefix_size(prefix_size),
            is_secondary(is_secondary),
            is_end(is_end)
      {
         check(prefix_size <= this->key.size(), "prefix is longer than key");
      }
      kv_raw_iterator& operator++()
      {
         // From a row: the first row after it. From the end, or from a
         // key it was moved to: the first row at or after the key.
         set(kvGreaterEqualRow(db, key, prefix_size, 0, !is_end));
         return *this;
      }
      kv_raw_iterator operator++(int)
      {
         kv_raw_iterator result(*this);
         ++*this;
         return result;
      }
      kv_raw_iterator& operator--()
      {
         set(is_end ? kvMaxRow(db, key, 0) : kvLessThanRow(db, key, prefix_size, 0));
         return *this;
      }
      kv_raw_iterator operator--(int)
      {
         kv_raw_iterator result(*this);
         --*this;
         return result;
      }
      template <typename C>
      void read(C& c) const
      {
         //static_assert(C::value_type is char, unsigned char, or std::byte);
         check(detail::readIndexed(db, key, is_secondary, c), "no such key");
      }
      template <typename T>
      void read(psio::shared_pssz<T>& p) const
      {
         std::vector<char> buf;
         read(buf);
         // A row is stored as it was packed by this table
         p = psio::shared_pssz<T>::unchecked(std::move(buf));
      }
      std::uint32_t value_size() const
      {
         if (is_secondary)
         {
            char primary[128];
            auto size = raw::kvGet(db, key.data(), key.size(), primary, sizeof(primary), 0);
            check(size >= 0, "no such key");
            check(static_cast<std::uint64_t>(size) <= sizeof(primary), "primary key not found");
            auto row =
                kvGetSizeRaw(db, std::span<const char>{primary, static_cast<std::size_t>(size)});
            check(row.has_value(), "primary key not found");
            return *row;
         }
         auto row = kvGetSizeRaw(db, key);
         check(row.has_value(), "no such key");
         return *row;
      }
      std::vector<char> operator*() const
      {
         std::vector<char> result;
         read(result);
         return result;
      }
      // end iterators with the same prefix are equal
      // non-end iterators with the same key are equal
      friend std::weak_ordering operator<=>(const kv_raw_iterator& lhs, const kv_raw_iterator& rhs)
      {
         if (lhs.is_end != rhs.is_end)
            return lhs.is_end <=> rhs.is_end;
         //return lhs.key <=> rhs.key;
         return compare_wknd(lhs.key, rhs.key);
      }
      friend bool operator==(const kv_raw_iterator& lhs, const kv_raw_iterator& rhs)
      {
         return (lhs <=> rhs) == std::weak_ordering::equivalent;
      }
      void move_to(const std::optional<KvRowView>& found) { set(found); }
      void move_to(std::span<const char> keyWithoutPrefix)
      {
         key.resize(prefix_size);
         key.insert(key.end(), keyWithoutPrefix.begin(), keyWithoutPrefix.end());
         is_end = !keyWithoutPrefix.empty();
      }
      std::span<const char> keyWithoutPrefix() const
      {
         return {key.data() + prefix_size, key.size() - prefix_size};
      }

     private:
      // `found` is in the answer buffer; `key` is not
      void set(const std::optional<KvRowView>& found)
      {
         if (found)
         {
            key.assign(found->key.begin(), found->key.end());
            is_end = false;
         }
         else
         {
            is_end = true;
            key.resize(prefix_size);
         }
      }
      KvHandle          db;
      std::vector<char> key;
      std::size_t       prefix_size;
      bool              is_secondary = false;
      bool              is_end       = true;
   };

   /// An iterator into a [TableIndex]
   ///
   /// Use [TableIndex::begin], [TableIndex::end], [TableIndex::lower_bound], or [TableIndex::upper_bound]
   /// to get an iterator.
   template <typename T>
   struct KvIterator
   {
     public:
      /// constructor
      ///
      /// * `db` identifies the database the table lives in.
      /// * See the "Key" column of [Data format](#data-format); the `key` field contains this.
      /// * `prefixSize` is the number of bytes within `key` which covers the index's prefix (includes the index number byte).
      /// * `isSecondary` is true if this iterator is for a secondary index.
      /// * `isEnd` is true if this iterator points past the end.
      ///
      /// You don't need this constructor in most cases; use [TableIndex::begin], [TableIndex::end],
      /// [TableIndex::lower_bound], or [TableIndex::upper_bound] instead.
      KvIterator(KvHandle            db,
                 std::vector<char>&& key,
                 std::size_t         prefixSize,
                 bool                isSecondary,
                 bool                isEnd)
          : base(db, std::move(key), prefixSize, isSecondary, isEnd)
      {
      }

      /// preincrement (++it)
      ///
      /// This moves the iterator forward.
      ///
      /// The iterator has circular semantics. If you increment an end iterator, then it
      /// moves to the beginning of the index, or back to end again if empty.
      KvIterator& operator++()
      {
         ++base;
         return *this;
      }

      /// postincrement (it++)
      ///
      /// This moves the iterator forward.
      ///
      /// The iterator has circular semantics. If you increment an end iterator, then it
      /// moves to the beginning of the index, or back to end again if empty.
      ///
      /// Note: postincrement (`it++`) and postdecrement (`it--`) have higher
      /// overhead than preincrement (`++it`) and predecrement (`--it`).
      KvIterator operator++(int)
      {
         auto result = *this;
         ++*this;
         return result;
      }

      /// predecrement (--it)
      ///
      /// This moves the iterator backward.
      ///
      /// The iterator has circular semantics. If you decrement a begin iterator, then it
      /// moves to end.
      KvIterator& operator--()
      {
         --base;
         return *this;
      }

      /// postdecrement (it--)
      ///
      /// This moves the iterator backward.
      ///
      /// The iterator has circular semantics. If you decrement a begin iterator, then it
      /// moves to end.
      ///
      /// Note: postincrement (`it++`) and postdecrement (`it--`) have higher
      /// overhead than preincrement (`++it`) and predecrement (`--it`).
      KvIterator operator--(int)
      {
         auto result = *this;
         --*this;
         return result;
      }

      /// Move iterator
      ///
      /// This moves the iterator to the row a search found ([kvGreaterEqualRow],
      /// [kvLessThanRow], [kvMaxRow], made through the iterator's handle), or to the
      /// end if it found none. The key is copied: `found` need not outlive the call.
      ///
      /// You don't need this function in most cases; use [TableIndex::begin], [TableIndex::end],
      /// [TableIndex::lower_bound], [TableIndex::upper_bound], or the iterator's increment or
      /// decrement operators instead.
      void moveTo(const std::optional<KvRowView>& found) { base.move_to(found); }

      /// Move iterator
      ///
      /// This moves the iterator to `k`. `k` does not include the prefix.
      /// May be used for GraphQL cursors; see [keyWithoutPrefix].
      void moveTo(std::span<const char> k) { base.move_to(k); }

      /// Get serialized key without prefix
      ///
      /// The returned value can be passed to `moveTo`, e.g. for GraphQL cursors.
      std::span<const char> keyWithoutPrefix() const { return base.keyWithoutPrefix(); }

      /// get object
      ///
      /// This reads an object from the database. It does not cache; it returns a fresh object
      /// each time it's used.
      T operator*() const { return psio::from_pssz<T>(psio::trusted{*base}); }

      /// The packed object
      psio::shared_pssz<T> view() const
      {
         psio::shared_pssz<T> result;
         base.read(result);
         return result;
      }

      /// Size in bytes of the serialized object
      ///
      /// This is cheaper than reading the object; it doesn't copy the object into memory.
      std::uint32_t valueSize() const { return base.value_size(); }

      /// Comparisons
      std::weak_ordering operator<=>(const KvIterator& rhs) const = default;

     private:
      kv_raw_iterator base;
   };

   /// A serialized key (non-owning)
   ///
   /// The serialized data has the same sort order as the non-serialized form
   struct KeyView
   {
      std::span<const char> data;
   };

   namespace detail
   {
      /// Appends the key of `k` to `out`
      ///
      /// The encoding is `psio::key`. A [KeyView] is already a key: its bytes
      /// are appended as they are. A view, or a tuple that holds views, is
      /// the key of the value it designates.
      template <typename K>
      void appendKey(const K& k, std::vector<char>& out)
      {
         if constexpr (std::same_as<K, KeyView>)
            out.insert(out.end(), k.data.begin(), k.data.end());
         else
            psio::to_key(k, out);
      }
   }  // namespace detail

   /// The key prefix of a table: the service's account, then the table number
   ///
   /// See the "Prefix format" of [DbTables].
   inline std::vector<char> tablePrefix(AccountNumber service, std::uint16_t table)
   {
      return psio::encode(psio::key{}, std::tuple{service, table});
   }

   template <typename T, typename U>
   struct compatible_tuple
   {
      static constexpr bool value = false;
   };

   template <typename T, typename U>
   concept compatible_key_unqual = std::same_as<T, U> || compatible_tuple<T, U>::value;

   template <typename T, typename U>
   concept compatible_key = compatible_key_unqual<std::remove_cvref_t<T>, std::remove_cvref_t<U>>;

   template <typename... T, typename... U>
      requires(compatible_key<T, U> && ...)
   struct compatible_tuple<std::tuple<T...>, std::tuple<U...>>
   {
      static constexpr bool value = true;
   };

   template <typename T, typename U>
   struct compatible_tuple_prefix
   {
      static constexpr bool value = false;
   };
   template <typename... T, typename... U>
      requires(sizeof...(T) <= sizeof...(U))
   struct compatible_tuple_prefix<std::tuple<T...>, std::tuple<U...>>
   {
      static constexpr bool value =
          compatible_tuple<boost::mp11::mp_take_c<std::tuple<U...>, sizeof...(T)>,
                           std::tuple<T...>>::value;
   };
   template <typename T, typename... U>
      requires(sizeof...(U) >= 1)
   struct compatible_tuple_prefix<T, std::tuple<U...>>
   {
      static constexpr bool value = compatible_key<boost::mp11::mp_front<std::tuple<U...>>, T>;
   };

   template <typename T, typename U>
   concept compatible_key_prefix_unqual =
       std::same_as<T, U> || compatible_tuple_prefix<T, U>::value || std::same_as<T, KeyView>;
   template <typename T, typename U>
   concept CompatibleKeyPrefix =
       compatible_key_prefix_unqual<std::remove_cvref_t<T>, std::remove_cvref_t<U>>;

   template <typename T, typename U>
   struct key_suffix_unqual
   {
      using type = void;
   };
   template <typename... T, typename... U>
   struct key_suffix_unqual<std::tuple<T...>, std::tuple<U...>>
   {
      using type = boost::mp11::mp_drop_c<std::tuple<U...>, sizeof...(T)>;
   };
   template <typename T, typename... U>
   struct key_suffix_unqual<T, std::tuple<U...>>
   {
      using type = boost::mp11::mp_drop_c<std::tuple<U...>, 1>;
   };
   template <typename T>
   struct key_suffix_unqual<T, T>
   {
      using type = std::tuple<>;
   };

   template <typename T, typename U>
   using KeySuffix =
       typename key_suffix_unqual<std::remove_cvref_t<T>, std::remove_cvref_t<U>>::type;

   template <typename T>
   struct flatten_key
   {
      using type = std::tuple<T>;
   };

   template <typename T>
   using flatten_key_t = flatten_key<T>::type;

   template <typename T>
   struct flatten_key<T&>
   {
      using type = flatten_key_t<T>;
   };
   template <typename T>
   struct flatten_key<T&&>
   {
      using type = flatten_key_t<T>;
   };
   template <typename T>
   struct flatten_key<const T>
   {
      using type = flatten_key_t<T>;
   };

   template <typename... T>
   using tuple_cat_t = decltype(std::tuple_cat(std::declval<T>()...));

   template <typename... T>
   struct flatten_key<std::tuple<T...>>
   {
      using type = tuple_cat_t<flatten_key_t<T>...>;
   };
   // A reflected record is flattened to the key types of its members.
   template <typename T>
      requires psio::Reflected<T>
   struct flatten_key<T>
   {
      using type = flatten_key_t<typename psio::reflect<T>::member_types>;
   };

   /// THE TWO HANDLES A SERVICE STARTS WITH (gofractally/psibase#3406;
   /// doc/consensus/host-api.md, "The two handles a service starts with").
   /// The node gives every instance of a service two open handles of the
   /// service database before any of its code runs: number 0, the rows
   /// under the service's own account (its 8 bytes as a key), to read and
   /// to write; and number 1, the rows under the first 7 of those bytes,
   /// which the service shares with the accounts beside it, to read only.
   /// (On an index thread the two are of the thread's events database,
   /// which is the service's standard database there. A verify run has
   /// neither: the library asks handle 0 there all the same, and the open
   /// ends in "Invalid bucket".)
   ///
   /// The node refuses a close of either, and the refusal ends the
   /// transaction: so neither is ever put into a [UniqueKvHandle], which
   /// closes. A service does not name them: [proxyKvOpen] and the tables
   /// on it are answered from them.
   inline constexpr KvHandle startingOwnHandle    = static_cast<KvHandle>(0);
   inline constexpr KvHandle startingFamilyHandle = static_cast<KvHandle>(1);

   /// One of the two handles a service starts with, and how many bytes of
   /// the prefix of an open that handle holds already
   struct StartingHandle
   {
      KvHandle    handle;
      std::size_t held;
      friend bool operator==(const StartingHandle&, const StartingHandle&) = default;
   };

   namespace detail
   {
      // Whether `prefix` begins with the first `bytes` of the account's
      // number as 8 bytes, most significant first
      constexpr bool underAccount(std::span<const char> prefix,
                                  AccountNumber         account,
                                  std::size_t           bytes)
      {
         if (prefix.size() < bytes)
            return false;
         for (std::size_t i = 0; i < bytes; ++i)
         {
            if (static_cast<unsigned char>(prefix[i]) !=
                static_cast<unsigned char>(account.value >> (56 - 8 * i)))
               return false;
         }
         return true;
      }
   }  // namespace detail

   /// Which of the two handles a service starts with answers an open of
   /// `prefix` of database `db` in `mode` by the service `own`, and how many
   /// bytes of the prefix that handle holds already. No value: neither
   /// does, and the `db` / `x-db` service is asked.
   ///
   /// The same rule in the same order as `starting_handle` of the Rust
   /// service library (rust/psibase_service/src/lib.rs):
   /// - only the service database;
   /// - a prefix under the service's own 8 bytes, in each of the three
   ///   modes there are (read, write, both): handle 0, which holds those 8;
   /// - to read, a prefix under the first 7 of those bytes: handle 1, which
   ///   holds those 7;
   /// - every other open is the `db` service's to grant or to refuse: a
   ///   write under the 7 bytes, a number that is no mode, a prefix under
   ///   neither.
   constexpr std::optional<StartingHandle> startingHandle(AccountNumber         own,
                                                          DbId                  db,
                                                          KvMode                mode,
                                                          std::span<const char> prefix)
   {
      if (db != DbId::service)
         return std::nullopt;
      const auto number = static_cast<std::uint8_t>(mode);
      if (number >= 1 && number <= 3 && detail::underAccount(prefix, own, 8))
         return StartingHandle{startingOwnHandle, 8};
      if (mode == KvMode::read && detail::underAccount(prefix, own, 7))
         return StartingHandle{startingFamilyHandle, 7};
      return std::nullopt;
   }

   /// Opens a database for the calling service.
   ///
   /// In a service, an open that one of the two handles a service starts
   /// with answers ([startingHandle]) is not asked of another service: it
   /// is answered with a handle derived from that one (`kvOpenAt`, the
   /// rest of the prefix, the mode of the open), inside a dispatch and
   /// outside one. In a transaction that is the handle the `db` service
   /// would have granted for the whole prefix: the same database, prefix
   /// and mode. Not so in two places. In a query `db` would have refused
   /// an open for writing, and this one is opened (below). On an index
   /// thread the handle is of the thread's events database, as the two it
   /// is derived from are. The node asks no run mode where a handle is
   /// derived: it holds every use of the handle to the handle's mode and
   /// to the run mode of the call in hand, so a table opened for writing
   /// where nothing may be written (a query) is opened, and a write
   /// through it is refused there.
   ///
   /// Every other open goes through the `db` / `x-db` service, which checks
   /// that the calling service may open `prefix` in `mode`. While an action
   /// is being dispatched ([ProxyKvOpenScope]), the handle the `db` service
   /// granted is kept and a later open of the same (db, prefix, mode) is
   /// answered with a handle derived from it (`kvOpenAt` with an empty
   /// prefix): one host call in place of a call to another service.
   ///
   /// The caller owns the handle it gets, either way.
   UniqueKvHandle proxyKvOpen(DbId db, std::span<const char> prefix, KvMode mode);

   /// The start and the end of an action dispatch, for [proxyKvOpen].
   /// They nest: the same instance of a service is entered again when it
   /// is called recursively. The handles kept by `proxyKvOpen` are closed
   /// when the outermost dispatch ends. Outside a dispatch nothing is kept.
   void proxyKvOpenEnter();
   void proxyKvOpenLeave();

   struct ProxyKvOpenScope
   {
      ProxyKvOpenScope() { proxyKvOpenEnter(); }
      ProxyKvOpenScope(const ProxyKvOpenScope&) = delete;
      ~ProxyKvOpenScope() { proxyKvOpenLeave(); }
   };

   /// A primary or secondary index in a Table
   ///
   /// Use [Table::getIndex] to get this.
   ///
   /// Template arguments:
   /// - `T`: Type of object stored in table
   /// - `K`: Type of key this index uses
   template <typename T, typename K>
   class TableIndex
   {
     public:
      /// Construct with prefix
      ///
      /// `prefix` identifies the range of database keys that the index occupies.
      TableIndex(DbId db, std::vector<char>&& prefix, bool is_secondary)
          : db(proxyKvOpen(db, {}, KvMode::read)),
            prefix(std::move(prefix)),
            is_secondary(is_secondary)
      {
      }

      /// Construct with prefix
      ///
      /// `prefix` identifies the range of database keys that the index occupies.
      TableIndex(KvHandle db, std::vector<char>&& prefix, bool is_secondary)
          : db(kvOpen(db, {}, KvMode::read)), prefix(std::move(prefix)), is_secondary(is_secondary)
      {
      }

      /// Get iterator to first object
      KvIterator<T> begin() const
      {
         KvIterator<T> result = end();
         ++result;
         return result;
      }

      /// Get iterator past the end
      KvIterator<T> end() const
      {
         auto copy = prefix;
         return KvIterator<T>(db, std::move(copy), prefix.size(), is_secondary, true);
      }

      bool empty() const { return begin() == end(); }

      /// Get iterator to first object with `key >= k`
      ///
      /// If the index's key is an `std::tuple`, then `k` may be the first `n` fields
      /// of the key.
      ///
      /// Returns [end] if none found.
      template <CompatibleKeyPrefix<K> K2>
      KvIterator<T> lower_bound(K2&& k) const
      {
         auto          key = makeKey(k);
         auto          res = kvGreaterEqualRow(db, key, prefix.size(), 0);
         KvIterator<T> result(db, std::move(key), prefix.size(), is_secondary, true);
         result.moveTo(res);
         return result;
      }

      /// Get iterator to first object with `key > k`
      ///
      /// If the index's key is an `std::tuple`, then `k` may be the first `n` fields
      /// of the key.
      ///
      /// Returns [end] if none found.
      template <CompatibleKeyPrefix<K> K2>
      KvIterator<T> upper_bound(K2&& k) const
      {
         auto key = makeKey(k);
         // The first key after every key that starts with `k`
         auto bound = psio::key_prefix_upper_bound(std::span{key}.subspan(prefix.size()));
         if (!bound)
            return end();
         key.resize(prefix.size());
         key.insert(key.end(), bound->begin(), bound->end());
         auto          res = kvGreaterEqualRow(db, key, prefix.size(), 0);
         KvIterator<T> result(db, std::move(key), prefix.size(), is_secondary, true);
         result.moveTo(res);
         return result;
      }

      /// Divide the key space
      ///
      /// Assume `K` is a `std::tuple<A, B, C, D>`. If you call `subindex` with
      /// a tuple with the first `n` fields of `K`, e.g. `std::tuple(aValue, bValue)`,
      /// then `subindex` returns another `TableIndex` which restricts its view
      /// to the subrange. e.g. it will iterate and search for `std::tuple(cValue, dValue)`,
      /// holding `aValue` and `bValue` constant.
      template <typename Dummy = void, CompatibleKeyPrefix<K> K2>
         requires std::same_as<Dummy, void>
      TableIndex<T, KeySuffix<K2, K>> subindex(K2&& k)
      {
         return TableIndex<T, KeySuffix<K2, K>>(db, makeKey(k), is_secondary);
      }

      /// Divide the key space, with an explicit key type for the new index.
      ///
      /// The combination of K2 and SubKey must be equivalent to K
      template <typename SubKey, typename K2>
         requires std::same_as<flatten_key_t<K>,
                               tuple_cat_t<flatten_key_t<K2>, flatten_key_t<SubKey>>>
      TableIndex<T, SubKey> subindex(K2&& k)
      {
         return TableIndex<T, SubKey>(db, makeKey(k), is_secondary);
      }

      std::optional<T> first() const
      {
         auto b = begin();
         auto e = end();
         if (b != e)
            return *b;
         else
            return {};
      }

      std::optional<T> last() const
      {
         auto e    = end();
         auto prev = e;
         --prev;
         if (prev != e)
            return *prev;
         else
            return {};
      }

      /// Look up object by key
      ///
      /// If a matching key is found, then it returns a fresh object;
      /// it does not cache.
      template <compatible_key<K> K2 = K>
      std::optional<T> get(K2&& k) const
      {
         return getImpl<std::optional<T>, false>(std::forward<K2>(k));
      }

      /// Look up object by key, without unpacking it
      ///
      /// If a matching key is found, then it returns the packed object.
      template <compatible_key<K> K2 = K>
      std::optional<psio::shared_pssz<T>> getView(K2&& k) const
      {
         return getImpl<std::optional<psio::shared_pssz<T>>, true>(std::forward<K2>(k));
      }

     private:
      // The index's prefix, then the key of `k`
      std::vector<char> makeKey(const auto& k) const
      {
         auto key = prefix;
         detail::appendKey(k, key);
         return key;
      }
      template <typename R, bool View, typename K2>
      R getImpl(K2&& k) const
      {
         auto              key = makeKey(k);
         std::vector<char> buffer;
         if (!detail::readIndexed(db, key, is_secondary, buffer))
         {
            return R{};
         }
         // A row is stored as it was packed by this table
         if constexpr (View)
            return psio::shared_pssz<T>::unchecked(std::move(buffer));
         else
            return psio::from_pssz<T>(psio::trusted{buffer});
      }
      UniqueKvHandle    db;
      std::vector<char> prefix;
      bool              is_secondary;
   };

   template <auto V>
   struct wrap
   {
      static constexpr decltype(V) value = V;
   };

   inline void kvInsertUnique(KvHandle    db,
                              const char* key,
                              std::size_t key_len,
                              const char* value,
                              std::size_t value_len)
   {
      // One call: where a row is, nothing is written and its size is the answer
      if (raw::kvPut(db, key, key_len, value, value_len, putInsertOnly) >= 0)
      {
         check(false, "key already exists");
      }
   }

   /// A key function that builds a key from multiple subkeys
   ///
   /// The key will be a tuple composed from all the subkeys in order.
   template <auto... K>
   struct CompositeKey
   {
      auto        operator()(const auto& value) const;
      friend auto operator<=>(const CompositeKey&, const CompositeKey&) = default;
   };

   /// A key functions that extracts a member of a member
   ///
   /// Any level of nesting is supported. The last key can
   /// be any invokable object. All the other keys must be
   /// pointers-to-data-members.
   template <auto... K>
   struct NestedKey
   {
      auto        operator()(const auto& value) const;
      friend auto operator<=>(const NestedKey&, const NestedKey&) = default;
   };

   namespace detail
   {
      template <typename C, auto K0, auto... K>
      decltype(auto) invoke(NestedKey<K0, K...> f, const C& value);
      template <typename C, auto... K>
      decltype(auto) invoke(CompositeKey<K...> f, const C& value);

      template <typename T, typename C>
      decltype(auto) invoke(T C::* f, const C& value)
      {
         return (value.*f);
      }

      // The member `m` names, read through a view of a packed C
      template <std::size_t I, typename C, typename T>
      T get_view_member(const auto& v, T C::* m)
      {
         if constexpr (I == psio::reflect<C>::member_count)
         {
            abortMessage("Member was not reflected");
         }
         else
         {
            constexpr auto M = psio::reflect<C>::template member_pointer<I>;
            if constexpr (std::is_same_v<T C::*, std::remove_const_t<decltype(M)>>)
            {
               if (m == M)
               {
                  return psio::value_of(v.template get<I>());
               }
            }
            return get_view_member<I + 1>(v, m);
         }
      }

      // (The view's parameters are deduced, so that this overload is not
      // considered - and the view of C not instantiated - for a C itself.)
      template <typename T, typename C, typename F, psio::storage S>
      T invoke(T C::* f, psio::view<C, F, S> value)
      {
         return get_view_member<0>(value, f);
      }
      template <typename R, typename C, typename... A>
      decltype(auto) invoke(R (C::*f)(A...) const, const C& value, A&&... a)
      {
         return (value.*f)(static_cast<A&&>(a)...);
      }
      template <typename C>
      decltype(auto) invoke(NestedKey<> f, const C& value)
      {
         return value;
      }
      template <typename C, auto K0>
      decltype(auto) invoke(NestedKey<K0> f, const C& value)
      {
         return detail::invoke(K0, value);
      }
      template <typename C, auto K0, auto... K>
      decltype(auto) invoke(NestedKey<K0, K...> f, const C& value)
      {
         return detail::invoke(NestedKey<K...>{}, value.*K0);
      }
      template <typename C, auto... K>
      decltype(auto) invoke(CompositeKey<K...> f, const C& value)
      {
         return std::tuple(detail::invoke(K, value)...);
      }
   }  // namespace detail

   template <auto... K>
   auto CompositeKey<K...>::operator()(const auto& value) const
   {
      return detail::invoke(*this, value);
   }

   template <auto... K>
   auto NestedKey<K...>::operator()(const auto& value) const
   {
      return detail::invoke(*this, value);
   }

   template <auto V>
   struct nt_wrap;

#define PSIBASE_REFLECT_KEY_TRANSFORM(fn, name)                                               \
   inline constexpr const char* psibase_get_key_transform_name(::psibase::nt_wrap<fn>*, auto) \
   {                                                                                          \
      return name;                                                                            \
   }

   /// Stores objects in the key-value database
   ///
   /// Template arguments:
   /// - `T`: Type of object stored in table
   /// - `Primary`: fetches primary key from an object
   /// - `Secondary`: fetches a secondary key from an object. This is optional; there may be 0 or more secondary keys.
   ///
   /// `Primary` and `Secondary` may be:
   /// - pointer-to-data-member. e.g. `&MyType::key`
   /// - a instance of a standard key type: `NestedKey` or `CompositeKey`
   /// - pointer-to-member-function which returns a key. e.g. `&MyType::keyFunction`.
   ///   Be careful when using such functions, as changing the behavior of the function
   ///   will corrupt the database, and such changes cannot be detected automatically.
   ///
   /// #### Schema changes
   ///
   /// You may modify the schema of an existing table the following ways:
   /// - Add new `optional<...>` fields to the end of `T`, unless `T` is marked `definitionWillNotChange()`. When you read old records, these values will be `std::nullopt`.
   /// - If `T` has a field with type `X`, then you may add new `optional<...>` fields to the end of `X`, unless `X` is marked `definitionWillNotChange()`. This rule is recursive, including through `vector`, `optional`, and user-defined types.
   /// - Add new secondary indexes after the existing ones. Old records will not appear in the new secondary indexes. Remove then re-add records to fill the new secondary indexes.
   ///
   /// Don't do any of the following; these will corrupt data:
   /// - Don't modify any type marked `definitionWillNotChange()`
   /// - Don't remove `definitionWillNotChange()` from a type; this changes its serialization format
   /// - Don't add new fields to the middle of `T` or any types that it contains
   /// - Don't add new non-optional fields to `T` or any types that it contains
   /// - Don't reorder fields within `T` or any types that it contains
   /// - Don't remove fields from `T` or any types that it contains
   /// - Don't change the types of fields within `T` or any types that it contains
   /// - Don't reorder secondary indexes
   /// - Don't remove secondary indexes
   ///
   /// #### Data format
   ///
   /// The key-value pairs have this format:
   ///
   /// | Usage | Key | Value |
   /// | ----  | --- | ----- |
   /// | primary index | prefix, 0, primary key | object data |
   /// | secondary index | prefix, i, secondary key | prefix, 0, primary key |
   ///
   /// Each secondary index is numbered `1 <= i <= 255` above. The secondary indexes
   /// point to the primary index.
   ///
   /// `Table` serializes keys using `psio::to_key` (the `psio::key` format). It serializes `T` as PSSZ (`psio::to_pssz`).
   ///
   /// A table is the storage of the service that writes it, and its rows are
   /// trusted: `put` is the fast write and every read is the trusted read
   /// (`psio::from_pssz<T>(psio::trusted{...})`, a view). Neither holds a row
   /// against what `T` declares (a bound, `utf8`, an order, an invariant), so
   /// a row is read back as it was written. What comes from outside the
   /// service (an action argument, another service's result, an HTTP body)
   /// is validated where it comes in, before it reaches a row; a service that
   /// wants a row checked when it is written asks for it
   /// (`psio::to_pssz_checked`, `psio::validate_value`). The same holds for a
   /// table of another account opened through these classes: it is read as
   /// its owner wrote it, without validation.
   ///
   /// Who can write a row: the node opens a database only for a privileged
   /// service; every other service gets its handle from the `db` / `x-db`
   /// services, which give a write handle only under the caller's own
   /// account. A privileged service is part of what the chain trusts: one
   /// that writes under another account is responsible for writing valid
   /// rows, and the reading service does not defend against it.
   ///
   /// Trusted is not unchecked: neither kind of read leaves the row. `get`
   /// (the trusted decode) and a view (`getView`) both end the action when
   /// the stored bytes are not a frame of `T`: a truncated row, an offset
   /// outside the row, a required member missing, a list that claims more
   /// elements than the row holds (what an incompatible change of `T` leaves
   /// behind). The decode fails with the decoder's message
   /// (`pssz: record fixed region truncated`, ...); a view fails where it
   /// cannot place a member, at `getView` for the record's header and at the
   /// access for an offset, with
   /// `view: the bytes are not a frame of the type: ...`. Bytes that place
   /// every member are read as some value of `T`; whether that value is
   /// what `T` declares is not checked.
   template <typename T, auto Primary, auto... Secondary>
   class Table
   {
     public:
      static_assert(1 + sizeof...(Secondary) <= 255, "Too many indices");
      using key_type   = std::remove_cvref_t<decltype(detail::invoke(Primary, std::declval<T>()))>;
      using value_type = T;

      /// Construct table with prefix
      ///
      /// The prefix separates this table's data from other tables; see [Data format](#data-format).
      ///
      /// This version of the constructor copies the data within `prefix`.
      Table(DbId db, KeyView prefix, KvMode mode = KvMode::read)
          : db(proxyKvOpen(db, prefix.data, mode))
      {
      }

      /// Construct table with prefix
      ///
      /// The prefix separates this table's data from other tables; see [Data format](#data-format).
      Table(DbId db, std::vector<char>&& prefix, KvMode mode = KvMode::read)
          : db(proxyKvOpen(db, prefix, mode))
      {
      }

      /// Construct table with prefix
      ///
      /// The prefix separates this table's data from other tables; see [Data format](#data-format).
      ///
      /// This version of the constructor copies the data within `prefix`.
      Table(KvHandle db, KeyView prefix, KvMode mode = KvMode::read)
          : db(kvOpen(db, prefix.data, mode))
      {
      }

      /// Construct table with prefix
      ///
      /// The prefix separates this table's data from other tables; see [Data format](#data-format).
      Table(KvHandle db, std::vector<char>&& prefix, KvMode mode = KvMode::read)
          : db(kvOpen(db, prefix, mode))
      {
      }

      /// Store `value` into the table
      ///
      /// If an object already exists with the same primary key, then the new
      /// object replaces it. If the object has any secondary keys which
      /// have the same value as another object, but not the one it's replacing,
      /// then `put` aborts the transaction.
      ///
      /// `value` is a `T`, something that converts to one, or anything that
      /// packs as a `T` (`psio::packs_as`): a packed `T`, a view of one, a
      /// record that refers to its members (views, string views, spans).
      template <typename U = T>
         requires psio::packs_as<U, T> || std::is_convertible_v<const U&, T>
      void put(const U& value)
      {
         if constexpr (std::is_same_v<U, T>)
         {
            auto serialized = psio::to_pssz(value);
            putImpl(value, serialized);
         }
         else if constexpr (std::is_same_v<U, psio::shared_pssz<T>> ||
                            std::is_same_v<U, psio::pssz_buffer<T>>)
         {
            putImpl(value.view(), value.bytes());
         }
         else if constexpr (std::is_same_v<U, psio::pssz_view<T>>)
         {
            putImpl(value, psio::bytes(value));
         }
         else if constexpr (psio::packs_as<U, T>)
         {
            auto serialized = psio::to_pssz(value);
            putImpl(psio::pssz_view<T>{serialized}, serialized);
         }
         else
         {
            put<T>(value);
         }
      }

      /// Remove `key` from table
      ///
      /// This is equivalent to looking an object up by the key, then
      /// calling [remove] if found. The key must be the primary key.
      template <compatible_key<key_type> Key = key_type>
      void erase(Key&& key)
      {
         if constexpr (sizeof...(Secondary) == 0)
         {
            auto key_buffer = serialize_key(0, key);
            raw::kvRemove(db, key_buffer.data(), key_buffer.size());
         }
         else
         {
            if (auto value = getIndex<0>().get(key))
            {
               remove(*value);
            }
         }
      }

      /// Remove object from table
      void remove(const T& oldValue) { removeImpl(oldValue); }

      /// Remove object from table
      template <typename F, psio::storage S>
      void remove(psio::view<T, F, S> oldValue)
      {
         removeImpl(oldValue);
      }

      // TODO: get index by name
      /// Get a primary or secondary index
      ///
      /// If `Idx` is 0, then this returns the primary index, else it returns
      /// a secondary index.
      ///
      /// The result is [TableIndex].
      template <int Idx>
      auto getIndex() const
      {
         using key_extractor =
             boost::mp11::mp_at_c<boost::mp11::mp_list<wrap<Primary>, wrap<Secondary>...>, Idx>;
         using key_type =
             std::remove_cvref_t<decltype(detail::invoke(key_extractor::value, std::declval<T>()))>;
         auto index_prefix = prefix;
         index_prefix.push_back(static_cast<char>(Idx));
         return TableIndex<T, key_type>(db, std::move(index_prefix), Idx > 0);
      }

      using primary_key_type =
          std::remove_cvref_t<decltype(detail::invoke(Primary, std::declval<T>()))>;

      /// Look up table object by key using the first table index by default
      template <compatible_key<primary_key_type> K = primary_key_type>
      auto get(K&& key) const
      {
         return getIndex<0>().get(std::forward<K>(key));
      }

      /// Look up table object by key using the first table index by default
      template <compatible_key<primary_key_type> K = primary_key_type>
      auto getView(K&& key) const
      {
         return getIndex<0>().getView(std::forward<K>(key));
      }

      std::optional<T> first() const { return getIndex<0>().first(); }
      std::optional<T> last() const { return getIndex<0>().last(); }

     private:
      void putImpl(const auto& value, std::span<const char> serialized)
      {
         auto pk = serialize_key(0, detail::invoke(Primary, value));
         if constexpr (sizeof...(Secondary) > 0)
         {
            std::vector<char> buffer;
            std::vector<char> key_buffer = prefix;
            key_buffer.push_back(0);
            if (kvGetInto(db, pk, buffer))
            {
               auto data              = psio::from_pssz<T>(psio::trusted{buffer});
               auto replace_secondary = [&](uint8_t& idx, auto wrapped)
               {
                  auto old_key = detail::invoke(decltype(wrapped)::value, data);
                  auto new_key = detail::invoke(decltype(wrapped)::value, value);
                  if (old_key != new_key)
                  {
                     key_buffer.back() = idx;
                     detail::appendKey(old_key, key_buffer);
                     raw::kvRemove(db, key_buffer.data(), key_buffer.size());
                     key_buffer.resize(prefix.size() + 1);
                     detail::appendKey(new_key, key_buffer);
                     kvInsertUnique(db, key_buffer.data(), key_buffer.size(), pk.data(), pk.size());
                     key_buffer.resize(prefix.size() + 1);
                  }
                  ++idx;
               };
               uint8_t idx = 1;
               (replace_secondary(idx, wrap<Secondary>()), ...);
            }
            else
            {
               auto write_secondary = [&](uint8_t& idx, auto wrapped)
               {
                  auto key          = detail::invoke(decltype(wrapped)::value, value);
                  key_buffer.back() = idx;
                  detail::appendKey(key, key_buffer);
                  kvInsertUnique(db, key_buffer.data(), key_buffer.size(), pk.data(), pk.size());
                  key_buffer.resize(prefix.size() + 1);
                  ++idx;
               };
               std::uint8_t idx = 1;
               (write_secondary(idx, wrap<Secondary>()), ...);
            }
         }
         raw::kvPut(db, pk.data(), pk.size(), serialized.data(), serialized.size(), 0);
      }

      void removeImpl(const auto& oldValue)
      {
         std::vector<char> key_buffer = prefix;
         key_buffer.push_back(0);
         auto erase_key = [&](std::uint8_t& idx, auto wrapped)
         {
            auto key          = detail::invoke(decltype(wrapped)::value, oldValue);
            key_buffer.back() = idx;
            detail::appendKey(key, key_buffer);
            raw::kvRemove(db, key_buffer.data(), key_buffer.size());
            key_buffer.resize(prefix.size() + 1);
            ++idx;
         };
         std::uint8_t idx = 0;
         erase_key(idx, wrap<Primary>());
         (erase_key(idx, wrap<Secondary>()), ...);
      }
      std::vector<char> serialize_key(uint8_t idx, auto&& k)
      {
         auto key = prefix;
         key.push_back(static_cast<char>(idx));
         detail::appendKey(k, key);
         return key;
      }
      UniqueKvHandle    db;
      std::vector<char> prefix;
   };

   template <typename T>
   concept TableType = requires(T table) {
      typename decltype(table)::key_type;
      typename decltype(table)::value_type;
   };

   template <typename T>
   struct get_value_type
   {
      using type = T::value_type;
   };
   template <>
   struct get_value_type<void>
   {
      using type = void;
   };

   inline KvMode defaultMode(AccountNumber account)
   {
      return account == getReceiver() ? KvMode::readWrite : KvMode::read;
   }

   // TODO: allow tables to be forward declared.  The simplest method is:
   // struct xxx : Table<...> {};
   /// Defines the set of tables in a service
   ///
   /// Template arguments:
   /// - `Db`: the database holding the tables
   /// - `Tables`: one or more [Table] types; one for each table the service supports.
   ///
   /// #### Modifying table set
   ///
   /// You may add additional tables at the end.
   ///
   /// Don't do any of the following; these will corrupt data:
   /// - Don't remove any tables
   /// - Don't reorder the tables
   ///
   /// #### Prefix format
   ///
   /// `DbTables` gives each table the following prefix. See [Data format](#data-format).
   ///
   /// | Field | Size | Description |
   /// | ----- | ---- | ----------- |
   /// | account | 64 bits | Service account |
   /// | table | 16 bits | Table number. First table is 0. |
   template <DbId Db, typename... Tables>
   struct DbTables
   {
      static constexpr DbId db = Db;

      /// Default constructor
      ///
      /// Assumes the desired service is running on the current action receiver account.
      DbTables() : account(getReceiver()), mode(KvMode::readWrite) {}

      /// Constructor
      ///
      /// `account` is the account the service runs on.
      explicit DbTables(AccountNumber account) : account(account), mode(defaultMode(account)) {}

      /// Constructor
      ///
      /// `account` is the account the service runs on.
      constexpr DbTables(AccountNumber account, KvMode mode) : account(account), mode(mode) {}

      /// Open by table number
      ///
      /// This gets a table by number. The first table is 0.
      ///
      /// e.g. `auto table = MyServiceTables{myServiceAccount}.open<2>();`
      ///
      /// Returns a [Table].
      template <std::uint16_t Table>
      auto open() const
      {
         std::vector<char> key_prefix = tablePrefix(account, Table);
         return boost::mp11::mp_at_c<boost::mp11::mp_list<Tables...>, Table>(
             Db, std::move(key_prefix), mode);
      }

      /// Open by table type
      ///
      /// This gets a table by the table's type.
      ///
      /// e.g. `auto table = MyServiceTables{myServiceAccount}.open<MyTable>();`
      ///
      /// Returns a [Table].
      template <TableType T, typename I = boost::mp11::mp_find<boost::mp11::mp_list<Tables...>, T>>
         requires(I::value < sizeof...(Tables))
      auto open() const
      {
         return open<I::value>();
      }

      /// Open by record type
      ///
      /// This gets a table by the record type contained by the table.
      ///
      /// e.g. `auto table = MyServiceTables{myServiceAccount}.open<TableRecord>();`
      ///
      /// Returns a [Table].
      template <typename RecordType,
                typename I = boost::mp11::mp_find<
                    boost::mp11::mp_list<typename get_value_type<Tables>::type...>,
                    RecordType>>
         requires(I::value < sizeof...(Tables))
      auto open() const
      {
         return open<I::value>();
      }

      AccountNumber account;  ///< the service runs on this account
      KvMode        mode;
   };

   /// Defines tables in the `service` database
   template <typename... Tables>
   using ServiceTables = DbTables<DbId::service, Tables...>;

   /// Defines tables in the `writeOnly` database
   template <typename... Tables>
   using WriteOnlyTables = DbTables<DbId::writeOnly, Tables...>;

   /// Defines tables in the `subjective` database
   template <typename... Tables>
   using SubjectiveTables = DbTables<DbId::subjective, Tables...>;

   /// Defines tables in the `temporary` database
   template <typename... Tables>
   using SessionTables = DbTables<DbId::session, Tables...>;

   /// Defines tables in the `temporary` database
   template <typename... Tables>
   using TemporaryTables = DbTables<DbId::temporary, Tables...>;

   // An empty key that can be used for any singleton table
   using SingletonKey = CompositeKey<>;

   /// Represents tables from another service
   template <typename... Tables>
   struct ExternTables
   {
      ExternTables(UniqueKvHandle handle, KvMode mode = KvMode::read)
          : handle(std::move(handle)), mode(mode)
      {
      }

      /// Open by table number
      ///
      /// This gets a table by number. The first table is 0.
      ///
      /// e.g. `auto table = MyServiceTables{myServiceAccount}.open<2>();`
      ///
      /// Returns a [Table].
      template <std::uint16_t Table>
      auto open() const
      {
         std::vector<char> key_prefix = psio::encode(psio::key{}, Table);
         return boost::mp11::mp_at_c<boost::mp11::mp_list<Tables...>, Table>(
             handle, std::move(key_prefix), mode);
      }

      /// Open by table type
      ///
      /// This gets a table by the table's type.
      ///
      /// e.g. `auto table = MyServiceTables{myServiceAccount}.open<MyTable>();`
      ///
      /// Returns a [Table].
      template <TableType T, typename I = boost::mp11::mp_find<boost::mp11::mp_list<Tables...>, T>>
         requires(I::value < sizeof...(Tables))
      auto open() const
      {
         return open<I::value>();
      }

      /// Open by record type
      ///
      /// This gets a table by the record type contained by the table.
      ///
      /// e.g. `auto table = MyServiceTables{myServiceAccount}.open<TableRecord>();`
      ///
      /// Returns a [Table].
      template <typename RecordType,
                typename I = boost::mp11::mp_find<
                    boost::mp11::mp_list<typename get_value_type<Tables>::type...>,
                    RecordType>>
         requires(I::value < sizeof...(Tables))
      auto open() const
      {
         return open<I::value>();
      }

      UniqueKvHandle handle;
      KvMode         mode;
   };

}  // namespace psibase
