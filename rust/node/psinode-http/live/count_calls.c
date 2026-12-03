// Counts heap allocations and mutex acquisitions of a process it is loaded
// into, without changing the program (plan T32, phase 0: what a delivered
// event costs the C++ node).
//
//   cc -O2 -dynamiclib -o count_calls.dylib count_calls.c
//   DYLD_INSERT_LIBRARIES=count_calls.dylib COUNT_CALLS_FILE=/tmp/x.counts psinode ...
//
// macOS only (dyld interposing). malloc, calloc, realloc, free and
// pthread_mutex_lock (which is what std::mutex takes) are counted with
// relaxed atomics; a thread of this library appends one line to
// $COUNT_CALLS_FILE every 250 ms:
//
//   <unix microseconds> <malloc+calloc+realloc> <free> <pthread_mutex_lock> <bytes asked for>
//
// The counting itself costs each call one atomic add on a shared line, so a
// run with this loaded is slower than one without; use it for counts, not
// for times.
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/time.h>
#include <unistd.h>

static _Atomic unsigned long long allocs, frees, locks, bytes;

static void* my_malloc(size_t n)
{
   atomic_fetch_add_explicit(&allocs, 1, memory_order_relaxed);
   atomic_fetch_add_explicit(&bytes, n, memory_order_relaxed);
   return malloc(n);
}
static void* my_calloc(size_t a, size_t b)
{
   atomic_fetch_add_explicit(&allocs, 1, memory_order_relaxed);
   atomic_fetch_add_explicit(&bytes, a * b, memory_order_relaxed);
   return calloc(a, b);
}
static void* my_realloc(void* p, size_t n)
{
   atomic_fetch_add_explicit(&allocs, 1, memory_order_relaxed);
   atomic_fetch_add_explicit(&bytes, n, memory_order_relaxed);
   return realloc(p, n);
}
static void my_free(void* p)
{
   if (p)
      atomic_fetch_add_explicit(&frees, 1, memory_order_relaxed);
   free(p);
}
static int my_lock(pthread_mutex_t* m)
{
   atomic_fetch_add_explicit(&locks, 1, memory_order_relaxed);
   return pthread_mutex_lock(m);
}

#define INTERPOSE(mine, theirs)                                                      \
   __attribute__((used)) static struct                                               \
   {                                                                                 \
      const void* replacement;                                                       \
      const void* replacee;                                                          \
   } interpose_##theirs __attribute__((section("__DATA,__interpose"))) = {          \
       (const void*)(unsigned long)&mine, (const void*)(unsigned long)&theirs}

INTERPOSE(my_malloc, malloc);
INTERPOSE(my_calloc, calloc);
INTERPOSE(my_realloc, realloc);
INTERPOSE(my_free, free);
INTERPOSE(my_lock, pthread_mutex_lock);

static void* report(void* arg)
{
   const char* path = arg;
   FILE*       f    = fopen(path, "a");
   if (!f)
      return 0;
   for (;;)
   {
      struct timeval tv;
      gettimeofday(&tv, 0);
      fprintf(f, "%lld %llu %llu %llu %llu\n", (long long)tv.tv_sec * 1000000 + tv.tv_usec,
              atomic_load(&allocs), atomic_load(&frees), atomic_load(&locks), atomic_load(&bytes));
      fflush(f);
      usleep(250000);
   }
}

__attribute__((constructor)) static void start(void)
{
   const char* path = getenv("COUNT_CALLS_FILE");
   if (!path)
      return;
   pthread_t t;
   pthread_create(&t, 0, report, (void*)path);
}
