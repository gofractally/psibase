// The vault of a C++ test node (psibase/TestVault.hpp) against the Rust
// node's vault: the vectors of rust/node/psinode-vault/src/tests.rs
// (`the_derivations_are_these`, `hkdf_is_rfc_5869`) and the replies and
// sentences of its `step`.

#include <psibase/TestVault.hpp>

#include <psibase/block.hpp>
#include <psibase/verifier.hpp>

#include <openssl/ecdsa.h>
#include <openssl/evp.h>
#include <openssl/x509.h>
#include <catch2/catch_test_macros.hpp>

#include <cstring>

using namespace psibase;
using test_vault::Bytes32;

namespace
{
   std::string hex(std::span<const char> in)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (char c : in)
      {
         out.push_back(digits[static_cast<unsigned char>(c) >> 4]);
         out.push_back(digits[static_cast<unsigned char>(c) & 15]);
      }
      return out;
   }
   std::string hex(std::span<const unsigned char> in)
   {
      return hex(std::span<const char>(reinterpret_cast<const char*>(in.data()), in.size()));
   }
   std::vector<unsigned char> unhex(std::string_view text)
   {
      std::vector<unsigned char> out;
      auto digit = [](char c) { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         out.push_back(static_cast<unsigned char>(digit(text[i]) * 16 + digit(text[i + 1])));
      return out;
   }
   std::span<const unsigned char> bytes(std::string_view s)
   {
      return {reinterpret_cast<const unsigned char*>(s.data()), s.size()};
   }
   Bytes32 filled(unsigned char value)
   {
      Bytes32 out;
      out.fill(value);
      return out;
   }
   std::string info(std::initializer_list<std::string_view> parts)
   {
      std::string out;
      bool        first = true;
      for (auto part : parts)
      {
         if (!first)
            out.push_back('\0');
         first = false;
         out += part;
      }
      return out;
   }

   // OpenSSL's own check of a signature (r, s) of a digest by the key of
   // a DER public key
   bool verifies(std::span<const char> spki,
                 std::span<const char> digest,
                 std::span<const char> signature)
   {
      if (signature.size() != 64)
         return false;
      const auto* p   = reinterpret_cast<const unsigned char*>(spki.data());
      EVP_PKEY*   key = d2i_PUBKEY(nullptr, &p, static_cast<long>(spki.size()));
      if (!key)
         return false;
      ECDSA_SIG* sig = ECDSA_SIG_new();
      ECDSA_SIG_set0(
          sig, BN_bin2bn(reinterpret_cast<const unsigned char*>(signature.data()), 32, nullptr),
          BN_bin2bn(reinterpret_cast<const unsigned char*>(signature.data()) + 32, 32, nullptr));
      unsigned char* der    = nullptr;
      int            length = i2d_ECDSA_SIG(sig, &der);
      EVP_PKEY_CTX*  ctx    = EVP_PKEY_CTX_new(key, nullptr);
      bool           ok     = ctx && EVP_PKEY_verify_init(ctx) == 1 &&
                EVP_PKEY_verify(ctx, der, static_cast<std::size_t>(length),
                                reinterpret_cast<const unsigned char*>(digest.data()),
                                digest.size()) == 1;
      EVP_PKEY_CTX_free(ctx);
      OPENSSL_free(der);
      ECDSA_SIG_free(sig);
      EVP_PKEY_free(key);
      return ok;
   }

   VaultRequest ask(std::string_view  method,
                    std::string_view  name    = "",
                    std::string_view  text    = "",
                    std::vector<char> data    = {},
                    std::vector<char> entropy = {})
   {
      VaultRequest r;
      r.method  = method;
      r.name    = name;
      r.text    = text;
      r.bytes   = std::move(data);
      r.entropy = std::move(entropy);
      return r;
   }
   std::vector<char> digestOf(char value)
   {
      return std::vector<char>(32, value);
   }
   std::string errorOf(const VaultReply& reply)
   {
      return reply.error.value_or("(no error)");
   }
}  // namespace

TEST_CASE("test vault: HKDF is RFC 5869")
{
   // Test case 1
   std::vector<unsigned char> ikm(22, 0x0b), salt, inf;
   for (unsigned char c = 0; c <= 0x0c; ++c)
      salt.push_back(c);
   for (unsigned char c = 0xf0; c <= 0xf9; ++c)
      inf.push_back(c);
   std::array<unsigned char, 42> okm;
   test_vault::hkdf(ikm, salt, inf, okm);
   CHECK(hex(okm) ==
         "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865");
   // Test case 3: no salt and no info
   test_vault::hkdf(ikm, {}, {}, okm);
   CHECK(hex(okm) ==
         "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8");
}

TEST_CASE("test vault: the derivations are the Rust vault's")
{
   // psinode-vault tests.rs, the_derivations_are_these
   const auto master = filled(0x22);
   // A key the vault makes, from the master key, its label and epoch
   auto key = test_vault::deriveKey(
       master, info({"psibase node vault key v1", "p256", "node.block-signing", "0"}));
   CHECK(hex(test_vault::spkiOf(key)) ==
         "3059301306072a8648ce3d020106082a8648ce3d03010703420004dbd4467178d02117a1df0554b9694977d2"
         "f0a8b7898395bdd7646933a9328889ba9f8a2eb17896223191b845123ba48347087ca7e70b6eb5691e57e566"
         "8b0bfd");
   auto next = test_vault::deriveKey(
       master, info({"psibase node vault key v1", "p256", "node.block-signing", "1"}));
   CHECK(test_vault::spkiOf(next) != test_vault::spkiOf(key));
   // Its signature of a digest: deterministic, low s
   const auto digest    = filled(0x33);
   auto       signature = test_vault::signDigest(key, digest);
   CHECK(hex(signature) ==
         "f522b77b5a2360ae67d28adc3842c71c03a73ffd04e59ccec77fbaa8ac16123a21efbd22e3d630a5d0a464fd"
         "7c292780f25b81db48431b1e1235077b27d539d0");
   CHECK(verifies(test_vault::spkiOf(key),
                  std::span<const char>(reinterpret_cast<const char*>(digest.data()), 32),
                  signature));
   // The check value of a master key, and a MAC key
   CHECK(hex(test_vault::hmac(master, bytes("psibase node vault check v1"))) ==
         "43031f6582cbe15f505de42de8af0074907a6d93c89750b9531cce0370ff2a43");
   Bytes32 macKey;
   test_vault::hkdf(master, {}, bytes(info({"psibase node vault mac v1", "x-files.nonce"})),
                    macKey);
   CHECK(hex(macKey) == "389295716cb05343a27b1aeeac90b5631a0e004213fe4ce817e34720c1b94c54");
   // An admin's sealing key, from its unlock secret (the point of the
   // Rust test's VECTOR_ADMIN_POINT is the end of the box's recipient; the
   // derivation is the same function)
   auto admin = test_vault::deriveKey(filled(0x11), "psibase node vault admin v1");
   CHECK(test_vault::spkiOf(admin).size() == 91);
}

TEST_CASE("test vault: signatures are RFC 6979's")
{
   // RFC 6979, A.2.5: P-256, SHA-256, message "sample"
   Bytes32 key;
   auto    x = unhex("c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721");
   std::memcpy(key.data(), x.data(), 32);
   auto digest = unhex("af2bdbe1aa9b6ec1e2ade1d694f41fc71a831d0268e9891562113d8a62add1bf");
   auto sig    = test_vault::signDigest(key, digest);
   CHECK(hex(std::span<const char>(sig.data(), 32)) ==
         "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716");
   // (the RFC's s is in the upper half: f7cb1c94...; here it is the order
   // less that)
   CHECK(hex(std::span<const char>(sig.data() + 32, 32)) ==
         "0834e36ad29a83bf2bc9385e491d6099c8fdf9d1ed67aa7ea5f51f93782857a9");
   // and message "test"
   digest = unhex("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08");
   sig    = test_vault::signDigest(key, digest);
   CHECK(hex(sig) ==
         "f1abb023518351cd71d881567b1ea663ed3efcf6c5132b354f28d3b0b7d38367"
         "019f4113742a2b14bd25926b49c649155f267e60d3814b4c0cc84250e46f0083");
   CHECK(hex(test_vault::spkiOf(key))
             .ends_with("60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6"
                        "7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299"));
   // Many keys and digests: each signature is one OpenSSL accepts, has s
   // in the lower half, and is the same when made again
   for (unsigned char i = 0; i < 40; ++i)
   {
      auto k = test_vault::deriveKey(filled(i), "a test");
      auto d = test_vault::hmac(filled(i), bytes("digest"));
      auto s = test_vault::signDigest(k, d);
      INFO(int(i));
      REQUIRE(verifies(test_vault::spkiOf(k),
                       std::span<const char>(reinterpret_cast<const char*>(d.data()), 32), s));
      CHECK(static_cast<unsigned char>(s[32]) < 0x80);
      CHECK(s == test_vault::signDigest(k, d));
   }
   // digests at the edges of the order
   for (auto d : {filled(0x00), filled(0xff)})
   {
      auto k = test_vault::deriveKey(filled(7), "a test");
      auto s = test_vault::signDigest(k, d);
      CHECK(verifies(test_vault::spkiOf(k),
                     std::span<const char>(reinterpret_cast<const char*>(d.data()), 32), s));
   }
}

TEST_CASE("test vault: a name in the vault")
{
   for (const char* label : {"x-admin.session", "node.block-signing", "a.b", "a.b.c", "a1.b-2",
                             "node.account.alice", "a.-", "a.b."})
   {
      INFO(label);
      CHECK(test_vault::validLabel(label));
   }
   for (const char* label : {"", "a", ".a", "a.", "A.b", "a.B", "a_b.c", "a.b c", "a.b/c", "a.é"})
   {
      INFO(label);
      CHECK(!test_vault::validLabel(label));
   }
   CHECK(test_vault::validLabel("a." + std::string(62, 'x')));
   CHECK(!test_vault::validLabel("a." + std::string(63, 'x')));
}

TEST_CASE("test vault: the secret is the Rust node's")
{
   CHECK(test_vault::insecureTestSecret.size() == 32);
   CHECK(test_vault::insecureTestSecret.substr(0, 30) == "psinode insecure test mode v1.");
   CHECK(test_vault::insecureTestSecret[30] == '\0');
   CHECK(test_vault::insecureTestSecret[31] == '\0');
}

TEST_CASE("test vault: a service's methods")
{
   TestVault vault;
   CHECK(vault.handle("x-files", false, ask("unlocked")).flag);
   CHECK(!vault.handle("x-files", false, ask("unlocked")).error);

   // spki makes the key at the first ask; sign signs with it
   auto spki = vault.handle("x-files", false, ask("spki", "k"));
   REQUIRE(!spki.error);
   CHECK(spki.bytes.size() == 91);
   CHECK(vault.handle("x-files", false, ask("spki", "k")).bytes == spki.bytes);
   CHECK(vault.handle("x-files", false, ask("spki", "k", "0")).bytes == spki.bytes);
   auto sig = vault.handle("x-files", false, ask("sign", "k", "", digestOf(0x33)));
   REQUIRE(!sig.error);
   CHECK(verifies(spki.bytes, digestOf(0x33), sig.bytes));
   // the key is the Rust derivation under this vault's master key
   Bytes32 master;
   test_vault::hkdf(bytes(test_vault::insecureTestSecret), {},
                    bytes("psibase C++ node development vault master v1"), master);
   CHECK(spki.bytes == test_vault::spkiOf(test_vault::deriveKey(
                           master, info({"psibase node vault key v1", "p256", "x-files.k", "0"}))));
   // another service's key of the same name is another key, and so is
   // another name
   CHECK(vault.handle("x-other", false, ask("spki", "k")).bytes != spki.bytes);
   CHECK(vault.handle("x-files", false, ask("spki", "k2")).bytes != spki.bytes);
   // two vaults of the same secret make the same keys; of another, others
   CHECK(TestVault().handle("x-files", false, ask("spki", "k")).bytes == spki.bytes);
   CHECK(TestVault(std::string_view{"another secret of 32 characters.", 32})
             .handle("x-files", false, ask("spki", "k"))
             .bytes != spki.bytes);

   CHECK(errorOf(vault.handle("x-files", false, ask("spki", "k", "1"))) ==
         "x-files.k has no epoch 1");
   CHECK(errorOf(vault.handle("x-files", false, ask("spki", "k", "x"))) == "not an epoch");
   CHECK(errorOf(vault.handle("x-files", false, ask("spki", "k", "4294967296"))) == "not an epoch");
   CHECK(errorOf(vault.handle("x-files", false, ask("sign", "k", "", std::vector<char>(31)))) ==
         "a digest is 32 bytes");
   CHECK(errorOf(vault.handle("x-files", false, ask("spki", "K"))) ==
         "x-files.K is not a name in the vault");
   CHECK(errorOf(vault.handle("x-files", false, ask("spki", ""))) ==
         "x-files. is not a name in the vault");

   auto epoch = vault.handle("x-files", false, ask("epoch", "k"));
   CHECK(epoch.text == "0");
   CHECK(!epoch.flag);

   // mac: HMAC-SHA256 under the label's key; nothing is stored for it
   auto mac = vault.handle("x-files", false, ask("mac", "nonce", "", {'a', 'b'}));
   REQUIRE(!mac.error);
   Bytes32 macKey;
   test_vault::hkdf(master, {}, bytes(info({"psibase node vault mac v1", "x-files.nonce"})),
                    macKey);
   CHECK(hex(mac.bytes) == hex(test_vault::hmac(macKey, bytes("ab"))));
   CHECK(errorOf(vault.handle("x-files", false, ask("mac", "N"))) ==
         "x-files.N is not a name in the vault");

   // secret: nothing until one is set
   auto none = vault.handle("x-files", false, ask("secret", "token"));
   CHECK(!none.error);
   CHECK(!none.flag);
   CHECK(none.bytes.empty());

   // what is not a service's to ask
   for (const char* method :
        {"state", "lock", "challenge", "unlock", "set-secret", "account-key", "sign-as-accounts",
         "grant-signature", "sign-granted", "prepare", "activate", "import", "export", "approve",
         "remove-admin", "nonsense"})
   {
      INFO(method);
      CHECK(errorOf(vault.handle("x-files", false, ask(method, "k"))) ==
            std::string(method) + " is not a method a service may ask of the vault");
   }
   CHECK(vault.handle("x-files", false, ask("unlocked")).flag);
   // the node's own names are no service's
   CHECK(errorOf(vault.handle("node", false, ask("spki", "block-signing"))) ==
         "node is the node's own name in the vault: a service does not ask under it");
   CHECK(!vault.handle("node", true, ask("spki", "block-signing")).error);
}

TEST_CASE("test vault: the state says development")
{
   TestVault vault;
   CHECK(vault.handle("x-admin", true, ask("state")).text ==
         "{\"state\":\"unlocked\",\"development\":true,\"admins\":[{\"credential\":\"646576\","
         "\"name\":\"development\",\"sealed\":true}],\"keys\":[],\"secrets\":[]}");
   auto spki = vault.handle("x-b", false, ask("spki", "k")).bytes;
   vault.handle("x-a", false, ask("epoch", "k"));
   REQUIRE(!vault.handle("x-admin", true, ask("set-secret", "x-a.token", "", {'v'})).error);
   auto state = vault.handle("x-admin", true, ask("state")).text;
   // keys in the order of their labels
   CHECK(state.find("\"keys\":[{\"label\":\"x-a.k\",\"curve\":\"p256\",\"epoch\":0,"
                    "\"prepared\":false,\"imported\":false,\"public\":\"3059") !=
         std::string::npos);
   CHECK(state.find("{\"label\":\"x-b.k\",\"curve\":\"p256\",\"epoch\":0,\"prepared\":false,"
                    "\"imported\":false,\"public\":\"" +
                    hex(spki) + "\"}],\"secrets\":[\"x-a.token\"]}") != std::string::npos);
   // a credential id that is no hex is told so, whatever the method
   auto bad       = ask("state");
   bad.passphrase = "xyz";
   CHECK(errorOf(vault.handle("x-admin", true, bad)) == "not a credential id");
}

TEST_CASE("test vault: secrets")
{
   TestVault vault;
   CHECK(errorOf(vault.handle("x-admin", true, ask("set-secret", "x-a.token"))) ==
         "a secret is 1 to 4096 bytes");
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("set-secret", "x-a.token", "", std::vector<char>(4097)))) ==
         "a secret is 1 to 4096 bytes");
   CHECK(errorOf(vault.handle("x-admin", true, ask("set-secret", "token", "", {'v'}))) ==
         "token is not a name in the vault");
   REQUIRE(!vault.handle("x-admin", true, ask("set-secret", "x-a.token", "", {'v', 'w'})).error);
   auto got = vault.handle("x-a", false, ask("secret", "token"));
   CHECK(got.flag);
   CHECK(got.bytes == std::vector<char>{'v', 'w'});
   // it is x-a's, nobody else's
   CHECK(!vault.handle("x-b", false, ask("secret", "token")).flag);
   REQUIRE(!vault.handle("x-admin", true, ask("remove-secret", "x-a.token")).error);
   CHECK(!vault.handle("x-a", false, ask("secret", "token")).flag);
   CHECK(errorOf(vault.handle("x-admin", true, ask("remove-secret", "x-a.token"))) ==
         "the vault has no secret x-a.token");
   // the tester's way
   const std::string v = "typed";
   CHECK(!vault.setSecretForDevelopment("x-a.typed", v));
   CHECK(vault.handle("x-a", false, ask("secret", "typed")).bytes ==
         std::vector<char>(v.begin(), v.end()));
   CHECK(!vault.setSecretForDevelopment("x-a.typed", {}));
   CHECK(!vault.handle("x-a", false, ask("secret", "typed")).flag);
   CHECK(vault.setSecretForDevelopment("Bad", v) == "Bad is not a name in the vault");
}

TEST_CASE("test vault: rotation")
{
   TestVault vault;
   CHECK(errorOf(vault.handle("x-admin", true, ask("prepare", "x-a.k"))) ==
         "the vault has no key x-a.k");
   auto first = vault.handle("x-a", false, ask("spki", "k")).bytes;
   CHECK(errorOf(vault.handle("x-admin", true, ask("activate", "x-a.k"))) ==
         "x-a.k has no prepared key");
   REQUIRE(!vault.handle("x-admin", true, ask("prepare", "x-a.k")).error);
   auto epoch = vault.handle("x-a", false, ask("epoch", "k"));
   CHECK(epoch.text == "0");
   CHECK(epoch.flag);
   // the next key can be read and signs when named; the first still signs
   auto second = vault.handle("x-a", false, ask("spki", "k", "1")).bytes;
   CHECK(second != first);
   CHECK(vault.handle("x-a", false, ask("spki", "k")).bytes == first);
   CHECK(verifies(second, digestOf(5),
                  vault.handle("x-a", false, ask("sign", "k", "1", digestOf(5))).bytes));
   CHECK(verifies(first, digestOf(5),
                  vault.handle("x-a", false, ask("sign", "k", "", digestOf(5))).bytes));
   CHECK(errorOf(vault.handle("x-a", false, ask("spki", "k", "2"))) == "x-a.k has no epoch 2");
   REQUIRE(!vault.handle("x-admin", true, ask("activate", "x-a.k")).error);
   epoch = vault.handle("x-a", false, ask("epoch", "k"));
   CHECK(epoch.text == "1");
   CHECK(!epoch.flag);
   CHECK(vault.handle("x-a", false, ask("spki", "k")).bytes == second);
   CHECK(errorOf(vault.handle("x-a", false, ask("spki", "k", "0"))) == "x-a.k has no epoch 0");
}

TEST_CASE("test vault: an account's key, and signing as accounts")
{
   TestVault vault;
   CHECK(errorOf(vault.handle("x-admin", true, ask("account-key", "x-a.k"))) ==
         "x-a.k is not an account's key: those are node.account.<name>");
   CHECK(errorOf(vault.handle("x-admin", true, ask("account-key", "node.account."))) ==
         "node.account. is not an account's key: those are node.account.<name>");
   auto alice = vault.handle("x-admin", true, ask("account-key", "node.account.alice")).bytes;
   auto bob   = vault.handle("x-admin", true, ask("account-key", "node.account.bob")).bytes;
   REQUIRE(alice.size() == 91);
   CHECK(alice != bob);
   const std::string both = "node.account.alice,node.account.bob";
   auto sigs = vault.handle("x-admin", true, ask("sign-as-accounts", both, "", digestOf(9)));
   REQUIRE(!sigs.error);
   REQUIRE(sigs.bytes.size() == 128);
   CHECK(verifies(alice, digestOf(9), std::span<const char>(sigs.bytes.data(), 64)));
   CHECK(verifies(bob, digestOf(9), std::span<const char>(sigs.bytes.data() + 64, 64)));
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-as-accounts", "node.account.carol", "", digestOf(9)))) ==
         "the vault has no key node.account.carol");
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-as-accounts", "node.block-signing", "", digestOf(9)))) ==
         "node.block-signing is not an account's key: those are node.account.<name>");
   CHECK(errorOf(vault.handle("x-admin", true, ask("sign-as-accounts", both, "", {'x'}))) ==
         "a digest is 32 bytes");
}

TEST_CASE("test vault: a grant is one signing")
{
   TestVault         vault;
   const std::string label   = "node.account.alice";
   auto              alice   = vault.handle("x-admin", true, ask("account-key", label)).bytes;
   const auto        binding = digestOf(7);
   const char*       none = "no admin granted this signature, or the grant was used or is too old";
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-granted", label, "boot", digestOf(1), binding))) == none);
   CHECK(errorOf(vault.handle("x-admin", true, ask("grant-signature", label, "Boot", binding))) ==
         "a grant's purpose is 1 to 64 lower-case letters, digits and -");
   CHECK(errorOf(vault.handle("x-admin", true, ask("grant-signature", label, "boot", {'x'}))) ==
         "a grant's binding is 32 bytes");
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("grant-signature", "node.account.zed", "boot", binding))) ==
         "the vault has no key node.account.zed");
   REQUIRE(!vault.handle("x-admin", true, ask("grant-signature", label, "boot", binding)).error);
   // another purpose, another binding, another list: not this grant
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-granted", label, "other", digestOf(1), binding))) == none);
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-granted", label, "boot", digestOf(1), digestOf(8)))) ==
         none);
   CHECK(
       errorOf(vault.handle("x-admin", true, ask("sign-granted", label, "boot", {'x'}, binding))) ==
       "a digest is 32 bytes");
   auto sig =
       vault.handle("x-admin", true, ask("sign-granted", label, "boot", digestOf(1), binding));
   REQUIRE(!sig.error);
   CHECK(verifies(alice, digestOf(1), sig.bytes));
   // used up
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-granted", label, "boot", digestOf(1), binding))) == none);
   // too old
   REQUIRE(!vault.handle("x-admin", true, ask("grant-signature", label, "boot", binding)).error);
   vault.ageGrants(std::chrono::seconds(599));
   REQUIRE(!vault.handle("x-admin", true, ask("grant-signature", label, "two", binding)).error);
   vault.ageGrants(std::chrono::seconds(1));
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-granted", label, "boot", digestOf(1), binding))) == none);
   CHECK(!vault.handle("x-admin", true, ask("sign-granted", label, "two", digestOf(1), binding))
              .error);
   // at most 8 are kept: the oldest goes
   for (char i = 0; i < 9; ++i)
      REQUIRE(!vault
                   .handle("x-admin", true,
                           ask("grant-signature", label, std::string("p") + char('0' + i), binding))
                   .error);
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-granted", label, "p0", digestOf(1), binding))) == none);
   CHECK(!vault.handle("x-admin", true, ask("sign-granted", label, "p1", digestOf(1), binding))
              .error);
   // a lock takes every grant
   vault.handle("x-admin", true, ask("lock"));
   CHECK(errorOf(vault.handle("x-admin", true,
                              ask("sign-granted", label, "p2", digestOf(1), binding))) ==
         "the node's vault is locked");
}

TEST_CASE("test vault: locked, it stays locked")
{
   TestVault vault;
   auto      spki = vault.handle("x-a", false, ask("spki", "k")).bytes;
   REQUIRE(!vault.handle("x-admin", true, ask("set-secret", "x-a.token", "", {'v'})).error);
   REQUIRE(!vault.handle("x-admin", true, ask("lock")).error);
   CHECK(!vault.unlocked());
   auto unlocked = vault.handle("x-a", false, ask("unlocked"));
   CHECK(!unlocked.flag);
   CHECK(!unlocked.error);
   for (const char* method : {"spki", "sign", "mac", "secret", "epoch"})
   {
      INFO(method);
      CHECK(errorOf(vault.handle("x-a", false, ask(method, "k", "", digestOf(1)))) ==
            "the node's vault is locked");
   }
   for (const char* method : {"set-secret", "remove-secret", "prepare", "activate", "approve",
                              "remove-admin", "import", "export"})
   {
      INFO(method);
      CHECK(errorOf(vault.handle("x-admin", true, ask(method, "x-a.k", "", {'v'}))) ==
            "the node's vault is locked");
   }
   CHECK(errorOf(vault.handle("x-admin", true, ask("account-key", "node.account.a"))) ==
         "the node's vault is locked");
   CHECK(vault.handle("x-admin", true, ask("state")).text ==
         "{\"state\":\"locked\",\"development\":false,\"admins\":[{\"credential\":\"646576\","
         "\"name\":\"development\",\"sealed\":true}],\"keys\":[],\"secrets\":[]}");
   CHECK(vault.setSecretForDevelopment("x-a.t", std::string("v")) ==
         "a secret is set without a passkey only in a vault unlocked for development");
   // nothing unlocks it again
   CHECK(errorOf(vault.handle("x-admin", true, ask("unlock", "alice")))
             .starts_with("the C++ node's test vault takes no passkey"));
   CHECK(!vault.handle("x-a", false, ask("unlocked")).flag);
}

// The tester's vault (testerVault, testerVaultSecret): not made until the
// test asks, locked and unlocked again as often as it asks
TEST_CASE("test vault: a tester's chain")
{
   TestVault vault{TestVault::NotMade{}};
   CHECK(!vault.made());
   CHECK(!vault.unlocked());
   CHECK(vault.setSecretForDevelopment("x-a.t", std::string("v")) ==
         "a secret is set without a passkey only in a vault unlocked for development");
   // locking what is not made makes nothing
   vault.lock();
   CHECK(!vault.made());

   vault.unlockForDevelopment();
   CHECK(vault.made());
   CHECK(vault.unlocked());
   CHECK(vault.handle("x-a", false, ask("unlocked")).flag);
   auto key = vault.handle("x-a", false, ask("spki", "k")).bytes;
   CHECK(key.size() == 91);
   // not the key a test node has under the same name
   CHECK(key != TestVault{}.handle("x-a", false, ask("spki", "k")).bytes);
   // and not another chain's: every such vault has a master of its own
   TestVault other{TestVault::NotMade{}};
   other.unlockForDevelopment();
   auto otherKey = other.handle("x-a", false, ask("spki", "k")).bytes;
   CHECK(otherKey.size() == 91);
   CHECK(otherKey != key);
   CHECK(other.handle("x-a", false, ask("spki", "k")).bytes == otherKey);
   const std::string v = "typed";
   CHECK(!vault.setSecretForDevelopment("x-a.typed", v));

   vault.lock();
   CHECK(vault.made());
   CHECK(!vault.handle("x-a", false, ask("unlocked")).flag);
   CHECK(errorOf(vault.handle("x-a", false, ask("spki", "k"))) == "the node's vault is locked");
   CHECK(vault.setSecretForDevelopment("x-a.t", v) ==
         "a secret is set without a passkey only in a vault unlocked for development");

   // unlocked again it is the same vault: the key and the secret
   vault.unlockForDevelopment();
   CHECK(vault.handle("x-a", false, ask("spki", "k")).bytes == key);
   CHECK(vault.handle("x-a", false, ask("secret", "typed")).bytes ==
         std::vector<char>(v.begin(), v.end()));
   CHECK(vault.handle("x-admin", true, ask("state"))
             .text.starts_with("{\"state\":\"unlocked\",\"development\":true,"));
}

TEST_CASE("test vault: what it has no passkeys for")
{
   TestVault vault;
   auto      challenge = vault.handle("x-admin", true, ask("challenge"));
   REQUIRE(!challenge.error);
   CHECK(challenge.bytes.size() == 65 + 32);
   CHECK(challenge.bytes[0] == 4);
   CHECK(vault.handle("x-admin", true, ask("challenge", "", "touch")).bytes != challenge.bytes);
   CHECK(errorOf(vault.handle("x-admin", true, ask("challenge", "", "other"))) ==
         "other is not a kind of challenge");
   CHECK(errorOf(vault.handle("x-admin", true, ask("approve", "", "0a0b"))) ==
         "no such passkey is waiting");
   CHECK(errorOf(vault.handle("x-admin", true, ask("approve", "", "646576"))) ==
         "that passkey unlocks the vault already");
   CHECK(errorOf(vault.handle("x-admin", true, ask("approve", "", "zz"))) == "not a credential id");
   CHECK(errorOf(vault.handle("x-admin", true, ask("remove-admin", "", "0a0b"))) ==
         "no such passkey");
   CHECK(errorOf(vault.handle("x-admin", true, ask("remove-admin", "", "646576"))) ==
         "this is the only passkey that unlocks the vault");
   CHECK(errorOf(vault.handle("x-admin", true, ask("import", "x-a.k"))) ==
         "the C++ node's test vault takes no key in and gives none out");
   CHECK(errorOf(vault.handle("x-admin", true, ask("nonsense"))) ==
         "nonsense is not a method of the node's vault");
   CHECK(vault.unlocked());
}

TEST_CASE("test vault: the node's block signing key")
{
   auto               vault = std::make_shared<SharedTestVault>();
   TestVaultProver    prover{vault};
   std::vector<HeldKey> held;
   prover.get(held);
   REQUIRE(held.size() == 1);
   const HeldKey key = held[0];
   // the key is the vault's key node.block-signing, with the name of its
   // kind of key
   CHECK(key.rawData == vault->handle("node", true, ask("spki", "block-signing")).bytes);
   CHECK(key.rawData != vault->handle("x-admin", true, ask("account-key", "node.account.a")).bytes);
   CHECK(key.service == *verifierFor(std::span<const char>(key.rawData)));
   CHECK(isAllowedVerifier(key.service, key.rawData));
   // a claim of the key names the code that checks it by the code's hash,
   // which the chain has and the vault does not: the prover answers for
   // the key under whatever code a claim names
   const Claim claim{sha256("the code of a chain", 19), key.rawData};
   // it signs the SHA-256 of what it is given
   const std::string data  = "a block's signed part";
   auto              proof = prover.prove(data, claim);
   REQUIRE(proof.size() == 64);
   std::vector<char> digest(32);
   unsigned int      length = 0;
   REQUIRE(EVP_Digest(data.data(), data.size(), reinterpret_cast<unsigned char*>(digest.data()),
                      &length, EVP_sha256(), nullptr) == 1);
   CHECK(verifies(claim.rawData, digest, proof));
   CHECK(static_cast<unsigned char>(proof[32]) < 0x80);
   // not for another key, whatever its code
   CHECK(prover.prove(data, Claim{claim.verifier, {1, 2, 3}}).empty());
   CHECK(prover.prove(data, Claim{}).empty());
   // the key under other code is still this key
   CHECK(prover.prove(data, Claim{sha256("other code", 10), claim.rawData}) == proof);
   // a claim that names no code has no proof, whatever key it holds
   CHECK(prover.prove(data, Claim{Checksum256{}, claim.rawData}).empty());
   std::vector<ClaimKey> keys;
   prover.get(keys);
   CHECK(keys.empty());
   CHECK(!prover.remove(claim));
   // a service cannot reach the key: `node.` is not its name to ask under
   CHECK(errorOf(vault->handle("node", false, ask("sign", "block-signing", "", digestOf(1)))) ==
         "node is the node's own name in the vault: a service does not ask under it");
   // locked: no key and no signature
   vault->handle("x-admin", true, ask("lock"));
   held.clear();
   prover.get(held);
   CHECK(held.empty());
   CHECK(prover.prove(data, claim).empty());
}
