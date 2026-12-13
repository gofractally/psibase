#include <errno.h>
#include <cstdint>
#include <limits>
#include <memory>

#ifdef EOSIO_NATIVE
extern "C"
{
   size_t _current_memory();
   size_t _grow_memory(size_t);
}
#define CURRENT_MEMORY _current_memory()
#define GROW_MEMORY(X) _grow_memory(X)
#else
#define CURRENT_MEMORY __builtin_wasm_memory_size(0)
#define GROW_MEMORY(X) __builtin_wasm_memory_grow(0, X)
#endif

extern "C" char __heap_base;

namespace psibase
{
   namespace raw
   {
      [[clang::import_name("abortMessage"), noreturn]] void abortMessage(const char* message,
                                                                         uint32_t    len);
   }
}  // namespace psibase

namespace eosio
{
   struct dsmalloc
   {
      inline size_t align(size_t ptr, size_t align_amt)
      {
         return (ptr + align_amt - 1) & ~(align_amt - 1);
      }

      static constexpr uint32_t wasm_page_size = 64 * 1024;

      dsmalloc()
      {
         next_addr = (size_t)&__heap_base;
         // Where the memory ends, in bytes: memory.size counts pages. The
         // count was taken for the address as it was, so the first block
         // of a module always grew the memory, by one page less than the
         // pages the block ended within, and a module that starts with P
         // pages was left with P - 1 pages that nothing used
         // (gofractally/psibase#2526, the note on the constructor).
         next_page = CURRENT_MEMORY * wasm_page_size;
      }

      void* operator()(size_t sz, size_t align_amt = 16)
      {
         if (sz == 0)
            return NULL;

         // Where the block starts and ends, counted in 64 bits. In size_t
         // (32 bits in a service) a size near 4 GiB wrapped: the end came
         // out BELOW the heap's top, nothing was refused, and this block
         // and every later one lay over memory already handed out
         // (gofractally/psibase#2526). The same for an alignment that
         // carries the start past the last address.
         uint64_t start = (uint64_t{next_addr} + align_amt - 1) & ~(uint64_t{align_amt} - 1);
         if (start + sz > std::numeric_limits<size_t>::max())
            psibase::raw::abortMessage("service exceeded its memory limit", 33);
         size_t ret = static_cast<size_t>(start);
         next_addr  = ret + sz;

         if (next_addr > next_page)
         {
            size_t new_next_page = align(next_addr, wasm_page_size);
            if (GROW_MEMORY((new_next_page - next_page) >> 16) == -1)
               psibase::raw::abortMessage("service exceeded its memory limit", 33);
            next_page = new_next_page;
         }

         return (void*)ret;
      }

      size_t next_addr;
      size_t next_page;
   };

   // TODO: if other code uses this priority (gcc documents 101 as the highest priority), static initialization may malfunction
   dsmalloc _dsmalloc __attribute__((init_priority(101)));
}  // namespace eosio

extern "C"
{
   void* malloc(size_t size)
   {
      void* ret = eosio::_dsmalloc(size);
      return ret;
   }

   int posix_memalign(void** memptr, size_t alignment, size_t size)
   {
      if (alignment < sizeof(void*) || (alignment & (alignment - size_t(1))) != 0)
         return EINVAL;
      *memptr = eosio::_dsmalloc(size, alignment > 16 ? alignment : 16);
      return 0;
   }

   void* memset(void*, int, size_t);
   void* calloc(size_t count, size_t size)
   {
      // The product, counted in 64 bits. In size_t (32 bits in a service)
      // it wrapped, and the caller was handed a block of the wrapped size
      // as if it were count * size bytes, or a null pointer where it
      // wrapped to 0 (gofractally/psibase#2526). A product that is no
      // size is refused like any other block that does not fit.
      uint64_t bytes = uint64_t{count} * size;
      if (bytes > std::numeric_limits<size_t>::max())
         psibase::raw::abortMessage("service exceeded its memory limit", 33);
      if (void* ptr = eosio::_dsmalloc(static_cast<size_t>(bytes)))
      {
         memset(ptr, 0, static_cast<size_t>(bytes));
         return ptr;
      }
      return nullptr;
   }

   void* realloc(void* ptr, size_t size)
   {
      if (void* result = eosio::_dsmalloc(size))
      {
         // May read out of bounds, but that's okay, as the
         // contents of the memory are undefined anyway.
         memmove(result, ptr, size);
         return result;
      }
      return nullptr;
   }

   void* aligned_alloc(size_t alignment, size_t size)
   {
      if (size % alignment != 0)
         return nullptr;

      void* ptr;
      if (posix_memalign(&ptr, alignment, size) == 0)
         return ptr;

      return nullptr;
   }

   void free(void* ptr) {}

   // Define these to satisfy musl references.
   void* __libc_malloc(size_t) __attribute__((alias("malloc")));
   void  __libc_free(void*) __attribute__((alias("free")));
   void* __libc_calloc(size_t nmemb, size_t size) __attribute__((alias("calloc")));
}
