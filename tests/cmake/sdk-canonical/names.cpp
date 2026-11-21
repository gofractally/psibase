#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
#include <psio/frac.hpp>
#include <psio/json.hpp>
#include <psio/key.hpp>
#else
#include <psio/fracpack.hpp>
#include <psio/to_key.hpp>
#endif
#include <array>
#include <cstdio>
#include <string>

template<class Bytes> void hex(const Bytes& bytes)
{
   for (unsigned char c : bytes) std::printf("%02x",c);
}
template<class Name> bool check(const char* kind, std::string_view input)
{
   const Name value{input};
#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
   const auto wire=psio::encode(psio::frac32{},value);
   const auto key=psio::encode(psio::key{},value);
   const auto json=psio::encode(psio::json{},value);
   if (!psio::validate<Name>(psio::frac32{},wire).ok()) return false;
   if (psio::decode<Name>(psio::frac32{},wire).value!=value.value) return false;
   for(std::size_t n=0;n<wire.size();++n)
      if(psio::validate<Name>(psio::frac32{},std::span<const char>(wire).first(n)).ok()) return false;
   // Trusted output from this codec. JSON's current validate<T> checks syntax,
   // not the target's expected JSON type; untrusted typed ingress is gated.
   if (psio::decode<Name>(psio::json{},std::span<const char>(json)).value!=value.value) return false;
#else
   const auto wire=psio::convert_to_frac(value);
   const auto key=psio::convert_to_key(value);
   const auto json=psio::convert_to_json(value);
   if(psio::convert_from_json<Name>(json).value!=value.value) return false;
#endif
   if(wire.size()!=8 || key.size()!=8) return false;
   std::printf("%s|%.*s|%llu|",kind,static_cast<int>(input.size()),input.data(),static_cast<unsigned long long>(value.value));
   hex(wire);std::putchar('|');hex(key);std::printf("|%s\n",json.c_str());
   return true;
}
int main()
{
   for(std::string_view name : {"","a","alice","Alice","alice+1","alice+255","alice+256","a-b","a--b","zzzzzzzzzz","invalid!"})
      if(!check<psibase::AccountNumber>("account",name))return 1;
   for(std::string_view name : {"","a","nop","withId","with_id","transfer","serveSys","longmethodnamethatcannotcompress","#abcdefghijklmnop"})
      if(!check<psibase::MethodNumber>("method",name))return 2;
}
