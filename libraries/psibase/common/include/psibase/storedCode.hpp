#pragma once

// Stored code (doc/consensus/claims.md, section 5).
//
// Code is stored as one complete Brotli stream (RFC 7932), and whoever
// gives it to the chain states what it inflates to. The node holds a code
// row to both when the row is written; nothing here decides what code is.
//
// C++ that forms code and may run as a wasm (a test chain's first block and
// package install, the node's admin service, a test) runs no compressor: it
// puts the module in a stream as it is, with codeNotCompressed. A wasm links
// no decoder and nothing of another language.

#include <psibase/check.hpp>

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <optional>
#include <span>
#include <string_view>
#include <vector>

namespace psibase
{
   /// The most a module may inflate to, on any chain (15 MiB)
   inline constexpr std::uint32_t maxInflatedCode = 15 * 1024 * 1024;

   /// A module as code WITHOUT compressing it: one Brotli stream whose
   /// meta-blocks hold the module's bytes as they are. The stream begins
   /// with the bit 0 (a window of 2^16). Each piece of at most 65,536 bytes
   /// has 3 bytes before it, least significant first: for the first piece
   /// `(length - 1) << 4 | 1 << 20`, for every later one
   /// `(length - 1) << 3 | 1 << 19`. One byte, 03, ends the stream. A
   /// module of no bytes is the one byte 06.
   ///
   /// It is code like any other. A compressor gives other bytes, and so
   /// another hash, of a module that compresses; a short module that it
   /// keeps as it is can come out as these very bytes (`compressCode`
   /// states the same window, 2^16, for a module of up to 65,520 bytes;
   /// seen at both settings for bytes that do not compress, at six sizes
   /// from 1 byte to that length).
   /// What it inflates to is the module's own length
   /// (`vectors/stored-code.json`, `notCompressed`; the twins are
   /// `code_not_compressed` of `rust/psibase_code` and of the Python
   /// test library).
   inline std::vector<char> codeNotCompressed(std::span<const char> module)
   {
      constexpr std::size_t most = std::size_t{1} << 16;
      if (module.empty())
         return {char{0x06}};
      std::vector<char> code;
      code.reserve(module.size() + 3 * ((module.size() + most - 1) / most) + 1);
      for (std::size_t at = 0; at < module.size(); at += most)
      {
         const auto          piece   = module.subspan(at, std::min(most, module.size() - at));
         const std::uint32_t lessOne = static_cast<std::uint32_t>(piece.size() - 1);
         // (the first meta-block comes after the stream's own first bit)
         const std::uint32_t head = at == 0 ? (lessOne << 4) | (std::uint32_t{1} << 20)
                                            : (lessOne << 3) | (std::uint32_t{1} << 19);
         code.push_back(static_cast<char>(head & 0xff));
         code.push_back(static_cast<char>((head >> 8) & 0xff));
         code.push_back(static_cast<char>((head >> 16) & 0xff));
         code.insert(code.end(), piece.begin(), piece.end());
      }
      code.push_back(char{0x03});
      return code;
   }
   inline std::vector<char> codeNotCompressed(std::span<const unsigned char> module)
   {
      return codeNotCompressed(
          std::span<const char>{reinterpret_cast<const char*>(module.data()), module.size()});
   }

   /// What an upload states: the code and the number of bytes it inflates to
   struct StatedCode
   {
      std::uint32_t     inflatedSize = 0;
      std::vector<char> code;
   };

   /// A module as an upload, not compressed: the stream of
   /// codeNotCompressed and the module's own length
   template <typename Module>
   StatedCode notCompressed(const Module& module)
   {
      check(std::size(module) <= maxInflatedCode,
            "the code states a size above the limit for a module");
      return {static_cast<std::uint32_t>(std::size(module)),
              codeNotCompressed(std::span{std::data(module), std::size(module)})};
   }

   /// The size the code of a block header inflates to. A header carries
   /// code as it is stored and states no size for it, so the size is read
   /// from the stream. Code that is not one stream of at most the limit
   /// fails with "Wrong code: " and the decoder's text.
   ///
   /// Defined in the native library, over the one decoder, and in the
   /// tester's library, where a tester program asks the tester for the
   /// size (the tester answers with the same decoder). A service has
   /// neither: it does not link this, and no service decides what code is.
   /// It is declared for every build because the header rules that call
   /// it (psibase/headerValidation.hpp) are templates every build reads.
   std::uint32_t inflatedSizeOfHeaderCode(std::span<const std::uint8_t> code);

   /// The same for a program that must not end where a header's code is
   /// not code (the light validator of the snapshot tools answers "no"
   /// for such a header): nothing where inflatedSizeOfHeaderCode fails.
   std::optional<std::uint32_t> inflatedSizeOfHeaderCodeOrNone(
       std::span<const std::uint8_t> code);

#ifndef __wasm__
   // FOR NATIVE PROGRAMS ONLY.

   /// The size `code` inflates to, where it is one complete Brotli stream
   /// that inflates to at most the limit for a module; otherwise -1, and
   /// `why` is the decoder's text for it. Nothing is kept of what is
   /// inflated.
   std::int64_t codeInflatedSize(std::span<const std::uint8_t> code, std::string_view& why);
   //
   // What code is, is what one decoder says: the
   // Rust crate psibase_code, which the Rust node runs and the native
   // library links behind its C interface (rust/psibase_code_c). No wasm
   // has these functions.

   /// THE NODE'S CHECK OF STORED CODE: the module `code` holds, where the
   /// stated size is within the limit (checked before anything is
   /// inflated) and `code` is one Brotli stream that inflates to exactly
   /// `inflatedSize` bytes. A refusal has the decoder's own text, the same
   /// in both nodes, and the cause `code`.
   std::vector<std::uint8_t> storedCodeModule(std::span<const std::uint8_t> code,
                                              std::uint32_t                 inflatedSize);

   /// A module as an upload, compressed. `quick`: made quickly, for a row
   /// that is made where it is used (a test's service, a node's own);
   /// otherwise the encoder's highest quality, for code that is published.
   /// As a rule the two give different bytes, so different hashes. That
   /// is no promise: bytes that neither can compress can come out the
   /// same from both (seen at eight sizes from 1 to 262,144 bytes; a test
   /// of `rust/psibase_code` holds it). Either way the stream states a
   /// window fitted to the module
   /// (doc/consensus/claims.md, section 5, "The window").
   StatedCode compressCode(std::span<const char> module, bool quick);
#endif
}  // namespace psibase
