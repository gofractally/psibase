Published test vectors, as they were published (nothing edited). The JSON
files are stored compressed (`<name>.json.gz`, made with `gzip -9 -n`); the
tests decompress them. The hashes below are of the ORIGINAL, uncompressed
files.

- `ecdsa_secp384r1_sha384_p1363_test.json`, `ecdsa_secp384r1_sha384_test.json`:
  Project Wycheproof, https://github.com/C2SP/wycheproof, `testvectors_v1/`,
  at commit cb2308fa39a7451e03405ef4796d62dc9924d82d (Apache-2.0).
  SHA-256 e27344bf6daae75fa19663620883809f91c79fc4b4420eff9eae8036b34476be
  and 8a5b3ae1760975143414811f13588c24d951d9d8c904195087ba327591dfe9cc.
- `nist_cavp_sigver_p384_sha384.rsp` (not compressed): the block
  `[P-384,SHA-384]` (15 cases) of `SigVer.rsp` in NIST CAVP's FIPS 186-4
  ECDSA vectors,
  https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/dss/186-4ecdsatestvectors.zip
  (SHA-256 of the archive
  fe47cc92b4cee418236125c9ffbcd9bb01c8c34e74a4ba195d954bcb72824752), with the
  carriage returns removed.

To make a `.json.gz` again: fetch the file from the repository at the commit
named, check its SHA-256 against the one above (`shasum -a 256 <file>`), then
`gzip -9 -n <file>`. To check a stored one: `gzip -dc <file>.gz | shasum -a 256`.
