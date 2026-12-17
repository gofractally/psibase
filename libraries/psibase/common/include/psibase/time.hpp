#pragma once
#include <psio/time.hpp>

#include <chrono>
#include <cstdint>

namespace psibase
{
   // Time values are std::chrono types, which PSIO serializes itself
   // (psio/time.hpp): a duration is its tick count; a system_clock time point
   // is its tick count since the Unix epoch in every binary format (so keys
   // sort chronologically) and an RFC 3339 UTC string in JSON.
   using Seconds       = std::chrono::duration<std::int64_t>;
   using MicroSeconds  = std::chrono::duration<std::int64_t, std::micro>;
   using TimePointSec  = std::chrono::time_point<std::chrono::system_clock, Seconds>;
   using TimePointUSec = std::chrono::time_point<std::chrono::system_clock, MicroSeconds>;

   // An unsigned 32-bit count of whole seconds since the Unix epoch: 1970
   // to 2106-02-07T06:28:15Z. It is what a block's time is (BlockTime,
   // block.hpp; gofractally/psibase#2581). Packed it is the plain 32-bit
   // integer, 4 bytes; in JSON the RFC 3339 text with no fraction
   // ("2026-01-01T00:00:00Z"), and PSIO's reader takes a fraction of zeros
   // and refuses any other, as it refuses a time the 32 bits cannot hold.
   //
   // ITS ARITHMETIC IS UNSIGNED. The difference of two of them is a
   // Seconds32 and wraps when the first is the earlier one: take a
   // difference in 64 bits (secondsOf below, or convert one side to
   // TimePointSec first). Adding a signed 64-bit duration (psibase::Seconds,
   // std::chrono::seconds) gives a 64-bit time point, which does not wrap.
   // Adding a duration whose count is 32 bits does NOT: the sum stays in 32
   // unsigned bits and wraps at either end before anything can check it.
   // std::chrono::days and weeks count in int everywhere, and minutes and
   // hours count in long, which is 32 bits in a service (wasm32). Add
   // Seconds{...}, or work on secondsOf.
   //
   // AND std::chrono NARROWS WITHOUT A WORD: a 64-bit count of seconds, or a
   // 64-bit time point in seconds, converts to these implicitly (only the
   // period is checked, not the width), so `blockTime = other + Seconds{n}`
   // compiles and cuts the sum to 32 bits. Wherever a 64-bit value becomes
   // a block's time, write blockTimeFrom / blockTimeFromSeconds (block.hpp):
   // they refuse what the 32 bits cannot hold.
   using Seconds32      = std::chrono::duration<std::uint32_t>;
   using TimePointSec32 = std::chrono::time_point<std::chrono::system_clock, Seconds32>;

   constexpr Seconds32 seconds32(std::uint32_t count)
   {
      return Seconds32{count};
   }
   // The count of seconds of a 32-bit time as a signed 64-bit integer: the
   // form to subtract in and to compare with other counts.
   constexpr std::int64_t secondsOf(TimePointSec32 time)
   {
      return static_cast<std::int64_t>(time.time_since_epoch().count());
   }

   // Monotonic (steady_clock) time points have no epoch that another node, or
   // another run of this node, shares. PSIO has no form for them: psio/time.hpp
   // accepts system_clock time points only (see
   // doc/migrations/2026-11-fracpack-to-pssz/pssz-conversion.md).
   using MonotonicTimePointSec  = std::chrono::time_point<std::chrono::steady_clock, Seconds>;
   using MonotonicTimePointUSec = std::chrono::time_point<std::chrono::steady_clock, MicroSeconds>;
}  // namespace psibase
