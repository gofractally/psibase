#pragma once

#include <unistd.h>
#include <cerrno>
#include <cstdlib>
#include <filesystem>
#include <string>
#include <system_error>

// A new, empty folder of the test's own in the temporary folder ($TMPDIR),
// removed with the object. The folder is made (mkdtemp), not a name that was
// found free and then created, and the name comes from neither the test nor
// the process: nothing has to be removed first, and nothing of another run
// can be taken for this one's.
struct TempDirectory
{
   TempDirectory()
   {
      // Canonical, so absolute links written by tests name the same path a
      // mount resolves to (the system temporary directory is itself a
      // symbolic link on macOS).
      auto pattern = (std::filesystem::canonical(std::filesystem::temp_directory_path()) /
                      "psibase-test-XXXXXX")
                         .string();
      if (!::mkdtemp(pattern.data()))
         throw std::system_error(errno, std::generic_category(), "mkdtemp " + pattern);
      path = pattern;
   }
   ~TempDirectory()
   {
      std::error_code ec;
      std::filesystem::remove_all(path, ec);
   }
   std::filesystem::path path;
};
