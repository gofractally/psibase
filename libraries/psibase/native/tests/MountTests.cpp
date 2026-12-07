#include <psibase/Mount.hpp>

#include <unistd.h>
#include <filesystem>
#include <fstream>
#include "TempDirectory.hpp"

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>
#include <sys/stat.h>
#include <iostream>
#include <limits>
#include <optional>
#include <sstream>

using namespace psibase;

std::string readFile(const Mount::Fd& fd)
{
   char buf[1000];
   auto sz = ::read(fd.fd, buf, sizeof(buf));
   if (sz < 0)
      throw std::system_error(errno, std::generic_category());
   return std::string(buf, sz);
}

void writeFile(const std::filesystem::path& p, std::string_view value)
{
   std::filesystem::create_directories(p.parent_path());
   std::ofstream stream{p};
   stream << value;
}

TEST_CASE("Direct file")
{
   TempDirectory dir;
   writeFile(dir.path / "one", "1");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK(readFile(mount.open("/one")) == "1");
}

TEST_CASE("Nested file")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK(readFile(mount.open("/one/two")) == "2");
}

TEST_CASE("Non-root mount")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   Mount mount;
   mount.mount(dir.path.string(), "/three");
   CHECK(readFile(mount.open("/three/one/two")) == "2");
}

TEST_CASE("Directory symlink")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   std::filesystem::create_directory_symlink("one", dir.path / "three");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK(readFile(mount.open("/three/two")) == "2");
}

TEST_CASE("File symlink")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   std::filesystem::create_directory(dir.path / "three");
   std::filesystem::create_symlink("../one/two", dir.path / "three" / "four");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK(readFile(mount.open("/three/four")) == "2");
}

TEST_CASE("Absolute symlink")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   std::filesystem::create_directory_symlink(dir.path, dir.path / "three");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK(readFile(mount.open("/three/three/three/three/one/two")) == "2");
}

TEST_CASE("Absolute symlink OOB")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   std::filesystem::create_directory_symlink(dir.path, dir.path / "one" / "three");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/one");
   CHECK_THROWS_AS(mount.open("/one/three/one/two"), std::system_error);
}

TEST_CASE("Relative symlink OOB")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   std::filesystem::create_directory_symlink("../one", dir.path / "one" / "three");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/one");
   CHECK_THROWS_AS(mount.open("/one/three/two"), std::system_error);
}

TEST_CASE("Relative symlink ..")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   std::filesystem::create_directory_symlink("../one", dir.path / "one" / "three");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK(readFile(mount.open("/one/three/two")) == "2");
}

TEST_CASE("Multiple mounts")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   writeFile(dir.path / "three" / "four", "4");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/one");
   mount.mount((dir.path / "three").string(), "/three");
   CHECK(readFile(mount.open("/one/two")) == "2");
   CHECK(readFile(mount.open("/three/four")) == "4");
}

TEST_CASE("Nested mount")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   writeFile(dir.path / "three" / "four", "4");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/");
   mount.mount((dir.path / "three").string(), "/three");
   CHECK(readFile(mount.open("/two")) == "2");
   CHECK(readFile(mount.open("/three/four")) == "4");
}

TEST_CASE("Symlink loop")
{
   TempDirectory dir;
   std::filesystem::create_directory_symlink("loop", dir.path / "loop");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK_THROWS_AS(mount.open("/loop/one"), std::system_error);
}

TEST_CASE("Absolute symlink in nested mount")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   writeFile(dir.path / "three" / "four", "4");
   std::filesystem::create_directory_symlink(dir.path / "one", dir.path / "link");
   Mount mount;
   SECTION("root first")
   {
      mount.mount(dir.path.string(), "/root");
      mount.mount((dir.path / "one").string(), "/one");
      mount.mount((dir.path / "three").string(), "/one/three");
      CHECK(readFile(mount.open("/root/link/three/four")) == "4");
   }
   SECTION("nested first")
   {
      mount.mount((dir.path / "one").string(), "/one");
      mount.mount((dir.path / "three").string(), "/one/three");
      mount.mount(dir.path.string(), "/root");
      CHECK(readFile(mount.open("/root/link/three/four")) == "4");
   }
}

TEST_CASE("Nested mount with branch")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two" / "three" / "four", "4");
   writeFile(dir.path / "five" / "six", "6");
   Mount mount;
   SECTION("root first")
   {
      mount.mount((dir.path / "one").string(), "/");
      mount.mount((dir.path / "five").string(), "/two/three/five");
   }
   SECTION("nested first")
   {
      mount.mount((dir.path / "five").string(), "/two/three/five");
      mount.mount((dir.path / "one").string(), "/");
   }
   CHECK(readFile(mount.open("/two/three/four")) == "4");
   CHECK(readFile(mount.open("/two/three/five/six")) == "6");
}

TEST_CASE("symlink to sibling directory")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two" / "three", "3");
   writeFile(dir.path / "four" / "five", "5");
   std::filesystem::create_directory_symlink("two", dir.path / "one" / "link");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/");
   mount.mount((dir.path / "four").string(), "/two/four");
   CHECK(readFile(mount.open("/link/three")) == "3");
}

TEST_CASE("Symlink OOB above nested mount")
{
   TempDirectory dir;
   writeFile(dir.path / "oob" / "bad", "bad");
   std::filesystem::create_directories(dir.path / "outer" / "one");
   std::filesystem::create_directory_symlink(dir.path / "oob", dir.path / "outer" / "one" / "link");
   writeFile(dir.path / "inner" / "two", "2");
   Mount mount;
   mount.mount((dir.path / "outer").string(), "/");
   mount.mount((dir.path / "inner").string(), "/one/link/inner");
   CHECK_THROWS_AS(readFile(mount.open("/one/link/bad")), std::system_error);
}

TEST_CASE("bad nested mount point")
{
   TempDirectory dir;
   writeFile(dir.path / "outer" / "one", "1");
   writeFile(dir.path / "inner" / "two", "2");
   Mount mount;
   mount.mount((dir.path / "outer").string(), "/");
   mount.mount((dir.path / "inner").string(), "/one");
   CHECK_THROWS_AS(readFile(mount.open("/one/two")), std::system_error);
}

TEST_CASE("Absolute symlink before ..")
{
   TempDirectory dir;
   writeFile(dir.path / "outer" / "one" / "two", "2");
   writeFile(dir.path / "inner" / "three", "3");
   std::filesystem::create_directory_symlink(dir.path / "inner", dir.path / "outer" / "link");
   Mount mount;
   mount.mount((dir.path / "outer").string(), "/");
   mount.mount((dir.path / "inner").string(), "/one/inner");
   CHECK(readFile(mount.open("/link/../../one/two")) == "2");
}

TEST_CASE("Absolute symlink before .. without parent")
{
   TempDirectory dir;
   writeFile(dir.path / "outer" / "one" / "two", "2");
   writeFile(dir.path / "inner" / "three", "3");
   std::filesystem::create_directory_symlink(dir.path / "inner", dir.path / "outer" / "link");
   Mount mount;
   mount.mount((dir.path / "outer").string(), "/outer");
   mount.mount((dir.path / "inner").string(), "/one/inner");
   CHECK(readFile(mount.open("/outer/link/../../outer/one/two")) == "2");
}

TEST_CASE("Absolute symlink before .. with bad parent")
{
   TempDirectory dir;
   writeFile(dir.path / "outer" / "one" / "two", "2");
   writeFile(dir.path / "outer" / "one" / "inner", "bad");
   writeFile(dir.path / "inner" / "three", "3");
   std::filesystem::create_directory_symlink(dir.path / "inner", dir.path / "outer" / "link");
   Mount mount;
   mount.mount((dir.path / "outer").string(), "/");
   mount.mount((dir.path / "inner").string(), "/one/inner");
   CHECK_THROWS_AS(readFile(mount.open("/link/../../one/two")), std::system_error);
}

TEST_CASE(".. in mounted root")
{
   TempDirectory dir;
   writeFile(dir.path / "one", "1");
   Mount mount;
   mount.mount(dir.path.string(), "/");
   CHECK(readFile(mount.open("/../../one")) == "1");
}

TEST_CASE(".. in virtual root")
{
   TempDirectory dir;
   writeFile(dir.path / "one", "1");
   Mount mount;
   mount.mount(dir.path.string(), "/subdir");
   CHECK(readFile(mount.open("/subdir/../../../subdir/one")) == "1");
}

TEST_CASE("mount file")
{
   TempDirectory dir;
   writeFile(dir.path / "one", "1");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/one");
   CHECK(readFile(mount.open("/one")) == "1");
}

TEST_CASE("mount file nested")
{
   TempDirectory dir;
   writeFile(dir.path / "one", "1");
   writeFile(dir.path / "two" / "three", "3");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/one");
   mount.mount((dir.path / "two").string(), "/");
   CHECK(readFile(mount.open("/one")) == "1");
}

TEST_CASE("symlink prefix match")
{
   TempDirectory dir;
   writeFile(dir.path / "one" / "two", "2");
   writeFile(dir.path / "one" / "x" / "two", "2");
   std::filesystem::create_directory_symlink(dir.path / "onex", dir.path / "one" / "three");
   Mount mount;
   mount.mount((dir.path / "one").string(), "/");
   CHECK_THROWS_AS(readFile(mount.open("/three/two")), std::system_error);
}

// What NativeFunctions::readFile gives a service for `path`: the file, or
// nothing (-1). The same steps as the native function, which cannot be
// called without a node: open under the mounts, fstat, read st_size bytes.
static std::optional<std::string> nativeReadFile(Mount& mount, std::string_view path)
{
   try
   {
      auto        file = mount.open(path);
      struct stat stat;
      if (::fstat(file.fd, &stat) < 0)
         return {};
      if (stat.st_size >= std::numeric_limits<std::uint32_t>::max())
         return {};
      std::string result(static_cast<std::size_t>(stat.st_size), '\0');
      char*       pos       = result.data();
      std::size_t remaining = result.size();
      while (remaining)
      {
         auto count = ::read(file.fd, pos, remaining);
         if (count <= 0)
            return {};
         remaining -= count;
         pos += count;
      }
      return result;
   }
   catch (std::system_error&)
   {
      return {};
   }
}

// The list both nodes are tested against (mount-cases.json; the Rust node
// reads it in rust/node/psinode-native/tests/mount.rs). `cpp` is what this
// node returns, `rust` what the Rust node returns: where they differ the
// Rust node refuses, on purpose, and this test is the record of what the
// C++ node does: it reads through a symbolic link in the last place of a
// path to any file on the host, and lets a path say `..`.
TEST_CASE("shared mount cases")
{
   std::string text;
   {
      std::ifstream in(PSIBASE_MOUNT_CASES, std::ios::binary);
      REQUIRE(in);
      std::stringstream s;
      s << in.rdbuf();
      text = s.str();
   }
   rapidjson::Document doc;
   doc.Parse(text.data(), text.size());
   REQUIRE(!doc.HasParseError());
   const auto& cases = doc["cases"];
   REQUIRE(cases.Size() >= 77);
   auto str = [](const rapidjson::Value& v) { return std::string(v.GetString(), v.GetStringLength()); };
   std::size_t looser = 0;
   for (const auto& c : cases.GetArray())
   {
      INFO(str(c["name"]));
      TempDirectory dir;
      auto          withRoot = [&](std::string s)
      {
         for (auto pos = s.find("$ROOT"); pos != std::string::npos; pos = s.find("$ROOT"))
            s.replace(pos, 5, dir.path.string());
         return s;
      };
      for (const auto& f : c["files"].GetObject())
         writeFile(dir.path / str(f.name), str(f.value));
      if (c.HasMember("dirs"))
         for (const auto& d : c["dirs"].GetArray())
            std::filesystem::create_directories(dir.path / str(d));
      if (c.HasMember("links"))
         for (const auto& l : c["links"].GetArray())
         {
            auto at = dir.path / str(l["at"]);
            std::filesystem::create_directories(at.parent_path());
            std::filesystem::create_symlink(withRoot(str(l["to"])), at);
         }
      Mount mount;
      for (const auto& m : c["mounts"].GetArray())
      {
         auto host = str(m["host"]);
         mount.mount(host.empty() ? dir.path.string() : (dir.path / host).string(), str(m["at"]));
      }
      auto got = nativeReadFile(mount, withRoot(str(c["open"])));
      if (c["cpp"].IsNull())
      {
         CHECK(!got);
         // The Rust node is never the looser one.
         CHECK(c["rust"].IsNull());
      }
      else
      {
         REQUIRE(!!got);
         // A file of the host: there, whatever is in it
         if (str(c["cpp"]) != "host")
            CHECK(*got == str(c["cpp"]));
         if (c["rust"].IsNull())
            ++looser;
      }
   }
   // Where this node reads and the Rust node refuses
   CHECK(looser == 11);
}
