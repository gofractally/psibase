#pragma once

#include <array>
#include <cstddef>
#include <optional>
#include <psibase/check.hpp>
#include <psio/detail/nested_fwd.hpp>
#include <psio/pssz.hpp>
#include <psio/reflect.hpp>
#include <span>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <utility>
#include <variant>
#include <vector>

// THE RULE for the bytes of a consensus object that come from outside (a
// peer, a block log, a record, a proof, a snapshot): they are taken only
// if they are EXACTLY the packing of what is read from them. No place the
// type does not have, no place at the end that holds nothing, no offset
// or byte that packing would not write. So one value has one byte string,
// and a hash of the bytes as given is the hash of the value packed
// (doc/consensus/header-v2.md, section 4: L3, and L2 which it guards).
//
// PSSZ itself lets a reader skip places it does not know
// (psio::from_pssz): that is for services and their rows, not for what
// nodes hash, sign and hand on.
//
// The twin of exact_pssz in rust/psibase/src/block_id.rs, which reads,
// packs and compares. Here nothing is read or packed: psio's exact
// validation walks the bytes where they lie and says the same of them
// (it accepts b exactly when the packing of what b unpacks to is b), with
// one difference that ExactShape removes.
//
// The difference: a packed value inside (a transaction of a block, which
// the block carries as the bytes that were signed). Reading and packing
// copies those bytes, so the Rust rule holds the list around them and not
// their inside; the inside is held to the reader's own validation, and
// its id and its signatures are over the bytes as carried. psio's exact
// validation would walk into them and hold them to exactness as well, and
// a C++ node would refuse a block the Rust node takes. So a type in which
// a packed value lies says which record its exactness is that of:
// ExactShape<T>::type, T with each such value as the list of bytes it is
// on the wire. A type that has none is its own shape.

namespace psibase
{
   /// The refusal of exactPssz
   inline constexpr std::string_view notExactPssz =
       "its bytes are not exactly the packing of what they hold";

   namespace detail
   {
      // Whether a packed value (psio::nested, psio::shared_pssz,
      // psio::pssz_buffer) lies in a T: in a member, an element, an
      // alternative. A type this does not know how to look into counts as
      // having none: the lists, optionals and records of the node's
      // consensus objects are all looked into.
      template <typename T>
      struct HoldsPacked : std::false_type
      {
      };
      template <typename T>
         requires psio::detail::is_nested_v<T>
      struct HoldsPacked<T> : std::true_type
      {
      };
      template <typename T, typename A>
      struct HoldsPacked<std::vector<T, A>> : HoldsPacked<T>
      {
      };
      template <typename T>
      struct HoldsPacked<std::optional<T>> : HoldsPacked<T>
      {
      };
      template <typename T, std::size_t N>
      struct HoldsPacked<std::array<T, N>> : HoldsPacked<T>
      {
      };
      template <typename A, typename B>
      struct HoldsPacked<std::pair<A, B>>
          : std::bool_constant<HoldsPacked<A>::value || HoldsPacked<B>::value>
      {
      };
      template <typename... T>
      struct HoldsPacked<std::tuple<T...>> : std::bool_constant<(HoldsPacked<T>::value || ...)>
      {
      };
      template <typename... T>
      struct HoldsPacked<std::variant<T...>> : std::bool_constant<(HoldsPacked<T>::value || ...)>
      {
      };
      template <typename T>
         requires(!psio::detail::is_nested_v<T> && psio::Reflected<T>)
      struct HoldsPacked<T> : HoldsPacked<typename psio::reflect<T>::member_types>
      {
      };
   }  // namespace detail

   /// The record whose exact validation is the exactness of a T's bytes.
   /// Defined for every type in which no packed value lies (the type
   /// itself); a type that holds one says its shape where it is declared,
   /// or the exact functions do not compile for it.
   template <typename T>
   struct ExactShape;
   template <typename T>
      requires(!detail::HoldsPacked<T>::value)
   struct ExactShape<T>
   {
      using type = T;
   };

   /// FOR TESTS ONLY. While one lives, the guard is off on this thread: a
   /// test can then show that an id is that of the bytes received and not
   /// of the value packed again (L2) on bytes the guard would have
   /// refused. No node code makes one, and no setting reaches it. The
   /// twin of with_the_exact_guard_off_for_a_test.
   struct ExactGuardOffForATest
   {
      ExactGuardOffForATest();
      ~ExactGuardOffForATest();
      ExactGuardOffForATest(const ExactGuardOffForATest&)            = delete;
      ExactGuardOffForATest& operator=(const ExactGuardOffForATest&) = delete;

     private:
      bool before;
   };
   bool exactGuardIsOff();

   /// Whether `bytes` are exactly the packing of the T they hold. Nothing
   /// is unpacked and nothing is allocated.
   template <typename T>
   bool isExactPssz(std::span<const char> bytes)
   {
      using Shape = typename ExactShape<T>::type;
      if (exactGuardIsOff())
         return psio::validate_pssz<T>(bytes).ok();
      // (The packed values inside are held to their own validation by
      // the first walk, and are lists of bytes to the second.)
      if constexpr (!std::is_same_v<Shape, T>)
         if (!psio::validate_pssz<T>(bytes).ok())
            return false;
      return psio::validate_strict<Shape>(psio::pssz{}, bytes).ok();
   }

   /// The same of a packed value this program holds: its bytes were
   /// validated as a T when they were taken, and are not walked for that
   /// again.
   template <typename T>
   bool isExactPssz(const psio::shared_pssz<T>& packed)
   {
      using Shape = typename ExactShape<T>::type;
      if (exactGuardIsOff())
         return true;
      return psio::validate_strict<Shape>(psio::pssz{}, psio::bytes(packed)).ok();
   }

   /// The T of bytes that are exactly its packing. Bytes that are not a
   /// T at all are refused as psio::from_pssz refuses them; bytes that
   /// are a T in another byte string with `notExactPssz`.
   template <typename T>
   T exactPssz(std::span<const char> bytes)
   {
      if (isExactPssz<T>(bytes))
         return psio::from_pssz<T>(psio::trusted{bytes});
      // Which of the two: the reader's own refusal, or ours
      (void)psio::from_pssz<T>(bytes);
      abortMessage(notExactPssz);
   }
}  // namespace psibase
