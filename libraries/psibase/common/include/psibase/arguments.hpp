#pragma once

#include <cstdint>
#include <span>

namespace psibase::internal
{
   // WHERE THE NODE PUTS THE ARGUMENTS OF AN ENTRY
   //
   // Before the node enters `called`, or another entry that takes bytes, it
   // asks the instance's export `psibase_alloc` for room and copies the
   // arguments there (doc/consensus/host-api.md, section 3). In a service
   // linked the default way `free` does nothing, so arguments taken from
   // the heap would stay for the life of the instance: a service called
   // 1,000 times in a transaction would keep 1,000 of them.
   //
   // So `psibase_alloc` takes them from a region of its own
   // (service/src/arguments.cpp), last in first out: the entry gives its
   // arguments back when it returns (`argumentsRelease`), and an entry that
   // never returns, because it or something it called aborted, has them
   // taken back by the caller that is told (`argumentsReset`, from
   // `callInto`). A service can be entered while an outer entry still reads
   // its own arguments; those stay where they are, below.
   //
   // What the node asks `psibase_alloc` for on behalf of a host call in the
   // alloc form (`destSize <= 0`) comes from the same region and is given
   // back with the arguments of the entry that made the call, unless that
   // call is made inside an `AnswersToHeap`.

   /// Where the region stands
   struct ArgumentsMark
   {
      void*         chunk;
      std::uint32_t used;
   };
   ArgumentsMark argumentsMark();
   /// Gives back everything taken since `mark`
   void argumentsReset(ArgumentsMark mark);
   /// Gives back the arguments an entry was given, and all taken since
   void argumentsRelease(const char* args, std::uint32_t argsLen);

   /// Not zero: `psibase_alloc` answers from the heap
   extern std::uint32_t answersToHeap;
}  // namespace psibase::internal

namespace psibase
{
   /// While one of these lives, the bytes the node places for a host call
   /// in the alloc form are the heap's (`malloc`): the caller's own, to
   /// keep or to `free`.
   ///
   /// Not to be held across [call]: the arguments of a service that is
   /// entered meanwhile would go to the heap as well.
   struct AnswersToHeap
   {
      AnswersToHeap() { ++internal::answersToHeap; }
      AnswersToHeap(const AnswersToHeap&) = delete;
      ~AnswersToHeap() { --internal::answersToHeap; }
   };

   /// For an entry written by hand (`called`, `serve`, `recv`, `close`,
   /// `processTransaction`): the bytes the node placed for it, given back
   /// when the entry returns. Declare it first; nothing that points into
   /// the bytes may outlive it.
   ///
   /// An entry written by hand must have one: it is also what links
   /// `psibase_alloc` into the service (PSIBASE_DISPATCH does both).
   struct EntryArguments
   {
      EntryArguments(const char* args, std::uint32_t argsLen) : args{args}, argsLen{argsLen} {}
      EntryArguments(const EntryArguments&) = delete;
      ~EntryArguments() { internal::argumentsRelease(args, argsLen); }
      std::span<const char> bytes() const { return {args, argsLen}; }
      const char*   args;
      std::uint32_t argsLen;
   };
}  // namespace psibase
