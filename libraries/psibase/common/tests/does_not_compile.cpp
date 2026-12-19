// What must not compile.
//
// ctest builds this file once for each case below, with PSIBASE_TEST_<case>
// defined, and the case passes when the compiler stops with the words of
// the check (CMakeLists.txt, psibase_does_not_compile). Without a case the
// file compiles: that build is part of every build, so that a case is known
// to fail for its one difference and nothing else.
//
//   TWO_ACTIONS                  two actions of one service with one method
//                                number
//   TWO_HISTORY_EVENTS           two history events of one service with one
//                                number
//   TWO_MERKLE_EVENTS            two merkle events of one service with one
//                                number
//   ACTION_WITHOUT_NUMBER        an action whose name has no number
//   HISTORY_EVENT_WITHOUT_NUMBER a history event whose name has no number
//   MERKLE_EVENT_WITHOUT_NUMBER  a merkle event whose name has no number
//
// Names that differ only in upper and lower case have one number: the
// codec of method names folds case before anything else. A name of more
// than 256 characters has no number: the codec gives 0 for it, which is
// also the empty name and what any text that names no method reads as.

#include <psibase/Actor.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>

#include <cstddef>
#include <cstdint>
#include <optional>

// 257 characters
#define PSIBASE_TEST_LONG_NAME \
   a0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789abcdef

struct DoesNotCompileLedger : psibase::Service
{
   void transfer(std::uint32_t amount) {}
#if defined(PSIBASE_TEST_TWO_ACTIONS)
   void Transfer(std::uint32_t amount) {}
#elif defined(PSIBASE_TEST_ACTION_WITHOUT_NUMBER)
   void PSIBASE_TEST_LONG_NAME(std::uint32_t amount) {}
#else
   void transferTo(std::uint32_t amount) {}
#endif

   struct Events
   {
      struct History
      {
         void moved(std::uint32_t amount) {}
#if defined(PSIBASE_TEST_TWO_HISTORY_EVENTS)
         void Moved(std::uint32_t amount) {}
#elif defined(PSIBASE_TEST_HISTORY_EVENT_WITHOUT_NUMBER)
         void PSIBASE_TEST_LONG_NAME(std::uint32_t amount) {}
#else
         void movedTo(std::uint32_t amount) {}
#endif
      };
      struct Merkle
      {
         void sealed(std::uint32_t amount) {}
#if defined(PSIBASE_TEST_TWO_MERKLE_EVENTS)
         void Sealed(std::uint32_t amount) {}
#elif defined(PSIBASE_TEST_MERKLE_EVENT_WITHOUT_NUMBER)
         void PSIBASE_TEST_LONG_NAME(std::uint32_t amount) {}
#else
         void sealedAt(std::uint32_t amount) {}
#endif
      };
   };
};

// (The name is written out where it is reflected: the reflection takes the
// spelling of its argument as it stands there.)
#if defined(PSIBASE_TEST_TWO_ACTIONS)
PSIO_REFLECT(DoesNotCompileLedger, method(transfer, amount), method(Transfer, amount))
#elif defined(PSIBASE_TEST_ACTION_WITHOUT_NUMBER)
PSIO_REFLECT(
    DoesNotCompileLedger,
    method(transfer, amount),
    method(
        a0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789abcdef,
        amount))
#else
PSIO_REFLECT(DoesNotCompileLedger, method(transfer, amount), method(transferTo, amount))
#endif

#if defined(PSIBASE_TEST_TWO_HISTORY_EVENTS)
PSIBASE_REFLECT_HISTORY_EVENTS(DoesNotCompileLedger, method(moved, amount), method(Moved, amount))
#elif defined(PSIBASE_TEST_HISTORY_EVENT_WITHOUT_NUMBER)
PSIBASE_REFLECT_HISTORY_EVENTS(
    DoesNotCompileLedger,
    method(moved, amount),
    method(
        a0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789abcdef,
        amount))
#else
PSIBASE_REFLECT_HISTORY_EVENTS(DoesNotCompileLedger, method(moved, amount), method(movedTo, amount))
#endif

#if defined(PSIBASE_TEST_TWO_MERKLE_EVENTS)
PSIBASE_REFLECT_MERKLE_EVENTS(DoesNotCompileLedger, method(sealed, amount), method(Sealed, amount))
#elif defined(PSIBASE_TEST_MERKLE_EVENT_WITHOUT_NUMBER)
PSIBASE_REFLECT_MERKLE_EVENTS(
    DoesNotCompileLedger,
    method(sealed, amount),
    method(
        a0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789abcdef,
        amount))
#else
PSIBASE_REFLECT_MERKLE_EVENTS(DoesNotCompileLedger,
                              method(sealed, amount),
                              method(sealedAt, amount))
#endif

// What a service's dispatcher asks: PSIBASE_DISPATCH is dispatch<Service>,
// which finds the action a call names with findAction.
static_assert(psibase::findAction<DoesNotCompileLedger>(psibase::MethodNumber{"transfer"}) ==
              std::optional<std::size_t>{0});

// What a service does to emit its events. The events that are emitted are
// the well-named ones: a kind of events is refused whole, whichever of its
// events is emitted.
void doesNotCompileEmit(std::uint32_t amount)
{
   psibase::EventEmitter<DoesNotCompileLedger> emit;
   emit.history().moved(amount);
   emit.merkle().sealed(amount);
}
