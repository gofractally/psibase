#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
#include <psibase/action.hpp>
#include <psio/frac.hpp>
#include <psio/json.hpp>
#include <psio/key.hpp>
#else
#include <psibase/block.hpp>
#include <psio/to_key.hpp>
#endif
#include <cstdio>

template<class T> bool check(const char* name,const T& value)
{
#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
   const auto wire=psio::encode(psio::frac32{},value);
   const auto key=psio::encode(psio::key{},value);
   if(!psio::validate<T>(psio::frac32{},wire).ok())return false;
   const auto decoded=psio::decode<T>(psio::frac32{},wire);
   if(decoded.rawData!=value.rawData || decoded.service!=value.service)return false;
   if constexpr(std::is_same_v<T,psibase::Action>)
      if(decoded.sender!=value.sender || decoded.method!=value.method)return false;
   for(std::size_t n=0;n<wire.size();++n)
      if(psio::validate<T>(psio::frac32{},std::span<const char>(wire).first(n)).ok())return false;
#else
   const auto wire=psio::convert_to_frac(value);
   const auto key=psio::convert_to_key(value);
#endif
   std::printf("%s|",name);for(unsigned char c:wire)std::printf("%02x",c);
   std::putchar('|');for(unsigned char c:key)std::printf("%02x",c);std::puts("");
   return true;
}
int main(int argc, char**)
{
   using psibase::AccountNumber;using psibase::MethodNumber;
   const std::vector<char> bytes{0,1,static_cast<char>(0xff)};
   if(argc>1)
   {
      const psibase::Action action{AccountNumber{1},AccountNumber{2},MethodNumber{3},bytes};
#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
      const auto json=psio::encode(psio::json{},action);
#else
      const auto json=psio::convert_to_json(action);
#endif
      std::puts(json.c_str());return 0;
   }
   if(!check("Action-empty",psibase::Action{AccountNumber{1},AccountNumber{2},MethodNumber{3},{}}) ||
      !check("Action-bytes",psibase::Action{AccountNumber{1},AccountNumber{2},MethodNumber{3},bytes}) ||
      !check("Claim-empty",psibase::Claim{AccountNumber{2},{}}) ||
      !check("Claim-bytes",psibase::Claim{AccountNumber{2},bytes}) ||
      !check("ClaimKey-bytes",psibase::ClaimKey{AccountNumber{2},bytes}))return 1;
}
