// Counts the mutex acquisitions and heap allocations of a process PER THREAD
// (by thread name), and for the threads whose name starts with
// $COUNT_LOCKS_SITES, the mutex acquisitions by call site (plan T32, phase
// 2: "zero mutex acquisitions on the inline path of a query").
//
//   cc -O2 -dynamiclib -o count_locks.dylib count_locks.c
//   DYLD_INSERT_LIBRARIES=count_locks.dylib COUNT_LOCKS_FILE=/tmp/x.locks \
//       COUNT_LOCKS_SITES=http- psinode-rs ...
//
// macOS only (dyld interposing). What is counted:
//
//   pthread_mutex_lock, pthread_mutex_trylock   std::sync::Mutex of this
//                                               toolchain (a boxed
//                                               pthread_mutex_t), and every C
//                                               library's mutex
//   pthread_rwlock_wrlock, pthread_rwlock_rdlock
//   malloc, calloc, realloc
//
// Not counted, because they are not calls into a library: std's RwLock on
// macOS (its own queue), atomics and spin loops, parking_lot (not linked by
// the node). The allocator's own locks (os_unfair_lock inside libmalloc)
// are not interposable either.
//
// Every 250 ms the whole table is rewritten to $COUNT_LOCKS_FILE:
//
//   time <unix microseconds>
//   thread <name> locks <n> allocs <n>
//   ...
//   site <count> <thread name> <symbol> <- <symbol> <- <symbol>
//
// Thread names are read when a thread makes its first counted call and
// again at each report (Rust names a thread after it has started).
#define _GNU_SOURCE
#include <dlfcn.h>
#include <execinfo.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include <unistd.h>

#define MAX_THREADS 256
#define MAX_SITES 4096
#define DEPTH 3

struct counter
{
   _Atomic unsigned long long locks, allocs;
   pthread_t                  thread;
   _Atomic int                used;
   char                       name[64];
   int                        sites;
} __attribute__((aligned(128)));

static struct counter      counters[MAX_THREADS];
static _Atomic int         next_counter;
static __thread struct counter* mine;
static __thread int        inside;

struct site
{
   _Atomic unsigned long long count;
   _Atomic(void*)             key;
   void*                      frames[DEPTH];
   struct counter*            thread;
};
static struct site sites[MAX_SITES];
static const char* site_prefix;

static struct counter* me(void)
{
   if (!mine)
   {
      int i = atomic_fetch_add(&next_counter, 1);
      if (i >= MAX_THREADS)
         i = MAX_THREADS - 1;
      mine         = &counters[i];
      mine->thread = pthread_self();
      atomic_store(&mine->used, 1);
   }
   return mine;
}

static void refresh_name(struct counter* c)
{
   char name[64] = "";
   pthread_getname_np(c->thread, name, sizeof name);
   if (name[0] && strcmp(name, c->name))
   {
      strlcpy(c->name, name, sizeof c->name);
      c->sites = site_prefix && !strncmp(name, site_prefix, strlen(site_prefix));
   }
}

static void record_site(struct counter* c)
{
   if (inside)
      return;
   inside = 1;
   void* frames[DEPTH + 2] = {0};
   int   n                 = backtrace(frames, DEPTH + 2);
   // frames[0] is this function, frames[1] the interposer.
   void* key = (void*)((unsigned long)(n > 2 ? frames[2] : 0) ^ ((unsigned long)(n > 3 ? frames[3] : 0) << 7) ^
                       ((unsigned long)(n > 4 ? frames[4] : 0) << 13) ^ (unsigned long)c);
   if (!key)
      key = (void*)1;
   unsigned long h = ((unsigned long)key * 0x9e3779b97f4a7c15ull) >> 40;
   for (int probe = 0; probe < 64; ++probe)
   {
      struct site* s   = &sites[(h + probe) % MAX_SITES];
      void*        cur = atomic_load(&s->key);
      if (!cur)
      {
         void* expected = 0;
         if (atomic_compare_exchange_strong(&s->key, &expected, key))
         {
            s->thread = c;
            memcpy(s->frames, frames + 2, sizeof s->frames);
            cur = key;
         }
         else
            cur = expected;
      }
      if (cur == key)
      {
         atomic_fetch_add_explicit(&s->count, 1, memory_order_relaxed);
         break;
      }
   }
   inside = 0;
}

static void locked(void)
{
   struct counter* c = me();
   atomic_fetch_add_explicit(&c->locks, 1, memory_order_relaxed);
   if (c->sites)
      record_site(c);
}

static int my_lock(pthread_mutex_t* m)
{
   locked();
   return pthread_mutex_lock(m);
}
static int my_trylock(pthread_mutex_t* m)
{
   locked();
   return pthread_mutex_trylock(m);
}
static int my_wrlock(pthread_rwlock_t* m)
{
   locked();
   return pthread_rwlock_wrlock(m);
}
static int my_rdlock(pthread_rwlock_t* m)
{
   locked();
   return pthread_rwlock_rdlock(m);
}
static void* my_malloc(size_t n)
{
   if (!inside)
      atomic_fetch_add_explicit(&me()->allocs, 1, memory_order_relaxed);
   return malloc(n);
}
static void* my_calloc(size_t a, size_t b)
{
   if (!inside)
      atomic_fetch_add_explicit(&me()->allocs, 1, memory_order_relaxed);
   return calloc(a, b);
}
static void* my_realloc(void* p, size_t n)
{
   if (!inside)
      atomic_fetch_add_explicit(&me()->allocs, 1, memory_order_relaxed);
   return realloc(p, n);
}

#define INTERPOSE(mine, theirs)                                                      \
   __attribute__((used)) static struct                                               \
   {                                                                                 \
      const void* replacement;                                                       \
      const void* replacee;                                                          \
   } interpose_##theirs __attribute__((section("__DATA,__interpose"))) = {          \
       (const void*)(unsigned long)&mine, (const void*)(unsigned long)&theirs}

INTERPOSE(my_lock, pthread_mutex_lock);
INTERPOSE(my_trylock, pthread_mutex_trylock);
INTERPOSE(my_wrlock, pthread_rwlock_wrlock);
INTERPOSE(my_rdlock, pthread_rwlock_rdlock);
INTERPOSE(my_malloc, malloc);
INTERPOSE(my_calloc, calloc);
INTERPOSE(my_realloc, realloc);

static const char* symbol(void* address, char* buffer, size_t size)
{
   Dl_info info;
   if (address && dladdr(address, &info) && info.dli_sname)
      snprintf(buffer, size, "%s", info.dli_sname);
   else
      snprintf(buffer, size, "%p", address);
   return buffer;
}

static void* report(void* arg)
{
   const char* path = arg;
   char        tmp[1024];
   snprintf(tmp, sizeof tmp, "%s.tmp", path);
   inside = 1;  // this thread is not counted
   for (;;)
   {
      FILE* f = fopen(tmp, "w");
      if (!f)
         return 0;
      struct timeval tv;
      gettimeofday(&tv, 0);
      fprintf(f, "time %lld\n", (long long)tv.tv_sec * 1000000 + tv.tv_usec);
      int n = atomic_load(&next_counter);
      if (n > MAX_THREADS)
         n = MAX_THREADS;
      for (int i = 0; i < n; ++i)
      {
         struct counter* c = &counters[i];
         if (!atomic_load(&c->used))
            continue;
         refresh_name(c);
         fprintf(f, "thread %s locks %llu allocs %llu\n", c->name[0] ? c->name : "?", atomic_load(&c->locks),
                 atomic_load(&c->allocs));
      }
      for (int i = 0; i < MAX_SITES; ++i)
      {
         struct site* s = &sites[i];
         if (!atomic_load(&s->key))
            continue;
         char a[512], b[512], c[512];
         fprintf(f, "site %llu %s %s <- %s <- %s\n", atomic_load(&s->count), s->thread ? s->thread->name : "?",
                 symbol(s->frames[0], a, sizeof a), symbol(s->frames[1], b, sizeof b), symbol(s->frames[2], c, sizeof c));
      }
      fclose(f);
      rename(tmp, path);
      usleep(250000);
   }
}

__attribute__((constructor)) static void start(void)
{
   const char* path = getenv("COUNT_LOCKS_FILE");
   if (!path)
      return;
   site_prefix = getenv("COUNT_LOCKS_SITES");
   pthread_t t;
   pthread_create(&t, 0, report, (void*)path);
}
