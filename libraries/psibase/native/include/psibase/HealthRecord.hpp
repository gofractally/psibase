#pragma once

// The health record (gofractally/psibase#2396): 384 bytes, little-endian,
// one a second. The format is doc/node-files/health-ring.md, "The record";
// the Rust node writes the same bytes (rust/node/psinode-native/src/health),
// and both are checked against doc/node-files/vectors/health/.
//
// Node-local: nothing here is consensus, and nothing here reads or changes
// what a block or a transaction does.
//
// `Record` is the record as numbers; `encode` and `decode` are its bytes.
// Every field of the struct lies at the offset the format gives it (asserted
// below, field by field), but the bytes are always written and read field by
// field, little-endian: the layout of the struct in memory is never what goes
// to the file.
//
// The check: the u16 at offset 14 is the sum of the record's other 382 bytes
// (bytes 0 to 13 and 16 to 383), each taken as an unsigned 8-bit number,
// modulo 65536. A record whose stored check is not that number is treated as
// an empty slot.

#include <array>
#include <cstddef>
#include <cstdint>
#include <span>
#include <string_view>

namespace psibase::health
{
   // Bytes of one record
   inline constexpr std::size_t recordSize = 384;
   // Where the check lies
   inline constexpr std::size_t checkOffset = 14;

   using RecordBytes = std::array<std::uint8_t, recordSize>;

   // `flags`, bit by bit
   namespace flags
   {
      // The first record after the node started
      inline constexpr std::uint16_t first = 1 << 0;
      // The clock was not ahead of the previous record's time when this
      // one was taken (it stepped back, or the same second came twice)
      inline constexpr std::uint16_t clockBack = 1 << 1;
      // The node has no chain yet (no head block)
      inline constexpr std::uint16_t noChain = 1 << 2;
      // The six memory figures could not be measured: they are 0
      inline constexpr std::uint16_t noMemory = 1 << 3;
      // The process's storage read and written bytes are not available: 0
      inline constexpr std::uint16_t noIo = 1 << 4;
      // A machine figure (volume, machine memory, load) could not be read:
      // the ones that could not are 0
      inline constexpr std::uint16_t noMachine = 1 << 5;
      // The store's figures are not available (offsets 168 to 355 are 0)
      inline constexpr std::uint16_t noStore = 1 << 6;
      // The recorder was off before this record
      inline constexpr std::uint16_t wasOff = 1 << 7;
   }  // namespace flags

   // How a field is reduced over the records of a bucket of a range
   // (HealthReduce.hpp)
   enum class Rule : std::uint8_t
   {
      // The bucket's start, in all three records
      time,
      // Recomputed for each of the three records
      check,
      // Minimum, maximum, and the mean rounded down
      stat,
      // Minimum = the first record's value, maximum = mean = the last's
      firstLast,
      // Minimum = AND of all, maximum = mean = OR of all
      flags,
      // The last record's value in all three
      last,
      // Reserved: 0
      zero,
   };

   // Every field: offset, name, type, reduction rule. The names are the
   // format's (records.json, member `layout`).
   // clang-format off
#define PSIBASE_HEALTH_FIELDS(F)                                  \
   F(  0, time,                        std::uint64_t, time)       \
   F(  8, seq,                         std::uint32_t, firstLast)  \
   F( 12, flags,                       std::uint16_t, flags)      \
   F( 14, check,                       std::uint16_t, check)      \
   /* chain */                                                    \
   F( 16, head_block,                  std::uint32_t, firstLast)  \
   F( 20, blocks_applied,              std::uint32_t, stat)       \
   F( 24, transactions_applied,        std::uint32_t, stat)       \
   F( 28, head_block_time,             std::uint32_t, firstLast)  \
   F( 32, worst_block_us,              std::uint32_t, stat)       \
   F( 36, worst_block_number,          std::uint32_t, firstLast)  \
   F( 40, largest_block_bytes,         std::uint32_t, stat)       \
   F( 44, irreversible_block,          std::uint32_t, firstLast)  \
   F( 48, peers,                       std::uint16_t, stat)       \
   F( 50, http_connections,            std::uint16_t, stat)       \
   F( 52, websockets,                  std::uint32_t, stat)       \
   F( 56, requests,                    std::uint32_t, stat)       \
   F( 60, request_time_us,             std::uint32_t, stat)       \
   /* process */                                                  \
   F( 64, memory_database,             std::uint64_t, stat)       \
   F( 72, memory_code,                 std::uint64_t, stat)       \
   F( 80, memory_data,                 std::uint64_t, stat)       \
   F( 88, memory_wasm_memory,          std::uint64_t, stat)       \
   F( 96, memory_wasm_code,            std::uint64_t, stat)       \
   F(104, memory_unclassified,         std::uint64_t, stat)       \
   F(112, cpu_user_us,                 std::uint32_t, stat)       \
   F(116, cpu_system_us,               std::uint32_t, stat)       \
   F(120, threads,                     std::uint16_t, stat)       \
   F(122, zero_122,                    std::uint16_t, zero)       \
   F(124, major_page_faults,           std::uint32_t, stat)       \
   /* disk and machine */                                         \
   F(128, volume_size,                 std::uint64_t, stat)       \
   F(136, volume_free,                 std::uint64_t, stat)       \
   F(144, read_bytes,                  std::uint32_t, stat)       \
   F(148, written_bytes,               std::uint32_t, stat)       \
   F(152, machine_memory_mib,          std::uint32_t, stat)       \
   F(156, machine_memory_free_mib,     std::uint32_t, stat)       \
   F(160, load_x100,                   std::uint16_t, stat)       \
   F(162, cpus,                        std::uint16_t, stat)       \
   F(164, zero_164,                    std::uint32_t, zero)       \
   /* store */                                                    \
   F(168, store_size,                  std::uint64_t, stat)       \
   F(176, store_limit,                 std::uint64_t, stat)       \
   F(184, limit_kind,                  std::uint8_t,  last)       \
   F(185, cannot_grow,                 std::uint8_t,  last)       \
   F(186, compactor,                   std::uint8_t,  last)       \
   F(187, prior_shutdown,              std::uint8_t,  last)       \
   F(188, sessions,                    std::uint16_t, stat)       \
   F(190, recycled_queue,              std::uint16_t, stat)       \
   F(192, segments,                    std::uint32_t, stat)       \
   F(196, segments_free,               std::uint32_t, stat)       \
   F(200, segments_active,             std::uint32_t, stat)       \
   F(204, segments_read_only,          std::uint32_t, stat)       \
   F(208, segments_pending,            std::uint32_t, stat)       \
   F(212, segments_queued,             std::uint32_t, stat)       \
   F(216, segments_pinned,             std::uint32_t, stat)       \
   F(220, segments_compactable,        std::uint32_t, stat)       \
   F(224, reclaimable,                 std::uint64_t, stat)       \
   F(232, oldest_reader_lag,           std::uint32_t, stat)       \
   F(236, compactor_heartbeat_age_ms,  std::uint32_t, stat)       \
   F(240, store_written,               std::uint32_t, stat)       \
   F(244, mlock_failures,              std::uint16_t, stat)       \
   F(246, control_block_zones,         std::uint16_t, stat)       \
   F(248, cache_difficulty,            std::uint32_t, stat)       \
   F(252, zero_252,                    std::uint32_t, zero)       \
   /* store operations, in the order of the store's session_ops.bin */ \
   F(256, op_cursor_get,               std::uint32_t, stat)       \
   F(260, op_cursor_find,              std::uint32_t, stat)       \
   F(264, op_cursor_lower_bound,       std::uint32_t, stat)       \
   F(268, op_cursor_upper_bound,       std::uint32_t, stat)       \
   F(272, op_cursor_seek,              std::uint32_t, stat)       \
   F(276, op_cursor_next,              std::uint32_t, stat)       \
   F(280, op_cursor_prev,              std::uint32_t, stat)       \
   F(284, op_cursor_value,             std::uint32_t, stat)       \
   F(288, op_cursor_value_size,        std::uint32_t, stat)       \
   F(292, op_cursor_count_keys,        std::uint32_t, stat)       \
   F(296, op_cursor_key_info,          std::uint32_t, stat)       \
   F(300, op_txn_get,                  std::uint32_t, stat)       \
   F(304, op_txn_lower_bound,          std::uint32_t, stat)       \
   F(308, op_txn_upper_bound,          std::uint32_t, stat)       \
   F(312, op_txn_insert,               std::uint32_t, stat)       \
   F(316, op_txn_update,               std::uint32_t, stat)       \
   F(320, op_txn_upsert,               std::uint32_t, stat)       \
   F(324, op_txn_upsert_sorted,        std::uint32_t, stat)       \
   F(328, op_txn_remove,               std::uint32_t, stat)       \
   F(332, op_txn_remove_range_any,     std::uint32_t, stat)       \
   F(336, op_txn_remove_range_counted, std::uint32_t, stat)       \
   F(340, op_tree_upsert,              std::uint32_t, stat)       \
   F(344, op_tree_remove,              std::uint32_t, stat)       \
   F(348, op_tree_remove_range_any,    std::uint32_t, stat)       \
   F(352, op_tree_remove_range_counted,std::uint32_t, stat)
   // clang-format on

   // The record as numbers. Field names are the format's, with `_`.
   struct Record
   {
#define PSIBASE_HEALTH_MEMBER(offset, name, type, rule) type name = 0;
      PSIBASE_HEALTH_FIELDS(PSIBASE_HEALTH_MEMBER)
#undef PSIBASE_HEALTH_MEMBER
      // Offsets 356 to 383: zero
      std::uint8_t reserved[28] = {};

      // The record's bytes, with the check computed. Whatever `check` and
      // the reserved fields hold is not written: the check is the sum, the
      // reserved bytes are 0.
      RecordBytes encode() const;
      // The numbers of `bytes`, whatever its check says (isValid says
      // whether it is a record at all)
      static Record decode(const RecordBytes& bytes);

      friend bool operator==(const Record&, const Record&) = default;
   };

#define PSIBASE_HEALTH_ASSERT(offset, name, type, rule) \
   static_assert(offsetof(Record, name) == offset, "health record: " #name " is not at " #offset);
   PSIBASE_HEALTH_FIELDS(PSIBASE_HEALTH_ASSERT)
#undef PSIBASE_HEALTH_ASSERT
   static_assert(offsetof(Record, reserved) == 356);
   static_assert(sizeof(Record) == recordSize);

   // One field of the record, for code that walks the record by table (the
   // reduction of a range, the example files)
   struct Field
   {
      std::string_view name;
      std::uint16_t    offset;
      // 1, 2, 4 or 8
      std::uint8_t size;
      Rule         rule;
   };

   // Every field, in the order of the bytes. The 28 reserved bytes at the
   // end are not in the table.
   inline constexpr Field fields[] = {
#define PSIBASE_HEALTH_ENTRY(offset, name, type, rule) \
   Field{#name, offset, sizeof(type), Rule::rule},
       PSIBASE_HEALTH_FIELDS(PSIBASE_HEALTH_ENTRY)
#undef PSIBASE_HEALTH_ENTRY
   };
   inline constexpr std::size_t fieldCount = sizeof(fields) / sizeof(fields[0]);
   static_assert(fieldCount == 86);

   // Kinds of store operation in the record
   inline constexpr std::size_t operations = 25;
   // Where the first operation count lies; each is a u32
   inline constexpr std::size_t operationsOffset = 256;
   static_assert(operationsOffset + 4 * operations == 356);

   // Operation count `kind` (0 to 24, the store's order)
   std::uint32_t& operation(Record& record, std::size_t kind);

   // The unsigned little-endian number of `size` bytes at `offset`
   inline std::uint64_t readLe(std::span<const std::uint8_t> bytes,
                               std::size_t                   offset,
                               std::size_t                   size)
   {
      std::uint64_t result = 0;
      for (std::size_t i = 0; i < size; ++i)
         result |= std::uint64_t{bytes[offset + i]} << (8 * i);
      return result;
   }
   // Writes `value` as `size` little-endian bytes at `offset`
   inline void writeLe(std::span<std::uint8_t> bytes,
                       std::size_t             offset,
                       std::size_t             size,
                       std::uint64_t           value)
   {
      for (std::size_t i = 0; i < size; ++i)
         bytes[offset + i] = static_cast<std::uint8_t>(value >> (8 * i));
   }

   // The check of a record's bytes: the sum of bytes 0 to 13 and 16 to 383,
   // each as an unsigned 8-bit number, modulo 65536
   std::uint16_t checkOf(std::span<const std::uint8_t, recordSize> bytes);
   // The time field of a record's bytes
   inline std::uint64_t timeOf(std::span<const std::uint8_t, recordSize> bytes)
   {
      return readLe(bytes, 0, 8);
   }
   // Whether `bytes` is a record: its time is not 0 and its check is right
   bool isValid(std::span<const std::uint8_t, recordSize> bytes);
}  // namespace psibase::health
