# Conformance tests

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md) / [Terminal sign-in through the browser](handoff.md)

**Conformance and the test vector.** The suite is one RFC 9180 prints test vectors for
(Appendix A.3.1, "DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-128-GCM", base mode). clpsi's
HPKE is written out over P-256, HMAC-SHA-256 and AES-GCM, and a unit test
(`hpke_is_rfc_9180s_by_its_appendix_a_3_1` in `rust/clpsi/src/handoff.rs`) holds every step to
the published numbers: DeriveKeyPair for both key pairs, the encapsulated key and the shared
secret from both sides, the key schedule (context, secret, key, base nonce, exporter secret),
the encryptions with sequence numbers 0, 1, 2, 4, 255 and 256 with their associated data, and
the exported values. The Python stand-in checks itself against the same appendix
(`cli_login_page.py --rfc`). The page's JavaScript should be held to the appendix the same
way, and then to this vector of the sign-in itself (`rust/clpsi/tests/cli-login-vector.txt`,
printed by `cli_login_page.py --vector`; a test holds clpsi's Rust to the same bytes):

```
suite     DHKEM(P-256, HKDF-SHA256) / HKDF-SHA256 / AES-128-GCM, base mode (0x0010 / 0x0001 / 0x0001)
recipient (one-time) private key  1111111111111111111111111111111111111111111111111111111111111111
k    BAIX5hfwtkQ5KCePlpmeaaI6TywVK99tbN9m5bgCgtTtGUp968uXcS0t2jyoWqh2Wlb0X8dYWZZS8ol8ZTBuV5Q
n    AAECAwQFBgcICQoLDA0ODw          (nonce 000102030405060708090a0b0c0d0e0f)
port 49152
machine laptop.local
account alice
code G5WA-4WR3-7J6H
info 7073696261736520636c692d6c6f67696e207632000102030405060708090a0b0c0d0e0f
ephemeral private key             2222222222222222222222222222222222222222222222222222222222222222
plaintext {"v":3,"chain":"c0ffee","account":"alice","keyType":"secp256k1","privateKey":"KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn","expires":2000000000,"secret":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}
b    BNZak5d8qj0bCBhS_1ennkZfFmBXcwS66tUF3TpIWJzzUBheiVNy32Ih6joTdVfkc_3bZ1XwW9UHw8Uz_OnJEoWPqnaQTXug
     pKHUUuJWcr9SCLWWnnbeaATswKtqfvrl7_zjpiHAYU6kt8zTFsR69aDr4CFpMW8zOhSW4SctNDO9ddmjG5-2H8kl2kgzlX1e
     is_Xdb85oBnKA8fd4IrmHfaDMqEriujVKjyktK0vZ3tcYpr1RE4-YhXn6CPr4o_cH4a7CUEbGgm562GRYJOU1B-1WGHNL94o
     96CcYBe9sdCYEHGLkFWTqyU4RHGD6dbzcfstYQxsFVaOjbBLr7Nsqesm_fpcK-aGvpLrq2iOSmrVQ7i8w9X28Ht1i46EWUDE
     QcuYQ-oCX5rvd_KIw2GBX_wMjrSK7A
     (one line; `sealed` in the file is the same bytes in hex; the ephemeral key is random in use)

```

## Testing the page

- `rust/clpsi/tests/cli_login_page.py`: the page's part with Python's standard library only
  (P-256, HKDF, AES-GCM, the code, the POST): a reference to compare JavaScript against, and
  the stand-in `wallet_test.py` uses. `--rfc` checks it against RFC 9180's appendix A.3.1;
  `--vector` prints the vector above.
- `CLPSI_TEST_SIGN_IN=1 clpsi sign-in --test-key <file> --port <n> --account <name>
[--machine <name>] [--nonce <N>] [--chain <id>] [--root <host>] --json`: the REAL listener and unsealing with a GIVEN one-time key (a PKCS #8
  PEM file or 64 hex digits) and port. It prints one JSON line with the link and the code,
  then one with the record that arrived (`chain`, `account`, `keyType`, `publicKey` of the
  private key, `expires`) or why it was refused; it answers the tab as the real one does. It
  touches no vault and no node, and refuses to run without the environment variable.
