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
   // (service/src/arguments.cpp), last in first out: an entry notes where
   // the region stood before its arguments (`argumentsEntered`) and puts
   // it back there when it returns (`argumentsReset`); an entry that never
   // returns, because it or something it called aborted, has them taken
   // back by the caller that is told (`argumentsReset`, from `callInto`).
   // A service can be entered while an outer entry still reads its own
   // arguments; those stay where they are, below.
   //
   // What the node asks `psibase_alloc` for on behalf of a host call in the
   // alloc form (`destSize <= 0`) comes from the same region and is given
   // back when the entry that made the call returns, whether or not that
   // entry had arguments, unless the call is made inside an
   // `AnswersToHeap`.

   /// Where the region stands
   struct ArgumentsMark
   {
      void*         chunk;
      std::uint32_t used;
   };
   ArgumentsMark argumentsMark();
   /// Gives back everything taken since `mark`
   void argumentsReset(ArgumentsMark mark);
   /// For an entry, before it does anything else: where the region stood
   /// before the node placed the entry's arguments. For an entry with no
   /// arguments, or with arguments that are not the region's (the heap's:
   /// see `AnswersToHeap`), that is where it stands now.
   ArgumentsMark argumentsEntered(const char* args, std::uint32_t argsLen);

   /// Not zero: `psibase_alloc` answers from the heap
   extern std::uint32_t answersToHeap;
}  // namespace psibase::internal

namespace psibase
{
   /// While one of these lives, the bytes the node places for a host call
   /// in the alloc form are the heap's (`malloc`): the caller's own, to
   /// keep or to `free`.
   ///
   /// The arguments of an entry are not such an answer: [callInto], under
   /// every call the SDK makes, puts this aside while the callee runs, so
   /// that an entry of this service made meanwhile has its arguments from
   /// the region as always. [raw::call] used directly does not: arguments
   /// placed under it stay on the heap.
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
      EntryArguments(const char* args, std::uint32_t argsLen)
          : args{args}, argsLen{argsLen}, mark{internal::argumentsEntered(args, argsLen)}
      {
      }
      EntryArguments(const EntryArguments&) = delete;
      ~EntryArguments() { internal::argumentsReset(mark); }
      std::span<const char> bytes() const { return {args, argsLen}; }
      const char*             args;
      std::uint32_t           argsLen;
      internal::ArgumentsMark mark;
   };
}  // namespace psibase
