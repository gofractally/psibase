// A service with DWARF for the service-debugging tests (ServiceDebugTests.cpp):
// the C counterpart of psizam-debug-service.wat, with the modes the tests need
// a source position for. psizam-debug-dwarf-service.wasm is this file compiled
// with wasi-sdk 29.0 (clang 21.1.4):
//
//   cd libraries/psibase/native/tests && $WASI_SDK/bin/clang --target=wasm32-wasip1 -g -O0 \
//     -fdebug-compilation-dir=. -nostdlib -Wl,--no-entry -Wl,-z,stack-size=8388608 \
//     -Wl,--export=start -Wl,--export=processTransaction -Wl,--export=called \
//     -Wl,--export=psibase_alloc \
//     -o psizam-debug-dwarf-service.wasm psizam-debug-dwarf-service.c
//
// Run it from this directory with the relative file name, so the DWARF names
// the source as "psizam-debug-dwarf-service.c" and holds no absolute path. The
// tests require the lines marked below (the constants at the top of
// ServiceDebugTests.cpp); keep the two in step and rebuild the .wasm whenever
// this file changes. The linear stack is large so that runaway recursion ends
// at the chain's stack budget and not at the end of the module's own stack.
//
// As in the .wat service, the byte after "####" in the bytes an entry is given
// is the mode and the next byte an argument.

typedef unsigned int       u32;
typedef unsigned long long u64;
typedef long long          i64;

#define IMPORT(name) __attribute__((import_module("env"), import_name(#name)))
IMPORT(call)
i64 call(u64 sender, u64 service, u64 method, const char* args, u32 size, u64 flags, char* dest, int destSize);
IMPORT(abortMessage) void abortMessage(const char* message, u32 size);
IMPORT(writeConsole) void writeConsole(const char* text, u32 size);
IMPORT(setRetval) void setRetval(const char* data, u32 size);
IMPORT(kvOpen) u32 kvOpen(u32 db, const char* prefix, u32 size, u32 mode);
IMPORT(kvPut)
i64 kvPut(u32 handle, const char* key, u32 keySize, const char* value, u32 size, u32 flags);

// Two calls of the peer service, written in by the test: the sender, the
// service, and six bytes of arguments.
struct peer_call
{
   u64  sender;
   u64  service;
   char arguments[8];
};
union peer_slot
{
   char             marker[24];
   struct peer_call call;
};
union peer_slot peer_abort_action = {"DEBUG_PEER_ABORT_ACTION"};
union peer_slot peer_write_action = {"DEBUG_PEER_WRITE_ACTION"};

// What the node places for an entry, and what a call of the peer answered
static char placed[4096];
static char answer[64];
static int  mode;
static char argument;

char* psibase_alloc(u32 size)
{
   // (bytes too long for the buffer are given an address the node refuses)
   return size <= sizeof(placed) ? placed : (char*)-1;
}

static void read_action(const char* bytes, u32 size)
{
   // The node calls back into a running service, so a mode must not outlive
   // its action.
   mode = 0;
   for (u32 at = 0; at + 6 <= size; ++at)
      if (bytes[at] == '#' && bytes[at + 1] == '#' && bytes[at + 2] == '#' &&
          bytes[at + 3] == '#')
      {
         mode     = bytes[at + 4];
         argument = bytes[at + 5];
         return;
      }
}

static i64 send(const struct peer_call* to)
{
   return call(to->sender, to->service, 0, to->arguments, 6, 0, answer, sizeof(answer));
}

static void debug_write(void)
{
   char key[8]   = {'d', 'e', 'b', 'u', 'g', '-', 'k', argument};
   char value[4] = {argument, 0, 0, 0};
   u32  handle   = kvOpen(0, key, 0, 3);  // DbId::service, no prefix, KvMode::readWrite
   kvPut(handle, key, sizeof(key), value, sizeof(value), 0);
   writeConsole("debug fixture ran", 17);
   setRetval(value, sizeof(value));
}

u64 debug_recurse(u64 depth)
{
   return debug_recurse(depth + 1) + 1;  // recurseLine
}

void debug_inner(int failure)
{
   volatile int zero = 0;
   i64          told = 0;
   if (failure == 1)
      debug_write();
   else if (failure == 2)
      __builtin_trap();
   else if (failure == 3)
      abortMessage("debug fixture abort", 19);  // abortLine
   else if (failure == 4)
      debug_recurse(0);
   else if (failure == 5)
      for (;;)
         ;
   else if (failure == 6)
      zero = 1 / zero;  // divideLine
   else if (failure == 13)
   {
      // The peer aborts: a service that is told of an abort must itself
      // abort, and this one passes the peer's bytes on.
      told = send(&peer_abort_action.call);
      if (told < 0)
         abortMessage(answer, (u32)(-told - 1));  // passOnLine
   }
   else if (failure == 14)
   {
      told = send(&peer_write_action.call);
      if (told < 0)
         abortMessage(answer, (u32)(-told - 1));
      debug_write();
   }
}

void debug_middle(int failure)
{
   int doubled = failure * 2;
   debug_inner(doubled / 2);  // middleLine
}

void debug_outer(const char* bytes, u32 size)
{
   read_action(bytes, size);
   debug_middle(mode);  // outerLine
}

void start(u64 service) {}

void processTransaction(const char* bytes, u32 size)
{
   debug_outer(bytes, size);  // entryLine
}

void called(u64 sender, u64 service, u64 method, const char* bytes, u32 size)
{
   debug_outer(bytes, size);
}
