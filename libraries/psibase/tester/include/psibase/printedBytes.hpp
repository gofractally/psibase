#pragma once

// How a test prints bytes.
//
// Catch2 prints a range of char one element at a time, and a char of 0x80
// and above as the byte itself. Its console reporter (3.8.1,
// catch_textflow.cpp) takes a byte 0xff in a text for a mark of its own and
// then reads before the beginning of the text: a comparison of bytes that
// fails (or any, with -s) ended in "unexpected exception", in
// std::length_error or in a signal, instead of showing the two values. So
// bytes are printed here as how many they are and in hex, cut when they
// are many.
//
// Every source of a test program that prints such a value has to see these
// declarations: <psibase/tester.hpp> includes this file, and so does the
// header of the node's own tests (libraries/net/test/test_util.hpp).

#include <catch2/catch_tostring.hpp>

#include <algorithm>
#include <cstddef>
#include <cstdlib>
#include <iterator>
#include <optional>
#include <span>
#include <string>
#include <vector>

namespace printed_bytes
{
   // How many bytes of a value are shown: all of a value of up to 4096
   // bytes (a block, a message, a row), and the first 128 of a longer one
   // (a file: megabytes of hex say nothing). PSIBASE_TEST_BYTES_SHOWN in
   // the environment gives one number for every value; 0 is all of it.
   inline std::size_t shown(std::size_t size)
   {
      static const std::optional<std::size_t> given = []() -> std::optional<std::size_t>
      {
         if (const char* text = std::getenv("PSIBASE_TEST_BYTES_SHOWN"))
            return std::strtoull(text, nullptr, 10);
         return std::nullopt;
      }();
      if (given)
         return *given == 0 ? size : std::min(size, *given);
      return size <= 4096 ? size : 128;
   }

   template <typename R>
   std::span<const unsigned char> of(const R& bytes)
   {
      static_assert(sizeof(*std::data(bytes)) == 1);
      return {reinterpret_cast<const unsigned char*>(std::data(bytes)), std::size(bytes)};
   }

   // (in groups of four bytes: a reporter breaks a line between them)
   inline void hex(std::string& out, std::span<const unsigned char> bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      for (std::size_t i = 0; i < bytes.size(); ++i)
      {
         if (i != 0 && i % 4 == 0)
            out += ' ';
         out += digits[bytes[i] >> 4];
         out += digits[bytes[i] & 15];
      }
   }

   inline std::string count(std::size_t size)
   {
      return std::to_string(size) + (size == 1 ? " byte" : " bytes");
   }

   inline std::string print(std::span<const unsigned char> bytes)
   {
      const auto length = shown(bytes.size());
      auto       result = count(bytes.size());
      if (length != 0)
      {
         result += ": ";
         hex(result, bytes.first(length));
      }
      if (length != bytes.size())
         result += " ... (the first " + std::to_string(length) + ")";
      return result;
   }

   template <typename T>
   struct Printer
   {
      static std::string convert(const T& bytes) { return print(of(bytes)); }
   };
}  // namespace printed_bytes

template <>
struct Catch::StringMaker<std::vector<char>> : printed_bytes::Printer<std::vector<char>>
{
};
template <>
struct Catch::StringMaker<std::vector<unsigned char>>
    : printed_bytes::Printer<std::vector<unsigned char>>
{
};
template <>
struct Catch::StringMaker<std::vector<signed char>>
    : printed_bytes::Printer<std::vector<signed char>>
{
};
template <>
struct Catch::StringMaker<std::span<const char>> : printed_bytes::Printer<std::span<const char>>
{
};
template <>
struct Catch::StringMaker<std::span<char>> : printed_bytes::Printer<std::span<char>>
{
};
template <>
struct Catch::StringMaker<std::span<const unsigned char>>
    : printed_bytes::Printer<std::span<const unsigned char>>
{
};
template <>
struct Catch::StringMaker<std::span<unsigned char>>
    : printed_bytes::Printer<std::span<unsigned char>>
{
};
