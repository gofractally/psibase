#include <psibase/TestVault.hpp>

#include <psibase/block.hpp>
#include <psibase/verifier.hpp>

#include <openssl/bn.h>
#include <openssl/crypto.h>
#include <openssl/ec.h>
#include <openssl/evp.h>
#include <openssl/hmac.h>
#include <openssl/obj_mac.h>
#include <openssl/rand.h>

#include <algorithm>
#include <cstring>
#include <memory>
#include <stdexcept>

// Every sentence and every derivation here is the Rust node's
// (rust/node/psinode-vault/src/lib.rs); the function it is from is named at
// each. See TestVault.hpp for what this is and is not.

namespace psibase
{
   namespace
   {
      using test_vault::Bytes32;

      constexpr std::string_view keyInfo     = "psibase node vault key v1";
      constexpr std::string_view macInfo     = "psibase node vault mac v1";
      constexpr std::string_view masterInfo  = "psibase C++ node development vault master v1";
      constexpr std::string_view locked      = "the node's vault is locked";
      constexpr std::string_view accountKeys = "node.account.";
      // The one admin of a vault unlocked for development (psinode-vault,
      // unlock_for_development: credential "dev", name "development")
      constexpr std::string_view devCredentialHex = "646576";

      constexpr auto        grantLife = std::chrono::seconds(600);
      constexpr std::size_t maxGrants = 8;

      std::span<const unsigned char> bytes(std::string_view s)
      {
         return {reinterpret_cast<const unsigned char*>(s.data()), s.size()};
      }
      std::span<const unsigned char> bytes(std::span<const char> s)
      {
         return {reinterpret_cast<const unsigned char*>(s.data()), s.size()};
      }

      [[noreturn]] void broken(const char* what)
      {
         throw std::runtime_error(std::string("test vault: OpenSSL: ") + what);
      }

      struct BnFree
      {
         void operator()(BIGNUM* p) const { BN_clear_free(p); }
         void operator()(BN_CTX* p) const { BN_CTX_free(p); }
         void operator()(EC_GROUP* p) const { EC_GROUP_free(p); }
         void operator()(EC_POINT* p) const { EC_POINT_clear_free(p); }
      };
      using Bn    = std::unique_ptr<BIGNUM, BnFree>;
      using Ctx   = std::unique_ptr<BN_CTX, BnFree>;
      using Group = std::unique_ptr<EC_GROUP, BnFree>;
      using Point = std::unique_ptr<EC_POINT, BnFree>;

      struct Curve
      {
         Group group{EC_GROUP_new_by_curve_name(NID_X9_62_prime256v1)};
         Ctx   ctx{BN_CTX_new()};
         Bn    order{BN_new()};
         Curve()
         {
            if (!group || !ctx || !order ||
                !EC_GROUP_get_order(group.get(), order.get(), ctx.get()))
               broken("P-256");
         }
      };

      Bn number(std::span<const unsigned char> in)
      {
         Bn result{BN_bin2bn(in.data(), static_cast<int>(in.size()), nullptr)};
         if (!result)
            broken("BN_bin2bn");
         return result;
      }

      // 0 < value < order
      bool isScalar(const Curve& curve, const BIGNUM* value)
      {
         return !BN_is_zero(value) && BN_cmp(value, curve.order.get()) < 0;
      }

      // The uncompressed point of `key`: 65 bytes
      std::array<unsigned char, 65> pointOf(const Curve& curve, const BIGNUM* key)
      {
         Point                         point{EC_POINT_new(curve.group.get())};
         std::array<unsigned char, 65> out;
         if (!point ||
             !EC_POINT_mul(curve.group.get(), point.get(), key, nullptr, nullptr,
                           curve.ctx.get()) ||
             EC_POINT_point2oct(curve.group.get(), point.get(), POINT_CONVERSION_UNCOMPRESSED,
                                out.data(), out.size(), curve.ctx.get()) != out.size())
            broken("EC_POINT_mul");
         return out;
      }

      std::string hex(std::span<const char> in)
      {
         static const char digits[] = "0123456789abcdef";
         std::string       out;
         out.reserve(in.size() * 2);
         for (char c : in)
         {
            out.push_back(digits[static_cast<unsigned char>(c) >> 4]);
            out.push_back(digits[static_cast<unsigned char>(c) & 15]);
         }
         return out;
      }

      bool isHex(std::string_view text)
      {
         return text.size() % 2 == 0 && std::ranges::all_of(text,
                                                            [](char c) {
                                                               return (c >= '0' && c <= '9') ||
                                                                      (c >= 'a' && c <= 'f') ||
                                                                      (c >= 'A' && c <= 'F');
                                                            });
      }

      // (psinode-vault, epoch_of: "" is no epoch; else what Rust reads as a
      // u32, digits with at most a "+" before them)
      bool epochOf(std::string_view text, std::optional<std::uint32_t>& out)
      {
         out.reset();
         if (text.empty())
            return true;
         if (text.starts_with('+'))
            text.remove_prefix(1);
         if (text.empty())
            return false;
         std::uint64_t value = 0;
         for (char c : text)
         {
            if (c < '0' || c > '9')
               return false;
            value = value * 10 + static_cast<std::uint64_t>(c - '0');
            if (value > 0xffffffffull)
               return false;
         }
         out = static_cast<std::uint32_t>(value);
         return true;
      }

      // (psinode-vault, account_label)
      bool accountLabel(std::string_view label)
      {
         return label.starts_with(accountKeys) && label.size() > accountKeys.size() &&
                test_vault::validLabel(label);
      }

      // (psinode-vault, valid_purpose)
      bool validPurpose(std::string_view purpose)
      {
         return !purpose.empty() && purpose.size() <= 64 &&
                std::ranges::all_of(
                    purpose, [](char c)
                    { return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-'; });
      }

      std::vector<std::string> splitLabels(std::string_view labels)
      {
         std::vector<std::string> result;
         while (true)
         {
            auto comma = labels.find(',');
            result.emplace_back(labels.substr(0, comma));
            if (comma == std::string_view::npos)
               return result;
            labels.remove_prefix(comma + 1);
         }
      }
   }  // namespace

   namespace test_vault
   {
      Bytes32 hmac(std::span<const unsigned char> key, std::span<const unsigned char> data)
      {
         Bytes32      out;
         unsigned int length = 0;
         // (a key of no bytes is a key: HKDF's salt)
         static const unsigned char none = 0;
         if (!HMAC(EVP_sha256(), key.empty() ? &none : key.data(), static_cast<int>(key.size()),
                   data.data(), data.size(), out.data(), &length) ||
             length != out.size())
            broken("HMAC");
         return out;
      }

      void hkdf(std::span<const unsigned char> ikm,
                std::span<const unsigned char> salt,
                std::span<const unsigned char> info,
                std::span<unsigned char>       out)
      {
         if (out.size() > 255 * 32)
            throw std::runtime_error("test vault: HKDF of more than 8160 bytes");
         auto                       prk = hmac(salt, ikm);
         std::vector<unsigned char> block;
         std::size_t                done = 0;
         for (unsigned char index = 1; done < out.size(); ++index)
         {
            std::vector<unsigned char> input(block);
            input.insert(input.end(), info.begin(), info.end());
            input.push_back(index);
            auto next = hmac(prk, input);
            block.assign(next.begin(), next.end());
            auto take = std::min<std::size_t>(32, out.size() - done);
            std::memcpy(out.data() + done, block.data(), take);
            done += take;
         }
      }

      Bytes32 deriveKey(std::span<const unsigned char> ikm, std::string_view info)
      {
         Curve curve;
         for (int counter = 0; counter < 256; ++counter)
         {
            std::vector<unsigned char> full(info.begin(), info.end());
            full.push_back(static_cast<unsigned char>(counter));
            Bytes32 candidate;
            hkdf(ikm, {}, full, candidate);
            if (isScalar(curve, number(candidate).get()))
               return candidate;
         }
         throw std::runtime_error("test vault: 256 values in a row that are no scalar");
      }

      std::vector<char> spkiOf(const Bytes32& key)
      {
         // SEQUENCE { SEQUENCE { id-ecPublicKey, prime256v1 }, BIT STRING }
         static const unsigned char head[] = {0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48,
                                              0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
                                              0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00};
         Curve                      curve;
         auto                       point = pointOf(curve, number(key).get());
         std::vector<char>          out(head, head + sizeof(head));
         out.insert(out.end(), point.begin(), point.end());
         return out;
      }

      std::vector<char> signDigest(const Bytes32& key, std::span<const unsigned char> digest)
      {
         if (digest.size() != 32)
            throw std::runtime_error("test vault: a digest is 32 bytes");
         Curve curve;
         auto* n = curve.order.get();
         auto* c = curve.ctx.get();
         Bn    d = number(key);
         // The digest as a number below the order, and as RFC 6979's
         // bits2octets has it
         Bn z = number(digest);
         if (!BN_nnmod(z.get(), z.get(), n, c))
            broken("BN_nnmod");
         Bytes32 h;
         if (BN_bn2binpad(z.get(), h.data(), 32) != 32)
            broken("BN_bn2binpad");

         // RFC 6979, section 3.2, with HMAC-SHA256
         Bytes32 v, k;
         v.fill(1);
         k.fill(0);
         auto feed = [&](unsigned char tag, bool withKey)
         {
            std::vector<unsigned char> input(v.begin(), v.end());
            input.push_back(tag);
            if (withKey)
            {
               input.insert(input.end(), key.begin(), key.end());
               input.insert(input.end(), h.begin(), h.end());
            }
            k = hmac(k, input);
            v = hmac(k, v);
            OPENSSL_cleanse(input.data(), input.size());
         };
         feed(0, true);
         feed(1, true);
         Bn r{BN_new()}, s{BN_new()}, x{BN_new()}, half{BN_new()};
         if (!r || !s || !x || !half)
            broken("BN_new");
         while (true)
         {
            v        = hmac(k, v);
            Bn nonce = number(v);
            if (isScalar(curve, nonce.get()))
            {
               Point point{EC_POINT_new(curve.group.get())};
               if (!point ||
                   !EC_POINT_mul(curve.group.get(), point.get(), nonce.get(), nullptr, nullptr,
                                 c) ||
                   !EC_POINT_get_affine_coordinates(curve.group.get(), point.get(), x.get(),
                                                    nullptr, c) ||
                   !BN_nnmod(r.get(), x.get(), n, c))
                  broken("EC_POINT_mul");
               // s = k^-1 (z + r d)
               Bn inverse{BN_mod_inverse(nullptr, nonce.get(), n, c)};
               if (!inverse || !BN_mod_mul(s.get(), r.get(), d.get(), n, c) ||
                   !BN_mod_add(s.get(), s.get(), z.get(), n, c) ||
                   !BN_mod_mul(s.get(), s.get(), inverse.get(), n, c))
                  broken("BN_mod_mul");
               if (!BN_is_zero(r.get()) && !BN_is_zero(s.get()))
                  break;
            }
            feed(0, false);
         }
         // s in the lower half
         if (!BN_rshift1(half.get(), n))
            broken("BN_rshift1");
         if (BN_cmp(s.get(), half.get()) > 0 && !BN_sub(s.get(), n, s.get()))
            broken("BN_sub");
         std::vector<char> out(64);
         if (BN_bn2binpad(r.get(), reinterpret_cast<unsigned char*>(out.data()), 32) != 32 ||
             BN_bn2binpad(s.get(), reinterpret_cast<unsigned char*>(out.data()) + 32, 32) != 32)
            broken("BN_bn2binpad");
         OPENSSL_cleanse(v.data(), v.size());
         OPENSSL_cleanse(k.data(), k.size());
         return out;
      }

      bool validLabel(std::string_view label)
      {
         auto ok = [](std::string_view part)
         {
            return !part.empty() && std::ranges::all_of(part,
                                                        [](char c) {
                                                           return (c >= 'a' && c <= 'z') ||
                                                                  (c >= '0' && c <= '9') ||
                                                                  c == '-' || c == '.';
                                                        });
         };
         auto dot = label.find('.');
         if (label.size() > 64 || dot == std::string_view::npos)
            return false;
         // (the owner is what stands before the first dot, so it has none)
         return ok(label.substr(0, dot)) && ok(label.substr(dot + 1));
      }
   }  // namespace test_vault

   TestVault::TestVault(std::string_view secret)
   {
      test_vault::hkdf(bytes(secret), {}, bytes(masterInfo), _master);
   }

   TestVault::TestVault(NotMade)
   {
      if (RAND_bytes(_master.data(), static_cast<int>(_master.size())) != 1)
         broken("RAND_bytes");
      _made     = false;
      _unlocked = false;
   }

   void TestVault::unlockForDevelopment()
   {
      _made     = true;
      _unlocked = true;
   }

   // (psinode-vault, lock: every grant goes too)
   void TestVault::lock()
   {
      _grants.clear();
      _unlocked = false;
   }

   TestVault::~TestVault()
   {
      OPENSSL_cleanse(_master.data(), _master.size());
   }

   // (psinode-vault, master)
   void TestVault::needUnlocked() const
   {
      if (!_unlocked)
         throw Refusal{std::string(locked)};
   }

   // (psinode-vault, ensure_key)
   void TestVault::ensureKey(const std::string& label)
   {
      needUnlocked();
      if (!test_vault::validLabel(label))
         throw Refusal{label + " is not a name in the vault"};
      _keys.try_emplace(label);
   }

   // (psinode-vault, entry)
   const TestVault::KeyEntry& TestVault::entry(const std::string& label) const
   {
      auto pos = _keys.find(label);
      if (pos == _keys.end())
         throw Refusal{"the vault has no key " + label};
      return pos->second;
   }

   // (psinode-vault, epoch_for)
   std::uint32_t TestVault::epochFor(const std::string&           label,
                                     std::optional<std::uint32_t> epoch) const
   {
      const auto& e = entry(label);
      if (!epoch)
         return e.epoch;
      if (*epoch == e.epoch ||
          (e.prepared && static_cast<std::uint64_t>(*epoch) == std::uint64_t{e.epoch} + 1))
         return *epoch;
      throw Refusal{label + " has no epoch " + std::to_string(*epoch)};
   }

   // (psinode-vault, derived)
   test_vault::Bytes32 TestVault::derived(const std::string& label, std::uint32_t epoch) const
   {
      std::string info(keyInfo);
      info.push_back('\0');
      info += "p256";
      info.push_back('\0');
      info += label;
      info.push_back('\0');
      info += std::to_string(epoch);
      return test_vault::deriveKey(_master, info);
   }

   // (psinode-vault, spki)
   std::vector<char> TestVault::spki(const std::string&           label,
                                     std::optional<std::uint32_t> epoch) const
   {
      needUnlocked();
      auto key = derived(label, epochFor(label, epoch));
      auto out = test_vault::spkiOf(key);
      OPENSSL_cleanse(key.data(), key.size());
      return out;
   }

   // (psinode-vault, sign)
   std::vector<char> TestVault::sign(const std::string&           label,
                                     std::optional<std::uint32_t> epoch,
                                     std::span<const char>        digest) const
   {
      needUnlocked();
      if (digest.size() != 32)
         throw Refusal{"a digest is 32 bytes"};
      auto key = derived(label, epochFor(label, epoch));
      auto out = test_vault::signDigest(key, bytes(digest));
      OPENSSL_cleanse(key.data(), key.size());
      return out;
   }

   // (psinode-vault, put_secret. That vault seals the value under a key
   // made from the master key, for its file; there is no file here.)
   void TestVault::putSecret(const std::string& label, std::span<const char> value)
   {
      if (!test_vault::validLabel(label))
         throw Refusal{label + " is not a name in the vault"};
      if (value.empty() || value.size() > 4096)
         throw Refusal{"a secret is 1 to 4096 bytes"};
      _secrets[label].assign(value.begin(), value.end());
   }

   // (psinode-vault, set_secret_for_development)
   std::optional<std::string> TestVault::setSecretForDevelopment(std::string_view      label,
                                                                 std::span<const char> value)
   {
      if (!_unlocked)
         return "a secret is set without a passkey only in a vault unlocked for development";
      if (value.empty())
      {
         _secrets.erase(std::string(label));
         return std::nullopt;
      }
      try
      {
         putSecret(std::string(label), value);
      }
      catch (Refusal& refusal)
      {
         return std::move(refusal.text);
      }
      return std::nullopt;
   }

   void TestVault::ageGrants(std::chrono::seconds by)
   {
      for (auto& grant : _grants)
         grant.made -= by;
   }

   // (psinode-vault, view, as serde_json writes it)
   std::string TestVault::state() const
   {
      std::string out = "{\"state\":\"";
      out += _unlocked ? "unlocked" : "locked";
      out += "\",\"development\":";
      out += _unlocked ? "true" : "false";
      out += ",\"admins\":[{\"credential\":\"";
      out += devCredentialHex;
      out += "\",\"name\":\"development\",\"sealed\":true}],\"keys\":[";
      if (_unlocked)
      {
         bool first = true;
         for (const auto& [label, e] : _keys)
         {
            if (!first)
               out += ',';
            first = false;
            out += "{\"label\":\"" + label +
                   "\",\"curve\":\"p256\",\"epoch\":" + std::to_string(e.epoch) +
                   ",\"prepared\":" + (e.prepared ? "true" : "false") +
                   ",\"imported\":false,\"public\":\"" + hex(spki(label, std::nullopt)) + "\"}";
         }
      }
      out += "],\"secrets\":[";
      if (_unlocked)
      {
         bool first = true;
         for (const auto& [label, value] : _secrets)
         {
            if (!first)
               out += ',';
            first = false;
            out += "\"" + label + "\"";
         }
      }
      out += "]}";
      return out;
   }

   VaultReply TestVault::handle(std::string_view caller, bool admin, const VaultRequest& request)
   {
      try
      {
         return step(caller, admin, request);
      }
      catch (Refusal& refusal)
      {
         VaultReply reply;
         reply.error = std::move(refusal.text);
         return reply;
      }
   }

   // (psinode-vault, step: the order of the checks is that function's)
   VaultReply TestVault::step(std::string_view caller, bool admin, const VaultRequest& r)
   {
      // `node.` is the node's own: no service has those names, whatever
      // account it runs as
      if (!admin && caller == "node")
         throw Refusal{"node is the node's own name in the vault: a service does not ask under it"};
      const std::string            own = std::string(caller) + "." + r.name;
      const std::string_view       method{r.method};
      VaultReply                   reply;
      std::optional<std::uint32_t> epoch;
      if (method == vaultUnlocked)
      {
         reply.flag = _unlocked;
         return reply;
      }
      if (method == "spki")
      {
         ensureKey(own);
         if (!epochOf(r.text, epoch))
            throw Refusal{"not an epoch"};
         reply.bytes = spki(own, epoch);
         return reply;
      }
      if (method == "sign")
      {
         ensureKey(own);
         if (!epochOf(r.text, epoch))
            throw Refusal{"not an epoch"};
         reply.bytes = sign(own, epoch, r.bytes);
         return reply;
      }
      if (method == "mac")
      {
         // (psinode-vault, mac)
         needUnlocked();
         if (!test_vault::validLabel(own))
            throw Refusal{own + " is not a name in the vault"};
         std::string info(macInfo);
         info.push_back('\0');
         info += own;
         test_vault::Bytes32 key;
         test_vault::hkdf(_master, {}, bytes(std::string_view(info)), key);
         auto mac = test_vault::hmac(key, bytes(std::span<const char>(r.bytes)));
         reply.bytes.assign(mac.begin(), mac.end());
         OPENSSL_cleanse(key.data(), key.size());
         return reply;
      }
      if (method == "secret")
      {
         // (psinode-vault, secret)
         needUnlocked();
         if (auto pos = _secrets.find(own); pos != _secrets.end())
         {
            reply.flag  = true;
            reply.bytes = pos->second;
         }
         return reply;
      }
      if (method == "epoch")
      {
         ensureKey(own);
         const auto& e = entry(own);
         reply.text    = std::to_string(e.epoch);
         reply.flag    = e.prepared;
         return reply;
      }
      if (!admin)
         throw Refusal{r.method + std::string(vaultNotAServicesMethod)};

      // The admin's. `passphrase` is the acting credential's id in hex: it
      // is read as one, and then nothing is asked of it. A vault unlocked
      // for development asks for no admin's touch (psinode-vault, proven).
      if (!isHex(r.passphrase))
         throw Refusal{"not a credential id"};
      auto proven = [&] { needUnlocked(); };
      auto target = [&]() -> std::string
      {
         if (!isHex(r.text))
            throw Refusal{"not a credential id"};
         std::string lower(r.text);
         for (char& c : lower)
            if (c >= 'A' && c <= 'F')
               c = static_cast<char>(c - 'A' + 'a');
         return lower;
      };
      if (method == "challenge")
      {
         // `text`: "" for a sign-in, "touch" for an admin's touch. A new
         // key's point and a nonce, as the Rust node's; nothing sealed to
         // it is ever opened here, so neither is kept.
         if (!r.text.empty() && r.text != "touch")
            throw Refusal{r.text + " is not a kind of challenge"};
         Curve               curve;
         test_vault::Bytes32 scalar;
         do
         {
            if (RAND_bytes(scalar.data(), static_cast<int>(scalar.size())) != 1)
               broken("RAND_bytes");
         } while (!isScalar(curve, number(scalar).get()));
         auto point = pointOf(curve, number(scalar).get());
         reply.bytes.assign(point.begin(), point.end());
         reply.bytes.resize(65 + 32);
         if (RAND_bytes(reinterpret_cast<unsigned char*>(reply.bytes.data()) + 65, 32) != 1)
            broken("RAND_bytes");
         OPENSSL_cleanse(scalar.data(), scalar.size());
         return reply;
      }
      if (method == "unlock")
         throw Refusal{
             "the C++ node's test vault takes no passkey: it is unlocked when the node starts, "
             "and one that was locked stays locked until the node is started again"};
      if (method == "state")
      {
         reply.text = state();
         return reply;
      }
      if (method == "lock")
      {
         lock();
         return reply;
      }
      if (method == "approve")
      {
         proven();
         if (target() == devCredentialHex)
            throw Refusal{"that passkey unlocks the vault already"};
         throw Refusal{"no such passkey is waiting"};
      }
      if (method == "remove-admin")
      {
         proven();
         if (target() == devCredentialHex)
            throw Refusal{"this is the only passkey that unlocks the vault"};
         throw Refusal{"no such passkey"};
      }
      if (method == "set-secret")
      {
         proven();
         putSecret(r.name, r.bytes);
         return reply;
      }
      if (method == "remove-secret")
      {
         proven();
         if (_secrets.erase(r.name) == 0)
            throw Refusal{"the vault has no secret " + r.name};
         return reply;
      }
      if (method == "import" || method == "export")
      {
         proven();
         throw Refusal{"the C++ node's test vault takes no key in and gives none out"};
      }
      if (method == "prepare")
      {
         proven();
         entry(r.name);
         _keys[r.name].prepared = true;
         return reply;
      }
      if (method == "activate")
      {
         proven();
         if (!entry(r.name).prepared)
            throw Refusal{r.name + " has no prepared key"};
         auto& slot    = _keys[r.name];
         slot.epoch    = slot.epoch + 1;
         slot.prepared = false;
         return reply;
      }
      auto needAccountLabel = [](const std::string& label)
      {
         if (!accountLabel(label))
            throw Refusal{label + " is not an account's key: those are " +
                          std::string(accountKeys) + "<name>"};
      };
      if (method == "account-key")
      {
         needAccountLabel(r.name);
         ensureKey(r.name);
         reply.bytes = spki(r.name, std::nullopt);
         return reply;
      }
      if (method == "sign-as-accounts")
      {
         auto labels = splitLabels(r.name);
         for (const auto& label : labels)
            needAccountLabel(label);
         if (r.bytes.size() != 32)
            throw Refusal{"a digest is 32 bytes"};
         proven();
         for (const auto& label : labels)
         {
            entry(label);
            auto one = sign(label, std::nullopt, r.bytes);
            reply.bytes.insert(reply.bytes.end(), one.begin(), one.end());
         }
         return reply;
      }
      const auto now = std::chrono::steady_clock::now();
      if (method == "grant-signature")
      {
         // `name` the labels, `text` the purpose, `bytes` the binding
         auto labels = splitLabels(r.name);
         for (const auto& label : labels)
            needAccountLabel(label);
         if (!validPurpose(r.text))
            throw Refusal{"a grant's purpose is 1 to 64 lower-case letters, digits and -"};
         if (r.bytes.size() != 32)
            throw Refusal{"a grant's binding is 32 bytes"};
         test_vault::Bytes32 binding;
         std::memcpy(binding.data(), r.bytes.data(), 32);
         needUnlocked();
         for (const auto& label : labels)
            entry(label);
         proven();
         std::erase_if(_grants,
                       [&](const Grant& g)
                       {
                          return now - g.made >= grantLife ||
                                 (g.label == r.name && g.purpose == r.text && g.binding == binding);
                       });
         if (_grants.size() >= maxGrants)
            _grants.erase(_grants.begin());
         _grants.push_back({r.name, r.text, binding, now});
         return reply;
      }
      if (method == "sign-granted")
      {
         // No touch: `name` the labels, `text` the purpose, `entropy` the
         // binding, `bytes` the digest
         needUnlocked();
         if (r.bytes.size() != 32)
            throw Refusal{"a digest is 32 bytes"};
         std::erase_if(_grants, [&](const Grant& g) { return now - g.made >= grantLife; });
         auto pos = std::ranges::find_if(
             _grants,
             [&](const Grant& g)
             {
                return g.label == r.name && g.purpose == r.text && r.entropy.size() == 32 &&
                       std::memcmp(g.binding.data(), r.entropy.data(), 32) == 0;
             });
         if (pos == _grants.end())
            throw Refusal{"no admin granted this signature, or the grant was used or is too old"};
         auto labels = splitLabels(pos->label);
         _grants.erase(pos);
         for (const auto& label : labels)
         {
            auto one = sign(label, std::nullopt, r.bytes);
            reply.bytes.insert(reply.bytes.end(), one.begin(), one.end());
         }
         return reply;
      }
      throw Refusal{r.method + " is not a method of the node's vault"};
   }

   std::vector<char> TestVaultProver::publicKey() const
   {
      // (asked as the node itself: `node.` is no service's name)
      VaultRequest request;
      request.method = "spki";
      request.name   = "block-signing";
      auto reply     = vault->handle("node", true, request);
      return reply.error ? std::vector<char>{} : std::move(reply.bytes);
   }

   std::vector<char> TestVaultProver::prove(std::span<const char> data, const Claim& claim) const
   {
      auto spki = publicKey();
      if (spki.empty() || !answersFor(spki, claim))
         return {};
      VaultRequest request;
      request.method = "sign";
      request.name   = "block-signing";
      request.bytes.resize(32);
      unsigned int length = 0;
      if (!EVP_Digest(data.data(), data.size(),
                      reinterpret_cast<unsigned char*>(request.bytes.data()), &length, EVP_sha256(),
                      nullptr) ||
          length != 32)
         broken("SHA-256");
      auto reply = vault->handle("node", true, request);
      return reply.error ? std::vector<char>{} : std::move(reply.bytes);
   }

   void TestVaultProver::get(std::vector<HeldKey>& out) const
   {
      auto spki = publicKey();
      if (spki.empty())
         return;
      if (auto service = verifierFor(std::span<const char>(spki)))
         out.push_back(HeldKey{*service, std::move(spki)});
   }
}  // namespace psibase
