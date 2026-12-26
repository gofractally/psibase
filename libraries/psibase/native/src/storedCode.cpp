// The one reading of stored code, in the native library
// (doc/consensus/claims.md, section 5): the functions of
// psibase/storedCode.hpp that are for native programs only, over the C
// interface of the Rust crate psibase_code (rust/psibase_code_c). Nothing
// here decides what a stream is.
#include <psibase/storedCode.hpp>

#include <psibase/Failure.hpp>
#include <psibase/check.hpp>

#include <psibase_code.h>

#include <string>

namespace psibase
{
   namespace
   {
      // The text both nodes refuse code with (the library's, never freed)
      std::string_view textOf(std::int32_t why)
      {
         if (const char* text = psibase_code_text(why))
            return text;
         // PSIBASE_CODE_FAULT, never expected: a fault of the library is
         // the node's and not the code's, so it is not told as a refusal
         // of the code (the other node program has no such outcome).
         fail(Cause::node, "the reading of stored code failed");
      }
   }  // namespace

   std::vector<std::uint8_t> storedCodeModule(std::span<const std::uint8_t> code,
                                              std::uint32_t                 inflatedSize)
   {
      std::uint8_t* module = nullptr;
      const auto    why =
          psibase_code_stored_module(code.data(), code.size(), inflatedSize, &module);
      if (why != PSIBASE_CODE_OK)
         fail(Cause::code, textOf(why));
      std::vector<std::uint8_t> result(module, module + inflatedSize);
      psibase_code_free(module, inflatedSize);
      return result;
   }

   std::int64_t codeInflatedSize(std::span<const std::uint8_t> code, std::string_view& why)
   {
      std::uint64_t size   = 0;
      const auto    answer = psibase_code_inflated_size(code.data(), code.size(),
                                                        psibase_code_max_inflated(), &size);
      if (answer == PSIBASE_CODE_OK)
         return static_cast<std::int64_t>(size);
      why = textOf(answer);
      return -1;
   }

   std::uint32_t inflatedSizeOfHeaderCode(std::span<const std::uint8_t> code)
   {
      std::string_view why;
      const auto       size = codeInflatedSize(code, why);
      if (size < 0)
         check(false, "Wrong code: " + std::string{why});
      return static_cast<std::uint32_t>(size);
   }

   std::optional<std::uint32_t> inflatedSizeOfHeaderCodeOrNone(
       std::span<const std::uint8_t> code)
   {
      std::string_view why;
      const auto       size = codeInflatedSize(code, why);
      if (size < 0)
         return std::nullopt;
      return static_cast<std::uint32_t>(size);
   }

   StatedCode compressCode(std::span<const char> module, bool quick)
   {
      check(module.size() <= maxInflatedCode,
            "the code states a size above the limit for a module");
      std::uint8_t* code = nullptr;
      std::size_t   size = 0;
      const auto    why =
          psibase_code_compress(reinterpret_cast<const std::uint8_t*>(module.data()),
                                module.size(), quick ? 1 : 0, &code, &size);
      if (why != PSIBASE_CODE_OK)
         check(false, std::string{textOf(why)});
      StatedCode result{static_cast<std::uint32_t>(module.size()),
                        std::vector<char>(reinterpret_cast<const char*>(code),
                                          reinterpret_cast<const char*>(code) + size)};
      psibase_code_free(code, size);
      return result;
   }
}  // namespace psibase
