# Dormant canonical SDK leaf

This standalone project compiles the actual SDK AccountNumber and MethodNumber
headers with maintained canonical PSIO. `PSIBASE_CANONICAL_PSIO=1` is private to
this consumer; the root SDK, packages and legacy include graph are not activated.
The old constructor/name algorithms are unchanged. Canonical namespace-scope
reflection retains the DWNC u64 binary/key representation, and only JSON text
presentation uses a PSIO text adapter. No binary adapter or codec is copied.

Configure with an explicit clean reviewed source override:

```
cmake -S tests/cmake/sdk-canonical -B build-canonical-sdk -G Ninja \
  -DFETCHCONTENT_SOURCE_DIR_PSIO=/absolute/qualified/psio \
  -DPSIBASE_CANONICAL_PSIO_EXPECTED_HEAD=<exact-reviewed-sha> \
  -DPSIBASE_LEGACY_SDK_ROOT=/absolute/unmodified/psibase
cmake --build build-canonical-sdk
ctest --test-dir build-canonical-sdk --output-on-failure
```

The independent old SDK oracle has its own executable/include tree. Twenty
actual-type rows compare name normalization, subaccounts, method/hash names,
JSON strings, sortable keys and legacy frac32 bytes. Canonical binary reads are
validated, and all shorter prefixes reject. The same consumer can be compiled
with actual SDK29, `-fno-exceptions`, `PSIO_EXCEPTIONS_ENABLED=0` and the private
SDK macro, then run with psizam psitest; its output must match the native oracle.

This is a preparation checkpoint. JSON roundtrips here consume trusted encoded
output: maintained `json::validate<T>` currently checks syntax rather than the
expected type. Wrong-type untrusted JSON ingress is explicitly not qualified.
The root SDK, installed SDK and arbitrary schema callers need their own closure;
this leaf proof is not a complete service/transaction/PSSZ migration.
