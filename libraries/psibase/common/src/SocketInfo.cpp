#include <psibase/SocketInfo.hpp>

#include <algorithm>
#include <charconv>
#include <cstring>
#include <span>

using namespace psibase;

bool psibase::isLoopback(const IPV4Address& addr)
{
   return addr.bytes[0] == 127;
}

bool psibase::isLoopback(const IPV6Address& addr)
{
   constexpr std::uint8_t loopbackAddr[16] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
   return std::ranges::equal(addr.bytes, loopbackAddr);
}

bool psibase::isLoopback(const IPAddress& addr)
{
   return std::visit([](const auto& addr) { return isLoopback(addr); }, addr);
}

std::string psibase::to_string(const IPV4Address& addr)
{
   std::string result;
   result += std::to_string(addr.bytes[0]);
   result += '.';
   result += std::to_string(addr.bytes[1]);
   result += '.';
   result += std::to_string(addr.bytes[2]);
   result += '.';
   result += std::to_string(addr.bytes[3]);
   return result;
}

std::string psibase::to_string(const IPV6Address& addr)
{
   std::string result;
   // IPV4 mapped addresses
   constexpr std::uint8_t mappedIPV4Prefix[12] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff};
   if (std::ranges::equal(std::span{addr.bytes}.subspan(0, 12), mappedIPV4Prefix))
   {
      result += "::ffff:";
      result += std::to_string(addr.bytes[12]);
      result += '.';
      result += std::to_string(addr.bytes[13]);
      result += '.';
      result += std::to_string(addr.bytes[14]);
      result += '.';
      result += std::to_string(addr.bytes[15]);
   }
   else
   {
      // Find the longest group of zeroes
      std::size_t bestRun = 0;
      std::size_t bestLen = 0;
      for (std::size_t i = 0; i < 16;)
      {
         if (addr.bytes[i] == 0 && addr.bytes[i + 1] == 0)
         {
            int runStart = i;
            do
            {
               i += 2;
            } while (i < 16 && addr.bytes[i] == 0 && addr.bytes[i + 1] == 0);
            if (i - runStart > bestLen)
            {
               bestRun = runStart;
               bestLen = i - runStart;
            }
         }
         else
         {
            i += 2;
         }
      }
      // 8 groups of 4 hex digits
      bool first = true;
      for (std::size_t i = 0; i < 16;)
      {
         if (bestLen > 2 && i == bestRun)
         {
            result += "::";
            i += bestLen;
            first = true;
         }
         else
         {
            // lowercase is recommended
            constexpr const char* hex = "0123456789abcdef";
            if (first)
               first = false;
            else
               result += ':';
            if (addr.bytes[i] & 0xF0)
               result += hex[addr.bytes[i] >> 4];
            if (addr.bytes[i])
               result += hex[addr.bytes[i] & 0x0F];
            if (addr.bytes[i] || addr.bytes[i + 1] & 0xF0)
               result += hex[addr.bytes[i + 1] >> 4];
            result += hex[addr.bytes[i + 1] & 0x0F];
            i += 2;
         }
      }
   }
   if (addr.zone != 0)
   {
      result += '%';
      result += std::to_string(addr.zone);
   }

   return result;
}

std::string psibase::to_string(const IPAddress& addr)
{
   return std::visit([](const auto& addr) { return to_string(addr); }, addr);
}

namespace
{
   bool parseIPV4AddressImpl(const char*& iter, const char* end, std::span<std::uint8_t, 4> result)
   {
      bool first = true;
      for (auto& v : result)
      {
         if (first)
            first = false;
         else if (iter == end || *iter++ != '.')
            return false;

         auto res = std::from_chars(iter, end, v);
         if (res.ec != std::errc{})
            return false;
         iter = res.ptr;
      }
      return true;
   }

   std::optional<IPV6Address> parseIPV6AddressImpl(const char*& iter, const char* end)
   {
      IPV6Address result;
      result.zone           = 0;
      std::size_t elidedPos = 16;
      std::size_t i         = 0;
      while (iter != end)
      {
         if (i != 0)
         {
            if (*iter == ']' || *iter == '%')
               break;
            else if (*iter++ != ':')
               return {};
         }
         // Handle '::'. If this isn't at the beginning, we've already
         // consumed one ':'.
         if (iter != end && *iter == ':')
         {
            // Only one '::', and it stands for at least one group
            if (elidedPos < 16 || i >= 16)
               return {};
            elidedPos = i;
            ++iter;
            if (i == 0)
            {
               if (iter == end || *iter++ != ':')
                  return {};
            }
            // The address may end with '::' ("::", "1::", "fe80::%3")
            if (iter == end || *iter == ']' || *iter == '%')
               break;
         }
         if (i >= 16)
            return {};
         std::uint16_t v;
         auto          res = std::from_chars(iter, end, v, 16);
         if (res.ec != std::errc{})
            return {};
         // Handle mapped IPV4 addresses. The previous from_chars
         // produces a nonsense result since it's parsing a decimal
         // number as hex, but in this case, we only care about the
         // end ptr, which is correct.
         if (res.ptr != end && *res.ptr == '.')
         {
            if (i > 12 || i < 12 && elidedPos >= 16)
               return {};
            if (!parseIPV4AddressImpl(iter, end, std::span<std::uint8_t, 4>{&result.bytes[i], 4}))
               return {};
            i += 4;

            // The IPv4 part is the end of the address
            if (iter != end && *iter != ']' && *iter != '%')
               return {};
            break;
         }
         iter              = res.ptr;
         result.bytes[i++] = v >> 8;
         result.bytes[i++] = v & 0xFF;
      }

      // Check that we actually filled the whole address
      if (elidedPos > i)
         return {};
      // move digits after :: to the end
      auto elidedEnd = std::copy_backward(result.bytes.begin() + elidedPos,
                                          result.bytes.begin() + i, result.bytes.begin() + 16);
      std::fill(result.bytes.begin() + elidedPos, elidedEnd, 0);

      // zone id
      if (iter != end && *iter == '%')
      {
         ++iter;
         auto res = std::from_chars(iter, end, result.zone);
         if (res.ec != std::errc{})
            return {};
         iter = res.ptr;
      }
      return result;
   }

   std::uint8_t addressBits(const IPV4Address&)
   {
      return 32;
   }
   std::uint8_t addressBits(const IPV6Address&)
   {
      return 128;
   }
   std::uint8_t addressBits(const IPAddress& addr)
   {
      return std::visit([](const auto& addr) { return addressBits(addr); }, addr);
   }

}  // namespace

std::optional<IPV4Address> psibase::parseIPV4Address(std::string_view s)
{
   IPV4Address result;
   const char* iter = s.data();
   const char* end  = s.data() + s.size();
   if (!parseIPV4AddressImpl(iter, end, result.bytes))
      return {};
   if (iter != end)
      return {};
   return result;
}

std::optional<IPV6Address> psibase::parseIPV6Address(std::string_view s)
{
   const char* iter   = s.data();
   const char* end    = s.data() + s.size();
   auto        result = parseIPV6AddressImpl(iter, end);
   if (iter != end)
      result = std::nullopt;
   return result;
}

std::optional<IPAddress> psibase::parseIPAddress(std::string_view s)
{
   if (auto result = parseIPV4Address(s))
      return std::move(*result);
   else if (auto result = parseIPV6Address(s))
      return std::move(*result);
   else
      return {};
}

bool psibase::isLoopback(const IPV4Endpoint& endpoint)
{
   return isLoopback(endpoint.address);
}

bool psibase::isLoopback(const IPV6Endpoint& endpoint)
{
   return isLoopback(endpoint.address);
}

bool psibase::isLoopback(const LocalEndpoint&)
{
   return true;
}

bool psibase::isLoopback(const SocketEndpoint& addr)
{
   return std::visit([](const auto& addr) { return isLoopback(addr); }, addr);
}

std::string psibase::to_string(const IPV4Endpoint& endpoint)
{
   std::string result = to_string(endpoint.address);
   result.push_back(':');
   result += std::to_string(endpoint.port);
   return result;
}

std::string psibase::to_string(const IPV6Endpoint& endpoint)
{
   std::string result;
   result += '[';
   result += to_string(endpoint.address);
   result += "]:";
   result += std::to_string(endpoint.port);
   return result;
}

std::string psibase::to_string(const LocalEndpoint& endpoint)
{
   if (endpoint.path.empty() || endpoint.path.contains('/'))
      return endpoint.path;
   else
      // make sure that the path cannot be interpreted as an IP address
      return "./" + endpoint.path;
}

std::string psibase::to_string(const SocketEndpoint& endpoint)
{
   return std::visit([](const auto& endpoint) { return to_string(endpoint); }, endpoint);
}

std::optional<IPV4Endpoint> psibase::parseIPV4Endpoint(std::string_view s)
{
   IPV4Endpoint result;
   const char*  iter = s.data();
   const char*  end  = s.data() + s.size();
   if (!parseIPV4AddressImpl(iter, end, result.address.bytes))
      return {};
   if (iter == end || *iter++ != ':')
      return {};
   auto res = std::from_chars(iter, end, result.port);
   if (res.ptr != end || res.ec != std::errc{})
      return {};
   return result;
}

std::optional<IPV6Endpoint> psibase::parseIPV6Endpoint(std::string_view s)
{
   IPV6Endpoint result;
   const char*  iter = s.data();
   const char*  end  = s.data() + s.size();
   if (iter == end || *iter++ != '[')
      return {};
   if (auto addr = parseIPV6AddressImpl(iter, end))
      result.address = *addr;
   else
      return {};
   if (iter == end || *iter++ != ']')
      return {};
   if (iter == end || *iter++ != ':')
      return {};
   auto res = std::from_chars(iter, end, result.port);
   if (res.ptr != end || res.ec != std::errc{})
      return {};
   return result;
}

std::optional<SocketEndpoint> psibase::parseSocketEndpoint(std::string_view s)
{
   if (auto result = psibase::parseIPV4Endpoint(s))
      return std::move(*result);
   else if (auto result = psibase::parseIPV6Endpoint(s))
      return std::move(*result);
   else
      return LocalEndpoint{std::string(s)};
}

bool psibase::IPAddressPrefix::contains(const IPV4Address& addr) const
{
   if (auto v4 = std::get_if<IPV4Address>(&address))
   {
      auto prefixBytes = (prefixLen / 8);
      auto prefixBits  = (prefixLen % 8);
      if (std::memcmp(v4->bytes.data(), addr.bytes.data(), prefixBytes) != 0)
      {
         return false;
      }
      if (prefixBits != 0)
      {
         auto mask = 0xff00 >> prefixBits;
         // Both are masked: a prefix may be written with any address
         // inside it (10.1.2.3/12 is 10.0.0.0/12).
         if ((addr.bytes[prefixBytes] & mask) != (v4->bytes[prefixBytes] & mask))
            return false;
      }
      return true;
   }
   return false;
}

bool psibase::IPAddressPrefix::contains(const IPV6Address& addr) const
{
   if (auto v6 = std::get_if<IPV6Address>(&address))
   {
      auto prefixBytes = prefixLen / 8;
      auto prefixBits  = prefixLen % 8;
      if (std::memcmp(v6->bytes.data(), addr.bytes.data(), prefixBytes) != 0)
      {
         return false;
      }
      if (prefixBits != 0)
      {
         auto mask = 0xff00 >> prefixBits;
         if ((addr.bytes[prefixBytes] & mask) != (v6->bytes[prefixBytes] & mask))
            return false;
      }
      if (v6->zone != 0 && v6->zone != addr.zone)
         return false;
      return true;
   }
   return false;
}

bool psibase::IPAddressPrefix::contains(const IPAddress& addr) const
{
   return std::visit([this](const auto& addr) { return contains(addr); }, addr);
}

bool psibase::IPAddressPrefix::contains(const IPV4Endpoint& endpoint) const
{
   return contains(endpoint.address);
}

bool psibase::IPAddressPrefix::contains(const IPV6Endpoint& endpoint) const
{
   return contains(endpoint.address);
}

bool psibase::IPAddressPrefix::contains(const LocalEndpoint& endpoint) const
{
   return false;
}

bool psibase::IPAddressPrefix::contains(const SocketEndpoint& endpoint) const
{
   return std::visit([this](const auto& endpoint) { return contains(endpoint); }, endpoint);
}

std::optional<IPAddressPrefix> psibase::parseIPAddressPrefix(std::string_view s)
{
   auto pos = s.find('/');
   if (pos == std::string_view::npos)
   {
      if (auto addr = parseIPAddress(s))
      {
         std::uint8_t prefixLen = addressBits(*addr);
         return IPAddressPrefix{std::move(*addr), prefixLen};
      }
   }
   else
   {
      if (auto addr = parseIPAddress(s.substr(0, pos)))
      {
         const char*  iter = s.data() + pos + 1;
         const char*  end  = s.data() + s.size();
         std::uint8_t prefixLen;
         auto         res = std::from_chars(iter, end, prefixLen);
         if (res.ptr != end || res.ec != std::errc{})
            return {};
         if (prefixLen > addressBits(*addr))
            return {};
         return IPAddressPrefix{std::move(*addr), prefixLen};
      }
   }
   return {};
}
