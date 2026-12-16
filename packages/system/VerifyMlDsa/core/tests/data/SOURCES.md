Published test vectors. The files are stored compressed (`<name>.json.gz`,
made with `gzip -9 -n`); the tests decompress them. The hashes below are of
the ORIGINAL, uncompressed files.

- `acvp_ml_dsa_sigver_fips204.json`: from NIST's ACVP server,
  https://github.com/usnistgov/ACVP-Server,
  `gen-val/json-files/ML-DSA-sigVer-FIPS204/internalProjection.json` at
  commit c719d09ba78c58c8a2083f0967c23fafb2e088bc (SHA-256 of that file
  4854f7925098fab1a5d934ad9d18c7173588257fded326749977630d5fe9173a).
  REDUCED, values unchanged: the four groups for ML-DSA-44 and ML-DSA-65
  with the external interface (tgId 1 to 4: "pure" and "preHash"), and of
  each case the fields tcId, testPassed, reason, pk, message, context,
  hashAlg and signature. Left out: ML-DSA-87, the internal interface and
  external mu (which this verifier does not have), and the secret keys.
  SHA-256 of the reduced file, uncompressed:
  bfa88ad23c4359f559aaf39b6616bd9681807e7ebf69f92181a91b014313cf81.
- `mldsa_44_verify_test.json`, `mldsa_65_verify_test.json`: Project
  Wycheproof, https://github.com/C2SP/wycheproof, `testvectors_v1/`, at
  commit cb2308fa39a7451e03405ef4796d62dc9924d82d (Apache-2.0), as
  published. SHA-256
  f70759c95146ff3057ae9708438f6e8d25ba822e3af11d2e87bb20d9a9c39d0e and
  1ca235f61928421a173a171780beb00264ae9155dc33c52a11e1766cc7979034.

To make a Wycheproof `.json.gz` again: fetch the file from the repository at
the commit named, check its SHA-256 against the one above
(`shasum -a 256 <file>`), then `gzip -9 -n <file>`. To make the ACVP one
again: fetch `internalProjection.json` at the commit named, check its
SHA-256, and write, with Python's `json.dump(..., indent=1)`, the file's
top-level members with `testGroups` holding only the groups whose
`parameterSet` is ML-DSA-44 or ML-DSA-65, whose `signatureInterface` is
`external` and whose `externalMu` is false, each with its own members and
of each of its tests the eight fields listed above, in that order; the
result has the reduced file's SHA-256; then `gzip -9 -n`. To check a stored
file: `gzip -dc <file>.gz | shasum -a 256`.
