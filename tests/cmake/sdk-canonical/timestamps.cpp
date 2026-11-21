#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
#include <psibase/transaction.hpp>
#include <psio/frac.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#else
#include <psibase/block.hpp>
#include <psio/to_key.hpp>
#endif
#include <cstdio>
#include <limits>

template<class T> bool check(const char* label, const T& value)
{
#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
   const auto bytes=psio::encode(psio::frac32{},value);
   const auto key=psio::encode(psio::key{},value);
   if(!psio::validate<T>(psio::frac32{},bytes).ok())return false;
   const auto decoded=psio::decode<T>(psio::frac32{},bytes);
   if(psio::encode(psio::frac32{},decoded)!=bytes)return false;
   for(std::size_t n=0;n<bytes.size();++n)
      if(psio::validate<T>(psio::frac32{},std::span<const char>(bytes).first(n)).ok())return false;
   if constexpr(std::is_same_v<T,psibase::Tapos>)
   {
      if(bytes.size()!=15 || decoded.expiration!=value.expiration)return false;
      if(!psio::validate_strict<T>(psio::frac32{},bytes).ok())return false;
      const auto pssz=psio::encode(psio::pssz{},value);
      if(pssz!=bytes || !psio::validate_strict<T>(psio::pssz{},pssz).ok())return false;
      psio::view<T,psio::pssz,psio::storage::const_borrow> view{pssz};
      if(view.template get<0>().get()!=value.expiration)return false;
   }
#else
   const auto bytes=psio::convert_to_frac(value);
   const auto key=psio::convert_to_key(value);
#endif
   std::printf("%s|",label);for(unsigned char c:bytes)std::printf("%02x",c);
   std::putchar('|');for(unsigned char c:key)std::printf("%02x",c);std::puts("");return true;
}
int main()
{
   using namespace psibase;
   for(std::int64_t count : {std::int64_t{-1},std::int64_t{0},std::int64_t{123},std::numeric_limits<std::int64_t>::min(),std::numeric_limits<std::int64_t>::max()})
   {
      const TimePointSec expiration{Seconds{count}};
      const Tapos tapos{expiration,0x01020304,1,5};
      if(!check("TimePointSec",expiration)||!check("Tapos",tapos))return 1;
   }
   if(!check("MicroSeconds",MicroSeconds{-1234567}) ||
      !check("TimePointUSec",TimePointUSec{MicroSeconds{1234567}}) ||
      !check("MonotonicTimePointSec",MonotonicTimePointSec{Seconds{-3}}))return 2;
   const Transaction transaction{Tapos{TimePointSec{Seconds{123}},0x01020304,1,5},
      {Action{AccountNumber{1},AccountNumber{2},MethodNumber{3},{'a','b'}}},
      {Claim{AccountNumber{4},{'a','b'}}}};
   if(!check("Transaction",transaction))return 3;
   // Existing public chrono behavior remains available on the actual aliases.
   if(std::chrono::ceil<Seconds>(MicroSeconds{1234567})!=Seconds{2} ||
      (transaction.tapos.expiration+Seconds{1}).time_since_epoch().count()!=124)return 4;
}
