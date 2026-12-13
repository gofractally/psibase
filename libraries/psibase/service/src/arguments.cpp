#include <psibase/arguments.hpp>
#include <psibase/check.hpp>

#include <cstdlib>

// The region `psibase_alloc` answers from: see psibase/arguments.hpp.
//
// A list of chunks from the heap, each at least twice the one below it.
// `top` is the chunk in use; the chunks above it were taken by deeper
// entries and are kept for the next that goes as deep. Every piece handed
// out is preceded by where the region stood before it, so that an entry
// can give its arguments back knowing only where they are.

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

   constexpr std::uint32_t firstChunkSize = 4096 - sizeof(Chunk);

   // Zero-initialized: no constructor runs.
   Chunk* first = nullptr;
   Chunk* top   = nullptr;

   // Never null: the node would take 0 for an address and write there
   void* fromHeap(std::uint32_t size)
   {
      auto result = std::malloc(size ? size : 1);
      if (!result)
         psibase::raw::abortMessage("service exceeded its memory limit", 33);
      return result;
   }

   void* take(std::uint32_t size)
   {
      // The pieces stay aligned to 8, and a piece has the mark before it
      auto need = ((size + 7) & ~std::uint32_t{7}) + sizeof(psibase::internal::ArgumentsMark);
      auto mark = psibase::internal::argumentsMark();
      if (!top || top->size - top->used < need)
      {
         Chunk*& link = top ? top->above : first;
         if (!link || link->size < need)
         {
            auto bytes = top ? top->size * 2 : firstChunkSize;
            if (bytes < need)
               bytes = need;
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
