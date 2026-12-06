#include <psibase/ConfigFile.hpp>

#include <catch2/catch_test_macros.hpp>

#include <sstream>

using psibase::ConfigFile;
using psibase::ConfigFileOptions;

namespace
{
   // The lines of a config file that the host configuration document owns
   // (programs/psinode/main.cpp, PsinodeConfig::isDocumentKey, without the
   // service options).
   bool isDocumentKey(std::string_view key)
   {
      return key == "producer" || key == "listen" || key == "service-threads" ||
             key == "http-timeout" || key.starts_with("logger.");
   }

   const char original[] =
       "# my node\n"
       "producer = prod\n"
       "listen   = 8080\n"
       "# usage: an hour is too long here\n"
       "usage-window = 1800\n"
       "ui-events = off\n"
       "no-such-option = kept # with its comment\n"
       "mount = /a\n"
       "mount = /b\n"
       "service-threads = 4\n"
       "\n"
       "[logger.stderr]\n"
       "type   = console\n"
       "filter = Severity >= info\n"
       "\n"
       "[other]\n"
       "x = 1\n";

   // What a change through x-admin does to the file: the document's
   // options are set, and then...
   std::string rewrite(bool keepOthers, bool producer = true)
   {
      ConfigFile         file{ConfigFileOptions{.allowUnregistered = true}};
      std::istringstream in{original};
      file.parse(in);
      if (producer)
         file.set("", "producer", "prod", "");
      file.set("", "listen", {"8080"}, [](std::string_view s) { return std::string(s); }, "");
      file.set("", "service-threads", "6", "");
      file.set("logger.stderr", "type", "console", "");
      file.set("logger.stderr", "filter", "Severity >= debug", "");
      file.keep("", "mount");
      if (keepOthers)
         file.keepIf([](std::string_view key) { return !isDocumentKey(key); });
      std::ostringstream out;
      file.write(out);
      return out.str();
   }
}  // namespace

// gofractally/psibase#2389: the fault. Without keepIf every line that was
// neither set nor kept by name is commented out: a change of one option
// through x-admin turned off usage-window, ui-events and whatever else the
// rewrite did not list, and a section nobody set was removed.
TEST_CASE("ConfigFile: a rewrite without keepIf comments out what it was not told about")
{
   CHECK(rewrite(false) ==
         "# my node\n"
         "producer = prod\n"
         "listen   = 8080\n"
         "# usage: an hour is too long here\n"
         "# usage-window = 1800\n"
         "# ui-events = off\n"
         "# no-such-option = kept # with its comment\n"
         "mount = /a\n"
         "mount = /b\n"
         "service-threads = 6\n"
         "\n"
         "[logger.stderr]\n"
         "type   = console\n"
         "filter = Severity >= debug\n");
}

// The fix: every line the caller does not own stays as it is, in its
// place, with its comment; a key nobody knows too.
TEST_CASE("ConfigFile: keepIf keeps every line the document does not own")
{
   CHECK(rewrite(true) ==
         "# my node\n"
         "producer = prod\n"
         "listen   = 8080\n"
         "# usage: an hour is too long here\n"
         "usage-window = 1800\n"
         "ui-events = off\n"
         "no-such-option = kept # with its comment\n"
         "mount = /a\n"
         "mount = /b\n"
         "service-threads = 6\n"
         "\n"
         "[logger.stderr]\n"
         "type   = console\n"
         "filter = Severity >= debug\n"
         "\n"
         "[other]\n"
         "x = 1\n");
}

// What the document owns and no longer has is still commented out.
TEST_CASE("ConfigFile: keepIf leaves what the document dropped to be commented out")
{
   auto text = rewrite(true, false);
   CHECK(text.find("\n# producer = prod\n") != std::string::npos);
   CHECK(text.find("\nusage-window = 1800\n") != std::string::npos);
}

// Twice is once: a line that was set or kept already is not written twice.
TEST_CASE("ConfigFile: keepIf after keep does not repeat a line")
{
   ConfigFile         file{ConfigFileOptions{.allowUnregistered = true}};
   std::istringstream in{"a = 1\nb = 2\nc = 3\nd = x\nd = y\n"};
   file.parse(in);
   file.set("", "a", "5", "");
   file.keep("", "b");
   file.keepIf([](std::string_view) { return true; });
   file.keepIf([](std::string_view) { return true; });
   std::ostringstream out;
   file.write(out);
   CHECK(out.str() == "a = 5\nb = 2\nc = 3\nd = x\nd = y\n");
}

// `has` is about enabled lines; a list with no value and no line writes
// nothing (it wrote its comment alone, once more at every rewrite: x-admin
// sends `peer: []`).
TEST_CASE("ConfigFile: has, and an empty list for a key the file does not have")
{
   ConfigFile         file{ConfigFileOptions{.allowUnregistered = true}};
   std::istringstream in{"a = 1\n# b = 2\n[service]\nc = 3\n"};
   file.parse(in);
   CHECK(file.has("", "a"));
   CHECK(!file.has("", "b"));
   CHECK(file.has("service", "c"));
   CHECK(!file.has("", "c"));
   auto same = [](std::string_view s) { return std::string(s); };
   file.set("", "peer", std::vector<std::string>{}, same, "Service defined option");
   file.set("logger.x", "y", std::vector<std::string>{}, same, "c");
   file.keepIf([](std::string_view) { return true; });
   std::ostringstream out;
   file.write(out);
   CHECK(out.str() == "a = 1\n# b = 2\n[service]\nc = 3\n");
}
