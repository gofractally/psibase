#include <services/user/Explorer.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <cstdlib>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include <fcntl.h>
#include <unistd.h>

using namespace psibase;
using namespace UserService;
using namespace SystemService;

namespace
{
   const std::string textsDir = EXPLORER_PLUGIN_TEXTS;

   bool writing()
   {
      const char* asked = std::getenv("PSIO_WRITE_FIXTURES");
      return asked && std::string_view{asked} == "1";
   }

   std::optional<std::string> readFile(const std::string& path)
   {
      int fd = ::open(path.c_str(), O_RDONLY);
      if (fd < 0)
         return std::nullopt;
      std::string out;
      char        buffer[4096];
      for (;;)
      {
         auto count = ::read(fd, buffer, sizeof(buffer));
         REQUIRE(count >= 0);
         if (count == 0)
            break;
         out.append(buffer, static_cast<std::size_t>(count));
      }
      ::close(fd);
      return out;
   }

   void writeFile(const std::string& path, std::string_view bytes)
   {
      int fd = ::open(path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0644);
      INFO("cannot write " << path);
      REQUIRE(fd >= 0);
      while (!bytes.empty())
      {
         auto count = ::write(fd, bytes.data(), bytes.size());
         REQUIRE(count > 0);
         bytes.remove_prefix(static_cast<std::size_t>(count));
      }
      ::close(fd);
   }

   bool isDigit(char c)
   {
      return c >= '0' && c <= '9';
   }

   bool isHex(std::string_view text)
   {
      if (text.empty() || text.size() % 2 != 0)
         return false;
      for (char c : text)
         if (!isDigit(c) && !(c >= 'A' && c <= 'F') && !(c >= 'a' && c <= 'f'))
            return false;
      return true;
   }

   bool isTime(std::string_view text)
   {
      return text.size() >= 20 && text[4] == '-' && text[7] == '-' && text[10] == 'T' &&
             text.back() == 'Z';
   }

   std::string form(std::string_view json)
   {
      std::string out;
      for (std::size_t i = 0; i < json.size();)
      {
         char c = json[i];
         if (c == '"')
         {
            auto end = i + 1;
            while (end < json.size() && json[end] != '"')
               end += json[end] == '\\' ? 2 : 1;
            REQUIRE(end < json.size());
            auto inside = json.substr(i + 1, end - i - 1);
            if (isHex(inside))
               out += "\"<hex>\"";
            else if (isTime(inside))
               out += "\"<time>\"";
            else
               out += std::string{json.substr(i, end + 1 - i)};
            i = end + 1;
         }
         else if (isDigit(c))
         {
            while (i < json.size() && isDigit(json[i]))
               ++i;
            out += '0';
         }
         else
         {
            out += c;
            ++i;
         }
      }
      return out;
   }

   void held(TestChain& t, const std::string& name, bool refused = false)
   {
      auto text = readFile(textsDir + "/" + name + ".graphql");
      INFO(name << ".graphql (the plugin's own tests write it with PSIO_WRITE_FIXTURES=1)");
      REQUIRE(text.has_value());
      auto        reply = t.post(Explorer::service, "/graphql", GraphQLBody{*text});
      std::string said(reply.body.begin(), reply.body.end());
      INFO(*text);
      INFO(said);
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK((said.find("\"errors\"") != std::string::npos) == refused);
      auto path = textsDir + "/" + name + ".json";
      if (writing())
      {
         writeFile(path, said);
         return;
      }
      auto file = readFile(path);
      INFO(path << " (PSIO_WRITE_FIXTURES=1 writes it)");
      REQUIRE(file.has_value());
      CHECK(form(said) == form(*file));
   }

   void written()
   {
      if (writing())
         FAIL_CHECK("wrote the answers under " << textsDir
                                               << ": run again without PSIO_WRITE_FIXTURES");
   }

   BlockTime headTime(TestChain& t)
   {
      return t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.time;
   }
}  // namespace

struct MerkleService
{
   static constexpr auto service = AccountNumber{"merkle"};
   std::uint32_t         emit(std::uint8_t      thread,
                              std::vector<char> key,
                              std::vector<char> value,
                              std::uint16_t     days);
};
PSIO_REFLECT(MerkleService, method(emit, thread, key, value, days))

TEST_CASE("the plugin's texts for pages of the block log and for one block are answered")
{
   DefaultTestChain t;
   for (int i = 0; i < 5; ++i)
      t.startBlock();
   t.finishBlock();

   for (auto name : {"blocks", "blocksAfter", "blocksUpTo", "blocksBelow", "blocksOldest", "block",
                     "blockAbsent"})
      held(t, name);
   held(t, "refused", true);
   written();
}

TEST_CASE("the plugin's text for the changes of consensus is answered")
{
   DefaultTestChain t;
   auto             dana  = t.addAccount("dana");
   auto             elena = t.addAccount("elena");
   auto             frank = t.addAccount("frank");
   auto             gary  = t.addAccount("gary");
   t.startBlock();
   t.setProducers({dana, elena, frank, gary}, true);
   t.startBlock();
   t.startBlock();
   t.startBlock();
   t.finishBlock();

   held(t, "consensusChanges");
   written();
}

TEST_CASE("the plugin's text for the blocks that came late is answered")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.finishBlock();
   auto start = headTime(t);
   for (int i : {1, 2, 3, 4, 5, 9, 10, 11, 12})
   {
      t.startBlock(start + Seconds{i});
      t.finishBlock();
   }

   held(t, "timeGaps");
   written();
}

TEST_CASE("the plugin's text for the blocks with merkle events is answered")
{
   auto packages = DefaultTestChain::defaultPackages();
   packages.push_back("Merkle");
   DefaultTestChain t{packages};
   auto             alice = t.addAccount("alice");
   t.finishBlock();
   t.setAutoBlockStart(false);
   t.startBlock();
   REQUIRE(t.from(alice)
               .to<MerkleService>()
               .emit(0, std::vector<char>{'k'}, std::vector<char>{'o', 'n', 'e'}, 1)
               .returnVal() == 0);
   t.finishBlock();
   t.startBlock();
   t.finishBlock();

   held(t, "merkleEventBlocks");
   written();
}
