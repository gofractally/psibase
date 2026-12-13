#include <psibase/arguments.hpp>
#include <psibase/check.hpp>

#include <cstdlib>
#include <limits>

// The region `psibase_alloc` answers from: see psibase/arguments.hpp.
//
// A list of chunks from the heap. `top` is the chunk in use; the chunks
// above it were taken by deeper entries and are kept for the next that goes
// as deep. Every piece handed out is preceded by where the region stood
// before it, so that an entry can give its arguments back knowing only
// where they are.
//
// HOW LARGE A NEW CHUNK IS: twice the one below it and at most a page
// (largestGrownChunk); a piece that does not fit that has a chunk of its
// own, the piece and some room behind it (roomBehindLargePiece).
//
// Not "twice the one below it" without a limit, which this was. The chunk
// below may hold one large piece (a transaction of megabytes given to
// Transact, the body of a request given to http-server), and the next entry
// of the service while that one runs, with one byte of arguments, then took
// a chunk of twice that size: Transact, which holds a transaction once,
// could process one of a third of its memory and no more (10 MiB of the 32
// passed and 11 did not; with the arguments read by getCurrentAction,
// before the node placed them, 30 did).
//
// And the room behind a large piece, because a chunk is never given back:
// one made while the service holds something large for a moment
// (http-server, while the packed arguments of a call exist) stays above it
// in the heap, which cannot use the space under it again for anything
// larger. With the room, the entries a service gets while a large one runs
// have their arguments without a new chunk. (http-server and a body of
// 6.5 MiB: 420 pages, four times the body, with a page-sized chunk made at
// that moment; 315, three times, with the room, as before the node placed
// arguments: the request as it came, unpacked, and packed for a call.)
// packages/system/Transact/test/Transact-test.cpp, "Test transaction size",
// has both.

namespace
{
   struct Chunk
   {
      Chunk*        above;
      std::uint32_t size;
      std::uint32_t used;
      std::uint32_t unused;

      char* data() { return reinterpret_cast<char*>(this + 1); }
   };

   constexpr std::uint32_t firstChunkSize       = 4096 - sizeof(Chunk);
   constexpr std::uint32_t largestGrownChunk    = 65536 - sizeof(Chunk);
   constexpr std::uint32_t roomBehindLargePiece = firstChunkSize;

   // Zero-initialized: no constructor runs.
   Chunk* first = nullptr;
   Chunk* top   = nullptr;

   [[noreturn]] void outOfMemory()
   {
      psibase::raw::abortMessage("service exceeded its memory limit", 33);
   }

   // Never null: the node would take 0 for an address and write there
   void* fromHeap(std::uint32_t size)
   {
      auto result = std::malloc(size ? size : 1);
      if (!result)
         outOfMemory();
      return result;
   }

   void* take(std::uint32_t size)
   {
      // The pieces stay aligned to 8, and a piece has the mark before it.
      //
      // Counted in 64 bits, with what a chunk made for the piece adds to it:
      // in 32, a size within a few kilobytes of 4 GiB came out as a small
      // piece, for the node to write the whole size to. (No node asks for
      // one while a service's memory is 32 MiB: what it places is what it is
      // about to copy. A service that asks its own export can:
      // packages/psibase_tests, AskRegion.)
      auto wide = ((std::uint64_t{size} + 7) & ~std::uint64_t{7}) +
                  sizeof(psibase::internal::ArgumentsMark);
      if (wide + roomBehindLargePiece + sizeof(Chunk) > std::numeric_limits<std::uint32_t>::max())
         outOfMemory();
      auto need = static_cast<std::uint32_t>(wide);
      auto mark = psibase::internal::argumentsMark();
      if (!top || top->size - top->used < need)
      {
         Chunk*& link = top ? top->above : first;
         if (!link || link->size < need)
         {
            auto bytes = top ? top->size * 2 : firstChunkSize;
            if (bytes > largestGrownChunk)
               bytes = largestGrownChunk;
            if (bytes < need)
               bytes = need + roomBehindLargePiece;
            auto fresh   = static_cast<Chunk*>(fromHeap(sizeof(Chunk) + bytes));
            fresh->above = link;
            fresh->size  = bytes;
            link         = fresh;
         }
         top       = link;
         top->used = 0;
      }
      auto piece = top->data() + top->used;
      top->used += need;
      *reinterpret_cast<psibase::internal::ArgumentsMark*>(piece) = mark;
      return piece + sizeof(psibase::internal::ArgumentsMark);
   }
}  // namespace

std::uint32_t psibase::internal::answersToHeap = 0;

psibase::internal::ArgumentsMark psibase::internal::argumentsMark()
{
   return {top, top ? top->used : 0};
}

void psibase::internal::argumentsReset(ArgumentsMark mark)
{
   top = static_cast<Chunk*>(mark.chunk);
   if (top)
      top->used = mark.used;
}

psibase::internal::ArgumentsMark psibase::internal::argumentsEntered(const char*   args,
                                                                     std::uint32_t argsLen)
{
   // The node asked for these arguments last of all: if the region gave
   // them they are its last piece, and the mark is before them. If not
   // (no arguments, for which the node asked nothing; arguments the heap
   // gave, which end at no piece of a chunk), nothing of this entry is in
   // the region yet.
   if (argsLen && top && args + ((argsLen + 7) & ~std::uint32_t{7}) == top->data() + top->used)
      return reinterpret_cast<const ArgumentsMark*>(args)[-1];
   return argumentsMark();
}

// The node calls this, and nothing else may: no host call can be made while
// it runs (but an abort).
extern "C" [[clang::export_name("psibase_alloc")]] void* psibase_alloc(std::uint32_t size)
{
   if (psibase::internal::answersToHeap)
      return fromHeap(size);
   return take(size);
}
