// Key and signature encodings accepted by the verifier services, which keys
// may use which verifier (psibase/verifier.hpp), and how auth-sig uses that.
//
// A transaction's claim names its checker by THE HASH OF ITS CODE, all 32
// bytes of it (doc/consensus/claims-build.md, 3.3 and H.2): every claim a
// node is to check is formed here by `claimNaming`, from the hash of the
// code the chain holds for the account a case speaks of. The one claim
// that holds an account's number where the hash belongs is handed to
// auth-sig directly, which must count it for no key.
//
// Every case about encodings runs against each verifier with the same
// expectations: verify-k1 for secp256k1, and both verify-r1 (Botan) and the
// second P-256 verifier (BearSSL) for secp256r1.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/checker.hpp>
#include <psibase/verifier.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/VerifyBr1.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/system/VerifyR1.hpp>

#include <array>

using namespace psibase;
using SystemService::VerifyBr1;
using SystemService::VerifyK1;
using SystemService::VerifyR1;
using SystemService::AuthSig::PrivateKeyInfo;
using SystemService::AuthSig::SubjectPublicKeyInfo;

namespace
{
   using Bytes = std::vector<unsigned char>;

   Bytes fromHex(std::string_view hex)
   {
      Bytes result;
      auto  digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
         result.push_back(static_cast<unsigned char>(digit(hex[i]) * 16 + digit(hex[i + 1])));
      return result;
   }

   // One P-384 public key (made by `psibase key generate --type p384`) as
   // its DER SubjectPublicKeyInfo, with the compressed and the uncompressed
   // point: the two forms the verify-384 service takes.
   Bytes p384Compressed()
   {
      return fromHex("3046301006072a8648ce3d020106052b81040022033200030f48eb0702399b0ba7167fd4e7a5"
                     "cb5e38926bb0d5b0e33cb30b4ea6f5fcd4d58731808fe4a862d8c2e18b0b5c133944");
   }
   Bytes p384Uncompressed()
   {
      return fromHex("3076301006072a8648ce3d020106052b81040022036200040f48eb0702399b0ba7167fd4e7a5"
                     "cb5e38926bb0d5b0e33cb30b4ea6f5fcd4d58731808fe4a862d8c2e18b0b5c1339445974e9a3"
                     "8a2018152bdedf656bed8935754e73c1bb2dcbf89d0146edfe91540f67498a35e115164fd31b"
                     "29d161e9e3a3");
   }

   // Group orders, big-endian.
   constexpr std::array<unsigned char, 32> k1Order = {
       0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe,
       0xba, 0xae, 0xdc, 0xe6, 0xaf, 0x48, 0xa0, 0x3b, 0xbf, 0xd2, 0x5e, 0x8c, 0xd0, 0x36, 0x41, 0x41};
   constexpr std::array<unsigned char, 32> r1Order = {
       0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
       0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63, 0x25, 0x51};

   // Replaces s with order - s: the other valid signature for the same message.
   Bytes otherS(Bytes sig, const std::array<unsigned char, 32>& order)
   {
      int borrow = 0;
      for (int i = 31; i >= 0; --i)
      {
         int d       = order[i] - sig[32 + i] - borrow;
         borrow      = d < 0;
         sig[32 + i] = static_cast<unsigned char>(d + (borrow ? 256 : 0));
      }
      return sig;
   }

   // Rewrites an uncompressed-point SubjectPublicKeyInfo with a compressed point.
   Bytes compressed(const Bytes& spki)
   {
      REQUIRE(spki.size() > 68);
      const std::size_t header = spki.size() - 65;
      REQUIRE(spki[header] == 0x04);
      Bytes result(spki.begin(), spki.begin() + header);
      result.push_back(spki.back() & 1 ? 0x03 : 0x02);
      result.insert(result.end(), spki.begin() + header + 1, spki.begin() + header + 33);
      result[1] -= 32;           // outer SEQUENCE length
      result[header - 2] -= 32;  // BIT STRING length
      return result;
   }

   // A verifier and the kind of key it takes
   struct Target
   {
      std::string_view                     group;
      KeyType                              type;
      AccountNumber                        service;
      const std::array<unsigned char, 32>* order;

      std::string name() const { return std::string{group} + " by " + service.str(); }
   };

   // Every verifier, taken from the list of allowed verifiers. A verifier
   // added there is tested here.
   std::vector<Target> targets()
   {
      std::vector<Target> result;
      for (auto service : allowedVerifiers(KeyType::secp256r1))
         result.push_back({"secp256r1", KeyType::secp256r1, service, &r1Order});
      for (auto service : allowedVerifiers(KeyType::secp256k1))
         result.push_back({"secp256k1", KeyType::secp256k1, service, &k1Order});
      return result;
   }

   // A verifier for the other curve
   AccountNumber otherCurveVerifier(KeyType type)
   {
      return verifierFor(type == KeyType::secp256k1 ? KeyType::secp256r1 : KeyType::secp256k1);
   }

   // The file holding the code of a verifier
   const char* wasmOf(AccountNumber service)
   {
      if (service == VerifyK1::service)
         return "VerifyK1.wasm";
      else if (service == VerifyR1::service)
         return "VerifyR1.wasm";
      else
         return "VerifyBr1.wasm";
   }

   // The hash of the code `service` holds on the chain now
   Checksum256 hashOf(TestChain& t, AccountNumber service)
   {
      auto hash = t.codeHashOf(service);
      INFO("`" << service.str() << "` holds no code on this chain");
      REQUIRE(hash.has_value());
      return *hash;
   }

   // The claim for `key` to be checked by the code `service` holds now: it
   // names that code by its hash, as whoever signs reads it from the chain
   Claim claimNaming(TestChain& t, AccountNumber service, std::span<const unsigned char> key)
   {
      return keyClaim(hashOf(t, service),
                      std::span<const char>{reinterpret_cast<const char*>(key.data()), key.size()});
   }

   // A hash as the text door writes it in JSON: an array of 32 numbers,
   // one for each of its bytes in their order, not a string. The bytes
   // are what is compared.
   Checksum256 hashOfNumbers(const std::vector<std::uint32_t>& numbers)
   {
      INFO("checker has " << numbers.size() << " numbers");
      REQUIRE(numbers.size() == Checksum256{}.size());
      Checksum256 hash{};
      for (std::size_t i = 0; i < hash.size(); ++i)
      {
         INFO("number " << i << " is " << numbers[i]);
         REQUIRE(numbers[i] <= 255);
         hash[i] = static_cast<std::uint8_t>(numbers[i]);
      }
      return hash;
   }

   // The part of auth-sig's account that these tests ask for: with each key
   // the hash of the code that checks its signatures (`checker`; the record
   // hands out no account for it)
   struct StoredAuthKey
   {
      std::vector<std::uint32_t> checker;
      SubjectPublicKeyInfo       key;
      std::uint64_t              seq = 0;
      PSIO_REFLECT(StoredAuthKey, checker, key, seq)

      Checksum256 hash() const { return hashOfNumbers(checker); }
   };
   struct StoredKeys
   {
      StoredAuthKey owner;
      StoredAuthKey active;
      PSIO_REFLECT(StoredKeys, owner, active)
   };
   struct StoredKey
   {
      std::optional<StoredKeys> account;
      PSIO_REFLECT(StoredKey, account)
   };
   struct StoredKeyReply
   {
      StoredKey data;
      PSIO_REFLECT(StoredKeyReply, data)
   };

   struct Fixture
   {
      DefaultTestChain t;
      AccountNumber    alice = t.addAccount(AccountNumber("alice"));

      Fixture() = default;
      // A chain of its own with these packages (the default chain has
      // DefaultTestChain::defaultPackages())
      explicit Fixture(const std::vector<std::string>& packages) : t(packages) {}

      // A transaction from `sender` carrying one claim for `key` that names
      // the code `service` holds, by its hash. Every proof is verified whether
      // or not it is needed.
      Transaction transaction(const Bytes& key, AccountNumber service, AccountNumber sender)
      {
         t.startBlock(0);
         auto trx = t.makeTransaction({{.sender = sender, .service = AccountNumber{"nop"}}});
         trx.claims.push_back(claimNaming(t, service, key));
         return trx;
      }
      // From an account that needs no signature
      Transaction transaction(const Bytes& key, AccountNumber service)
      {
         return transaction(key, service, alice);
      }

      // `trx` as it is pushed, without its proof: the tester states the
      // budget for the check of its claim
      SignedTransaction stated(const Transaction& trx) { return t.signTransaction(trx); }

      // What a key signs: the hash over the transaction's id and the id
      // of the block it names
      Bytes sign(const Transaction& trx, const PrivateKeyInfo& key)
      {
         return SystemService::AuthSig::sign(key, t.hashToSign(stated(trx)));
      }

      TraceResult push(const Transaction& trx, const Bytes& proof)
      {
         auto signedTrx   = stated(trx);
         signedTrx.proofs = {{proof.begin(), proof.end()}};
         return TraceResult(t.pushTransaction(signedTrx));
      }
   };
}  // namespace

TEST_CASE("verifiers: valid and invalid signatures")
{
   Fixture f;
   for (auto target : targets())
   {
      INFO(target.name());
      auto priv  = PrivateKeyInfo::create(target.group);
      auto other = PrivateKeyInfo::create(target.group);
      auto key   = getSubjectPublicKeyInfo(priv).data;
      auto trx   = f.transaction(key, target.service);
      auto sig   = f.sign(trx, priv);
      REQUIRE(sig.size() == 64);

      CHECK(f.push(trx, sig).succeeded());
      CHECK(f.push(trx, f.sign(trx, other)).failed("signature invalid"));

      auto corrupted = sig;
      corrupted[40] ^= 1;
      CHECK(f.push(trx, corrupted).failed("signature invalid"));

      CHECK(f.push(trx, Bytes(64, 0)).failed("signature invalid"));
   }
}

TEST_CASE("verifiers: only the low-S form is accepted")
{
   Fixture f;
   for (auto target : targets())
   {
      INFO(target.name());
      // Several keys and messages; sign() already returns the low-S form.
      for (int i = 0; i < 8; ++i)
      {
         auto priv = PrivateKeyInfo::create(target.group);
         auto trx  = f.transaction(getSubjectPublicKeyInfo(priv).data, target.service);
         auto sig  = f.sign(trx, priv);
         // (r, n - s) satisfies the ECDSA equation too, but is not canonical.
         CHECK(f.push(trx, otherS(sig, *target.order)).failed("signature invalid"));
         CHECK(f.push(trx, sig).succeeded());
      }
   }
}

TEST_CASE("verifiers: signature length")
{
   Fixture f;
   for (auto target : targets())
   {
      INFO(target.name());
      auto priv = PrivateKeyInfo::create(target.group);
      auto trx  = f.transaction(getSubjectPublicKeyInfo(priv).data, target.service);
      auto sig  = f.sign(trx, priv);

      auto shorter = sig;
      shorter.pop_back();
      CHECK(f.push(trx, shorter).failed("signature invalid"));

      auto longer = sig;
      longer.push_back(0);
      CHECK(f.push(trx, longer).failed("signature invalid"));

      CHECK(f.push(trx, Bytes{}).failed("signature invalid"));
   }
}

TEST_CASE("verifiers: public key encodings")
{
   Fixture f;
   for (auto target : targets())
   {
      DYNAMIC_SECTION(target.name())
      {
         SECTION("compressed points")
         {
            // Several keys, so that both parities of y are exercised.
            bool seen[2] = {};
            for (int i = 0; i < 8 || !seen[0] || !seen[1]; ++i)
            {
               auto priv = PrivateKeyInfo::create(target.group);
               auto key  = compressed(getSubjectPublicKeyInfo(priv).data);
               seen[key[key.size() - 33] & 1] = true;
               auto trx = f.transaction(key, target.service);
               CHECK(f.push(trx, f.sign(trx, priv)).succeeded());
            }
         }
         SECTION("compressed point with the wrong parity")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = compressed(getSubjectPublicKeyInfo(priv).data);
            key[key.size() - 33] ^= 1;
            auto trx = f.transaction(key, target.service);
            CHECK(f.push(trx, f.sign(trx, priv)).failed("signature invalid"));
         }
         SECTION("hybrid point")
         {
            // 06/07 || X || Y is a third encoding of the same point
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = getSubjectPublicKeyInfo(priv).data;
            key[key.size() - 65] = 0x06 | (key.back() & 1);
            auto trx             = f.transaction(key, target.service);
            CHECK(f.push(trx, f.sign(trx, priv)).failed("invalid public key"));
         }
         SECTION("point prefix that is no encoding at all")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = getSubjectPublicKeyInfo(priv).data;
            for (unsigned char prefix : {0x00, 0x01, 0x02, 0x03, 0x05, 0x08, 0xff})
            {
               INFO("prefix " << int(prefix));
               auto bad                 = key;
               bad[bad.size() - 65]     = prefix;
               auto trx                 = f.transaction(bad, target.service);
               CHECK(f.push(trx, f.sign(trx, priv)).failed("invalid public key"));
            }
            auto small = compressed(key);
            for (unsigned char prefix : {0x00, 0x01, 0x04, 0x06, 0x07, 0xff})
            {
               INFO("compressed, prefix " << int(prefix));
               auto bad               = small;
               bad[bad.size() - 33]   = prefix;
               auto trx               = f.transaction(bad, target.service);
               CHECK(f.push(trx, f.sign(trx, priv)).failed("invalid public key"));
            }
         }
         SECTION("unused bits in the bit string")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = getSubjectPublicKeyInfo(priv).data;
            key[key.size() - 66] = 1;
            CHECK(!verifierFor(key));
            auto trx = f.transaction(key, target.service);
            CHECK(f.push(trx, f.sign(trx, priv)).failed("unsupported public key"));
         }
         SECTION("trailing data")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = getSubjectPublicKeyInfo(priv).data;
            key.push_back(0);
            CHECK(!verifierFor(key));
            auto trx = f.transaction(key, target.service);
            CHECK(f.push(trx, f.sign(trx, priv)).failed("unsupported public key"));
         }
         SECTION("unknown curve")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = getSubjectPublicKeyInfo(priv).data;
            // last byte of the curve identifier
            key[2 + verifier::algorithm(target.type).size() - 1] ^= 1;
            CHECK(!verifierFor(key));
            auto trx = f.transaction(key, target.service);
            CHECK(f.push(trx, f.sign(trx, priv)).failed("unsupported public key"));
         }
         SECTION("point not on the curve")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = getSubjectPublicKeyInfo(priv).data;
            key.back() ^= 1;
            auto trx = f.transaction(key, target.service);
            // Rejected by the verifier itself, with one of its own messages.
            auto result = f.push(trx, f.sign(trx, priv));
            CHECK((result.failed("invalid public key") || result.failed("signature invalid")));
         }
         SECTION("coordinate not below the field prime")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto key  = getSubjectPublicKeyInfo(priv).data;
            std::fill(key.end() - 64, key.end() - 32, 0xff);  // x
            auto trx    = f.transaction(key, target.service);
            auto result = f.push(trx, f.sign(trx, priv));
            CHECK((result.failed("invalid public key") || result.failed("signature invalid")));

            auto small = compressed(getSubjectPublicKeyInfo(priv).data);
            std::fill(small.end() - 32, small.end(), 0xff);
            auto trx2    = f.transaction(small, target.service);
            auto result2 = f.push(trx2, f.sign(trx2, priv));
            CHECK((result2.failed("invalid public key") || result2.failed("signature invalid")));
         }
         SECTION("empty key")
         {
            auto priv = PrivateKeyInfo::create(target.group);
            auto trx  = f.transaction({}, target.service);
            CHECK(f.push(trx, f.sign(trx, priv)).failed("unsupported public key"));
         }
         SECTION("a key of the other type")
         {
            auto priv  = PrivateKeyInfo::create(target.group);
            auto key   = getSubjectPublicKeyInfo(priv).data;
            auto wrong = otherCurveVerifier(target.type);
            for (const Bytes& encoded : {key, compressed(key)})
            {
               INFO("key size " << encoded.size());
               // A correct signature for this very transaction makes no difference.
               auto misdirected = f.transaction(encoded, wrong);
               CHECK(f.push(misdirected, f.sign(misdirected, priv))
                         .failed("unsupported public key"));
               auto directed = f.transaction(encoded, target.service);
               CHECK(f.push(directed, f.sign(directed, priv)).succeeded());
            }
         }
      }
   }
}

TEST_CASE("verifierFor: the verifiers for a key")
{
   // The names are valid account names.
   for (auto [service, name] : {std::pair{VerifyK1::service, std::string_view{"verify-k1"}},
                                std::pair{VerifyR1::service, std::string_view{"verify-r1"}}})
   {
      CHECK(service.str() == name);
      CHECK(AccountNumber{name} == service);
   }
   for (auto service : {VerifyK1::service, VerifyR1::service, VerifyBr1::service})
   {
      CHECK(service.value != 0);
      CHECK(AccountNumber{service.str()}.value == service.value);
      CHECK(!service.str().empty());
   }
   CHECK(VerifyK1::service != VerifyR1::service);
   CHECK(VerifyK1::service != VerifyBr1::service);
   CHECK(VerifyR1::service != VerifyBr1::service);

   // The default for each type, and what is allowed
   CHECK(verifierFor(KeyType::secp256k1) == VerifyK1::service);
   CHECK(verifierFor(KeyType::secp256r1) == VerifyR1::service);
   CHECK(std::ranges::equal(allowedVerifiers(KeyType::secp256k1), std::array{VerifyK1::service}));
   CHECK(std::ranges::equal(allowedVerifiers(KeyType::secp256r1),
                            std::array{VerifyR1::service, VerifyBr1::service}));
   CHECK(verifiedKeyType(VerifyK1::service) == KeyType::secp256k1);
   CHECK(verifiedKeyType(VerifyR1::service) == KeyType::secp256r1);
   CHECK(verifiedKeyType(VerifyBr1::service) == KeyType::secp256r1);
   CHECK(!verifiedKeyType(SystemService::AuthSig::AuthSig::service));
   CHECK(!verifiedKeyType(AccountNumber{}));

   SECTION("both curves, both point encodings")
   {
      for (auto [group, type, service] :
           {std::tuple{std::string_view{"secp256k1"}, KeyType::secp256k1, VerifyK1::service},
            std::tuple{std::string_view{"secp256r1"}, KeyType::secp256r1, VerifyR1::service}})
      {
         INFO(group);
         auto key = getSubjectPublicKeyInfo(PrivateKeyInfo::create(group)).data;
         REQUIRE(key.size() > 65);
         CHECK(verifierFor(key) == service);
         CHECK(keyType(key) == type);
         CHECK(verifier::ecPoint(key, type).size() == 65);
         auto small = compressed(key);
         CHECK(verifierFor(small) == service);
         CHECK(keyType(small) == type);
         CHECK(verifier::ecPoint(small, type).size() == 33);
         // The same bytes as chars, as a claim holds them
         std::vector<char> chars(key.begin(), key.end());
         CHECK(verifierFor(std::span<const char>{chars}) == service);
         CHECK(requireVerifierFor(chars) == service);

         for (const Bytes& encoded : {key, small})
         {
            for (auto candidate : {VerifyK1::service, VerifyR1::service, VerifyBr1::service})
            {
               bool allowed = std::ranges::contains(allowedVerifiers(type), candidate);
               CHECK(isAllowedVerifier(candidate, encoded) == allowed);
            }
            CHECK(!isAllowedVerifier(SystemService::AuthSig::AuthSig::service, encoded));
            CHECK(!isAllowedVerifier(AccountNumber{}, encoded));
         }
         CHECK(isAllowedVerifier(service, std::span<const char>{chars}));
      }
   }
   SECTION("anything else has no verifier")
   {
      auto good = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256r1")).data;
      REQUIRE(verifierFor(good));

      // A curve that has no verifier: secp521r1's identifier (1.3.132.0.35)
      // in the shape of a P-384 key, which differs from it in that one byte
      Bytes noVerifier = {0x30, 0x76, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
                          0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23, 0x03, 0x62, 0x00, 0x04};
      noVerifier.resize(120, 0x11);
      // P-384's identifier with a point of a 256-bit curve's size, and a
      // 256-bit curve's identifier with a point of P-384's size
      Bytes p384Small = {0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
                         0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22, 0x03, 0x42, 0x00, 0x04};
      p384Small.resize(88, 0x11);
      Bytes r1Large = {0x30, 0x79, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
                       0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x62, 0x00,
                       0x04};
      r1Large.resize(123, 0x11);

      auto trailing = good;
      trailing.push_back(0);
      auto truncated = good;
      truncated.pop_back();
      auto otherCurve = good;
      otherCurve[22] ^= 1;  // last byte of the curve identifier
      auto unusedBits                    = good;
      unusedBits[unusedBits.size() - 66] = 1;
      auto wrongLength = good;
      ++wrongLength[1];
      std::string_view text = "-----BEGIN PUBLIC KEY-----";

      for (const Bytes& key :
           {Bytes{}, Bytes{0x30}, Bytes(91, 0), Bytes(good.size(), 0xff),
            Bytes(text.begin(), text.end()), trailing, truncated, otherCurve, unusedBits,
            wrongLength, noVerifier, p384Small, r1Large})
      {
         INFO("key size " << key.size());
         CHECK(!verifierFor(key));
         CHECK(!keyType(key));
         for (auto candidate :
              {VerifyK1::service, VerifyR1::service, VerifyBr1::service, verifier::p384})
            CHECK(!isAllowedVerifier(candidate, key));
      }
   }
   SECTION("P-384: its own point sizes, its own verifier and no other")
   {
      CHECK(verifier::p384 == AccountNumber{"verify-384"});
      CHECK(verifierFor(KeyType::secp384r1) == verifier::p384);
      CHECK(std::ranges::equal(allowedVerifiers(KeyType::secp384r1), std::array{verifier::p384}));
      CHECK(verifiedKeyType(verifier::p384) == KeyType::secp384r1);
      for (const Bytes& key : {p384Uncompressed(), p384Compressed()})
      {
         INFO("key size " << key.size());
         CHECK(keyType(key) == KeyType::secp384r1);
         CHECK(verifierFor(key) == verifier::p384);
         CHECK(verifier::ecPoint(key, KeyType::secp384r1).size() == key.size() - 23);
         CHECK(verifier::ecPoint(key, KeyType::secp256k1).empty());
         CHECK(verifier::ecPoint(key, KeyType::secp256r1).empty());
         CHECK(isAllowedVerifier(verifier::p384, key));
         for (auto candidate : {VerifyK1::service, VerifyR1::service, VerifyBr1::service})
            CHECK(!isAllowedVerifier(candidate, key));
      }
      CHECK(p384Uncompressed().size() == 120);
      CHECK(p384Compressed().size() == 72);
      // a key of a 256-bit curve is not P-384's verifier's
      auto r1 = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256r1")).data;
      CHECK(!isAllowedVerifier(verifier::p384, r1));
   }
   SECTION("the low-S rule")
   {
      for (auto [type, order] :
           {std::pair{KeyType::secp256k1, &k1Order}, std::pair{KeyType::secp256r1, &r1Order}})
      {
         // half = (n - 1) / 2, the largest low s
         std::array<unsigned char, 32> half  = *order;
         int                           carry = 0;
         for (auto& byte : half)
         {
            int next = byte & 1;
            byte     = static_cast<unsigned char>((byte >> 1) | (carry << 7));
            carry    = next;
         }
         std::array<unsigned char, 64> sig = {};
         std::copy(half.begin(), half.end(), sig.begin() + 32);
         CHECK(verifier::isLowS(sig, type));
         // n - half = half + 1 is its twin, the smallest high s
         auto twin = otherS(Bytes(sig.begin(), sig.end()), *order);
         CHECK(!verifier::isLowS(std::span<const unsigned char, 64>{twin.data(), 64}, type));
         sig[63] ^= 0xff;  // some smaller s
         sig[32] = 0;
         CHECK(verifier::isLowS(sig, type));
         std::fill(sig.begin() + 32, sig.end(), 0xff);
         CHECK(!verifier::isLowS(sig, type));
         std::fill(sig.begin() + 32, sig.end(), 0);
         CHECK(verifier::isLowS(sig, type));
      }
   }
}

// KNOWN TO FAIL, gofractally/psibase#3410: the build of a verifier from its C++ source (`copy`)
// holds a float type, which the code a claim names may not hold. The node refuses the claim
// that names it in its own words, where the case expects auth-sig's "Authorization for".
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("auth-sig: a claim must name the verifier stored with the account's key", "[!shouldfail]")
{
   using SystemService::AuthSig::AuthSig;
   Fixture f;
   auto&   t = f.t;
   int     n = 0;
   for (auto target : targets())
   {
      // Only the default verifier is what newAccount stores.
      if (target.service != verifierFor(target.type))
         continue;
      INFO(target.name());
      auto priv  = PrivateKeyInfo::create(target.group);
      auto pub   = getSubjectPublicKeyInfo(priv);
      auto right = target.service;
      auto bob   = t.addAccount(AccountNumber{n == 0 ? "bobbob1" : "bobbob2"}, pub);

      // A second account holding ANOTHER BUILD of the same verifier: the
      // chain's own is the build its package carries (from `service-rs`),
      // this file is the build from the C++ source. It accepts the same
      // signatures, but its hash is not the one stored with this account's
      // key. (One code under two accounts would be one hash and one claim:
      // there would be nothing to tell apart, and this case says so before
      // anything else.)
      auto copy = AccountNumber{n == 0 ? "copy1" : "copy2"};
      t.addService(copy, wasmOf(right), CodeRow::isVerify);
      ++n;
      REQUIRE(hashOf(t, copy) != hashOf(t, right));

      auto claim = [&](AccountNumber service) { return claimNaming(t, service, pub.data); };
      auto accepts = [&](std::vector<Claim> claims)
      {
         return t.from(f.alice)
             .to<AuthSig>()
             .checkAuthSys(0, bob, ServiceMethod{}, std::move(claims))
             .returnVal();
      };

      // auth-sig itself, asked directly
      CHECK(accepts({claim(right)}));
      CHECK(!accepts({claim(copy)}));
      CHECK(!accepts({claim(otherCurveVerifier(target.type))}));
      CHECK(!accepts({claim(AuthSig::service)}));
      CHECK(!accepts({}));
      CHECK(accepts({claim(copy), claim(right)}));
      // Another verifier allowed for the key is not the stored one either.
      for (auto allowed : allowedVerifiers(target.type))
         CHECK(accepts({claim(allowed)}) == (allowed == right));
      // The account's number where the hash belongs, its 8 bytes and
      // zeros after them: it is the hash of no code and counts for no key
      Checksum256 numbered{};
      for (std::size_t i = 0; i < 8; ++i)
         numbered[i] = static_cast<std::uint8_t>(right.value >> (8 * i));
      CHECK(!accepts({Claim{numbered, {pub.data.begin(), pub.data.end()}}}));

      // In a transaction. The node runs the code a claim names, whichever
      // account holds it: the copy verifies the signature, so it is
      // auth-sig that refuses.
      {
         auto trx = f.transaction(pub.data, copy, bob);
         CHECK(f.push(trx, f.sign(trx, priv)).failed("Authorization for"));
      }
      // The other curve's verifier does not even take the key.
      {
         auto trx = f.transaction(pub.data, otherCurveVerifier(target.type), bob);
         CHECK(f.push(trx, f.sign(trx, priv)).failed("unsupported public key"));
      }
      // The right one, signed by somebody else
      {
         auto trx = f.transaction(pub.data, right, bob);
         CHECK(f.push(trx, f.sign(trx, PrivateKeyInfo::create(target.group)))
                   .failed("signature invalid"));
      }
      {
         auto trx = f.transaction(pub.data, right, bob);
         CHECK(f.push(trx, f.sign(trx, priv)).succeeded());
      }
   }
}

TEST_CASE("auth-sig: the verifier is stored with each key")
{
   using SystemService::AuthSig::AuthSig;
   using SystemService::AuthSig::KeySpec;
   Fixture f;
   auto&   t = f.t;

   // Distinct owner and active keys, so that a claim counts for one of them only.
   auto ownerPriv  = PrivateKeyInfo::create("secp256r1");
   auto owner      = getSubjectPublicKeyInfo(ownerPriv);
   auto activePriv = PrivateKeyInfo::create("secp256r1");
   auto active     = getSubjectPublicKeyInfo(activePriv);
   auto bob        = AccountNumber{"bobbobbob"};
   REQUIRE(t.from(f.alice)
               .to<AuthSig>()
               .newAccount(bob, KeySpec::of(owner), KeySpec::of(active), f.alice)
               .succeeded());

   // What auth-sig's query service reports: this is where a signer learns
   // which code to name for an account's key. The record hands out the hash
   // stored with each key as `checker`; it has no member `verifier` (a
   // query that asks one is refused: AuthSig-pql-test.cpp).
   auto stored = [&]
   {
      auto query = std::format(
          R"(query {{ account(name: "{}") {{ owner {{ checker key seq }} active {{ checker key seq }} }} }})",
          bob.str());
      auto res  = t.post(AuthSig::service, "/graphql", GraphQLBody{query});
      auto body = std::string(res.body.begin(), res.body.end());
      UNSCOPED_INFO(body);
      return psio::from_ijson<StoredKeyReply>(body).data.account.value();
   };
   // An action of bob's, signed with `priv`, in a claim for `key` naming the
   // code `service` holds
   auto signedBy = [&](const PrivateKeyInfo& priv, const SubjectPublicKeyInfo& key,
                       AccountNumber service, Action action)
   {
      t.startBlock(0);
      auto trx = t.makeTransaction({std::move(action)});
      trx.claims.push_back(claimNaming(t, service, key.data));
      return f.push(trx, f.sign(trx, priv));
   };
   auto byActive = [&](AccountNumber service, Action action)
   { return signedBy(activePriv, active, service, std::move(action)); };
   auto byOwner = [&](AccountNumber service, Action action)
   { return signedBy(ownerPriv, owner, service, std::move(action)); };
   auto nop = [&] { return Action{.sender = bob, .service = AccountNumber{"nop"}}; };
   transactor<AuthSig> authSig{bob, AuthSig::service};

   // The two verifiers of the curve hold two codes: what is stored tells
   // them apart.
   const Checksum256 r1  = hashOf(t, VerifyR1::service);
   const Checksum256 br1 = hashOf(t, VerifyBr1::service);
   REQUIRE(r1 != br1);

   // The hash of the default verifier's code is stored with each key of a
   // new account.
   CHECK(stored().owner.hash() == r1);
   CHECK(stored().active.hash() == r1);
   CHECK(stored().active.key == active);
   CHECK(byActive(VerifyR1::service, nop()).succeeded());
   // The other allowed verifier checks the signature and finds it good, but
   // it is not the one stored with the key.
   CHECK(byActive(VerifyBr1::service, nop()).failed("Authorization for"));

   SECTION("choosing the second verifier for the active key")
   {
      REQUIRE(byOwner(VerifyR1::service, authSig.setActive(KeySpec{active, 5, VerifyBr1::service}))
                  .succeeded());
      CHECK(stored().active.hash() == br1);
      CHECK(stored().active.key == active);
      CHECK(stored().active.seq == 5);
      // The owner key is as it was.
      CHECK(stored().owner.hash() == r1);

      CHECK(byActive(VerifyBr1::service, nop()).succeeded());
      // The default verifier's claims are now refused, though the signature is good.
      CHECK(byActive(VerifyR1::service, nop()).failed("Authorization for"));
      CHECK(byActive(VerifyK1::service, nop()).failed("unsupported public key"));
      CHECK(byOwner(VerifyR1::service, nop()).succeeded());
      CHECK(byOwner(VerifyBr1::service, nop()).failed("Authorization for"));

      // Back to the default
      REQUIRE(byOwner(VerifyR1::service, authSig.setActive(KeySpec::of(active))).succeeded());
      CHECK(stored().active.hash() == r1);
      CHECK(byActive(VerifyR1::service, nop()).succeeded());
      CHECK(byActive(VerifyBr1::service, nop()).failed("Authorization for"));
   }
   SECTION("a verifier that is not allowed for the key")
   {
      const char* notAllowed = "verifier is not allowed for this type of key";
      auto        with       = [&](AccountNumber verifier, const SubjectPublicKeyInfo& key)
      { return byOwner(VerifyR1::service, authSig.setActive(KeySpec{key, 0, verifier})); };
      // The other curve's verifier
      CHECK(with(VerifyK1::service, active).failed(notAllowed));
      // A service that is not a verifier
      CHECK(with(AuthSig::service, active).failed(notAllowed));
      CHECK(with(AccountNumber{}, active).failed(notAllowed));
      // A verify service that runs an allowed verifier's code under another name
      auto copy = AccountNumber{"copycopy"};
      t.addService(copy, "VerifyBr1.wasm", CodeRow::isVerify);
      CHECK(with(copy, active).failed(notAllowed));

      // A secp256k1 key has one verifier.
      auto k1 = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256k1"));
      CHECK(with(VerifyBr1::service, k1).failed(notAllowed));
      CHECK(with(VerifyR1::service, k1).failed(notAllowed));
      // A key nothing verifies
      auto bad = active;
      bad.data.push_back(0);
      CHECK(with(VerifyBr1::service, bad).failed("unsupported public key"));

      // Nothing changed.
      CHECK(stored().active.hash() == r1);
      CHECK(stored().active.key == active);
      CHECK(byActive(VerifyR1::service, nop()).succeeded());
   }
}

TEST_CASE("auth-sig: only keys that have a verifier are stored")
{
   using SystemService::AuthSig::AuthSig;
   using SystemService::AuthSig::KeySpec;
   Fixture f;
   auto&   t       = f.t;
   auto    authSig = t.from(f.alice).to<AuthSig>();

   SECTION("every encoding the verifiers accept, with every allowed verifier")
   {
      for (auto target : targets())
      {
         INFO(target.name());
         auto priv = PrivateKeyInfo::create(target.group);
         auto key  = getSubjectPublicKeyInfo(priv).data;
         for (const Bytes& encoded : {key, compressed(key)})
         {
            INFO("key size " << encoded.size());
            // The default verifier is stored when none is named.
            KeySpec spec{SubjectPublicKeyInfo{encoded}, 0, {}};
            if (target.service != verifierFor(target.type))
               spec.verifier = target.service;
            REQUIRE(authSig.setKeys(spec, spec).succeeded());
            REQUIRE(t.from(f.alice)
                        .to<SystemService::Accounts>()
                        .setAuthServ(AuthSig::service)
                        .succeeded());
            // The account is usable with that key
            auto trx = f.transaction(encoded, target.service);
            CHECK(f.push(trx, f.sign(trx, priv)).succeeded());
            // and with no other.
            auto otherPriv = PrivateKeyInfo::create(target.group);
            auto bad = f.transaction(getSubjectPublicKeyInfo(otherPriv).data, target.service);
            CHECK(f.push(bad, f.sign(bad, otherPriv)).failed("Authorization for"));
            // Back to no signature for the next round.
            auto restore = t.makeTransaction(
                {transactor<SystemService::Accounts>{f.alice, SystemService::Accounts::service}
                     .setAuthServ(AccountNumber{"auth-any"})});
            restore.claims.push_back(claimNaming(t, target.service, encoded));
            REQUIRE(f.push(restore, f.sign(restore, priv)).succeeded());
         }
      }
   }
   SECTION("keys that nothing can verify")
   {
      auto good = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256r1")).data;

      // secp521r1's identifier in the shape of a P-384 key: well formed,
      // but no verifier
      Bytes noVerifier = {0x30, 0x76, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
                          0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23, 0x03, 0x62, 0x00, 0x04};
      noVerifier.resize(120, 0x11);
      // P-384's identifier with a point of a 256-bit curve's size
      Bytes p384Small = {0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
                         0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22, 0x03, 0x42, 0x00, 0x04};
      p384Small.resize(88, 0x11);

      auto otherCurve = good;
      otherCurve[22] ^= 1;
      auto trailing = good;
      trailing.push_back(0);
      auto unusedBits                    = good;
      unusedBits[unusedBits.size() - 66] = 1;

      auto ok = KeySpec::of(SubjectPublicKeyInfo{good});
      int  n  = 0;
      for (const Bytes& key :
           {noVerifier, p384Small, otherCurve, trailing, unusedBits, Bytes{}, Bytes{0x30, 0x00}})
      {
         INFO("key " << n++ << ", size " << key.size());
         auto bad = KeySpec::of(SubjectPublicKeyInfo{key});
         // As the owner key and as the active key
         CHECK(authSig.setKeys(bad, ok).failed("unsupported public key"));
         t.startBlock(0);
         CHECK(authSig.setKeys(ok, bad).failed("unsupported public key"));
         t.startBlock(0);
         CHECK(authSig.setKeys(KeySpec{SubjectPublicKeyInfo{key}, 0, VerifyR1::service}, ok)
                   .failed("unsupported public key"));
         t.startBlock(0);
         CHECK(authSig.newAccount(AccountNumber{"carolcarol"}, bad, ok, std::nullopt)
                   .failed("unsupported public key"));
         t.startBlock(0);
         CHECK(authSig.newAccount(AccountNumber{"carolcarol"}, ok, bad, std::nullopt)
                   .failed("unsupported public key"));
         t.startBlock(0);
      }
      CHECK(authSig.newAccount(AccountNumber{"carolcarol"}, ok, ok, std::nullopt).succeeded());
   }
}

// P-384 is a key type a chain has only if it installs VerifyP384
// (gofractally/psibase#2554): no package names that one as a dependency, and
// the tester's default chain is without it.
TEST_CASE("auth-sig: a P-384 key is an account key on a chain that has verify-384")
{
   using SystemService::AuthSig::AuthSig;
   using SystemService::AuthSig::KeySpec;
   auto packages = DefaultTestChain::defaultPackages();
   packages.push_back("VerifyP384");
   Fixture f{packages};
   auto&   t       = f.t;
   auto    authSig = t.from(f.alice).to<AuthSig>();
   {
      auto code = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::p384));
      REQUIRE(code.has_value());
      REQUIRE((code->flags & CodeRow::isVerify) != 0);
   }

   // (The key is stored as it is given, in either form of its point; a
   // claim must name it byte for byte.)
   auto r1 = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256r1")).data;
   auto ok = KeySpec::of(SubjectPublicKeyInfo{r1});
   int  n  = 0;
   for (const Bytes& key : {p384Compressed(), p384Uncompressed()})
   {
      INFO("key size " << key.size());
      auto p384 = KeySpec::of(SubjectPublicKeyInfo{key});
      // Under a verifier of another curve it is refused where it is set
      for (auto other : {VerifyK1::service, VerifyR1::service, VerifyBr1::service})
      {
         CHECK(authSig.setKeys(KeySpec{SubjectPublicKeyInfo{key}, 0, other}, ok)
                   .failed("verifier is not allowed for this type of key"));
         t.startBlock(0);
      }
      // and a key of another curve under P-384's verifier
      CHECK(authSig.setKeys(KeySpec{SubjectPublicKeyInfo{r1}, 0, verifier::p384}, ok)
                .failed("verifier is not allowed for this type of key"));
      t.startBlock(0);
      // As the owner key, as the active key, and with the verifier named
      auto name = AccountNumber{n++ == 0 ? "p384small1" : "p384large1"};
      CHECK(authSig.newAccount(name, p384, ok, std::nullopt).succeeded());
      t.startBlock(0);
      CHECK(authSig.setKeys(p384, p384).succeeded());
      t.startBlock(0);
      CHECK(authSig.setKeys(ok, KeySpec{SubjectPublicKeyInfo{key}, 0, verifier::p384})
                .succeeded());
      t.startBlock(0);
   }
}

// FAULT: auth-sig storing a key by the table of verifiers alone, without
// asking whether the chain has the verify service: the account could then
// never sign. Also: a default chain that has verify-384 after all.
TEST_CASE("auth-sig: a key whose verify service the chain does not have is refused")
{
   using SystemService::AuthSig::AuthSig;
   using SystemService::AuthSig::KeySpec;
   Fixture f;
   auto&   t       = f.t;
   auto    authSig = t.from(f.alice).to<AuthSig>();

   // The tester's default chain: every verifier of the 256-bit curves, and
   // no verify-384, neither code nor account.
   for (auto service : {VerifyK1::service, VerifyR1::service, VerifyBr1::service})
      CHECK(t.kvGet<CodeRow>(CodeRow::db, codeKey(service)).has_value());
   CHECK(!t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::p384)).has_value());
   CHECK(!t.from(f.alice).to<SystemService::Accounts>().exists(verifier::p384).returnVal());

   const char* refusal = "this chain has no verify-384 service: P-384 keys cannot be used here";
   auto        k1      = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256k1")).data;
   auto        ok      = KeySpec::of(SubjectPublicKeyInfo{k1});
   for (const Bytes& key : {p384Compressed(), p384Uncompressed()})
   {
      INFO("key size " << key.size());
      auto p384 = KeySpec::of(SubjectPublicKeyInfo{key});
      // As the owner key, as the active key, with the verifier named, and
      // for a new account
      CHECK(authSig.setKeys(p384, ok).failed(refusal));
      t.startBlock(0);
      CHECK(authSig.setKeys(ok, p384).failed(refusal));
      t.startBlock(0);
      CHECK(authSig.setKeys(ok, KeySpec{SubjectPublicKeyInfo{key}, 0, verifier::p384})
                .failed(refusal));
      t.startBlock(0);
      CHECK(authSig.newAccount(AccountNumber{"p384none1"}, p384, ok, std::nullopt)
                .failed(refusal));
      t.startBlock(0);
      CHECK(authSig.newAccount(AccountNumber{"p384none1"}, ok, p384, std::nullopt)
                .failed(refusal));
      t.startBlock(0);
   }
   // A key of a type the chain verifies is stored as before
   CHECK(authSig.setKeys(ok, ok).succeeded());
   t.startBlock(0);
   CHECK(authSig.newAccount(AccountNumber{"k1account1"}, ok, ok, std::nullopt).succeeded());
}
