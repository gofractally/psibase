#include <services/test/IndexRead.hpp>

#include <psibase/dispatch.hpp>
#include <services/system/Db.hpp>

using namespace psibase;
using namespace TestService;

std::optional<std::vector<char>> IndexRead::read(DbId              db,
                                                 std::vector<char> prefix,
                                                 std::vector<char> key)
{
   UniqueKvHandle handle =
       to<SystemService::Db>().open(db, std::span<const char>{prefix}, KvMode::read);
   return kvGetRaw(static_cast<KvHandle>(handle), key);
}

void IndexRead::open(DbId db, std::vector<char> prefix, KvMode mode)
{
   UniqueKvHandle handle = to<SystemService::Db>().open(db, std::span<const char>{prefix}, mode);
}

PSIBASE_DISPATCH(IndexRead)
