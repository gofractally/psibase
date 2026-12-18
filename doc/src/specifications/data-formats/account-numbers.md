# Account numbers

An account number is an unsigned 64-bit ID. Keep IDs as integers in storage and on the wire. In JavaScript use `bigint` or an exact string representation. Use the registered name in the UI.

| Bits | Meaning |
| --- | --- |
| 63 | 0 for an arithmetic code, 1 for a XXH64 (xxHash, seed 0) payload |
| 62–8 | 55 bits identifying the primary account |
| 7–0 | 0 for the primary, 1 through 255 for its numbered subaccounts |

For example, `alice` has ID `0x09178f0000000000`. The ID of `alice+255` is `0x09178f00000000ff`. Clearing the low byte always gives the primary ID, including for hashed accounts.

## Spelling

A primary name contains 1 to 24 ASCII characters from `a-z`, `0-9` and `-`. Hyphens must be internal and single. A subaccount appends `+` and its decimal number without leading zeros. The empty string denotes the null account with numeric ID 0. It cannot be registered. The single character `0` encodes to a nonzero ID.

Ordinary registration requires at least eight characters. The `x-` prefix is reserved for infrastructure. Creation policies can impose additional rules, including a leading letter for free signup. A numbered subaccount requires approval by its primary account.

## Converting between text and ID

The C++, Rust, JavaScript and Python implementations share a 798-byte first-order arithmetic model. Its 38 rows each have 38 four-bit frequency exponents followed by a two-byte little-endian total. Each frequency is two raised to its exponent. Symbol zero starts the context and ends the spelling. The other symbols in model order are `eaorintsldhmcuygbpkw-f12v0j3z9x47856q`.

The arithmetic encoder uses an inclusive 32-bit interval. It emits the final decision and deferred bits, then zero-pads on the right to 55 bits. The decoder accepts a direct payload only if its decoded name is canonical and re-encodes to the same payload. If a complete code does not fit, take the low 55 bits of PSIO's XXH64 (xxHash, seed 0) of the primary spelling, set bit 63 and append the subaccount byte. The calculation also works in compile-time constants.

Without a database, the diagnostic form of a hashed ID is `#` and 13 characters of lower-case base32 (`a-z`, `2-7`; the 64-bit primary ID big-endian, the first character its top 4 bits, each other character 5 bits), followed by the optional suffix. For example, `abcdefghijk+7` prints as `#m4jluihhxryaa+7`. This form round trips through the numeric parser. It is never a spelling for registration.

A direct ID whose payload is no spelling's code has the same form: `#asf4paaaaaaia` is `alice` with a nonzero padding bit, and `#aaaaaaaaaaaaa+5` is subaccount 5 of the null account. So every ID but 0 has text, and that text parses back to it. The parser refuses the hex form of a direct ID that has a spelling, and `#aaaaaaaaaaaaa` without a suffix: an ID has one context-free text form.

## Registration and lookup

The Accounts service stores the full primary spelling in every account row. The 128-bit field packs 24 base-38 digits from left to right. Characters in `-0123456789abcdefghijklmnopqrstuvwxyz` map to 1 through 37. Unused trailing digits are zero. Subaccounts use their parent's spelling and their own low byte.

A primary with a hashed ID must be created with `newNamed`, which takes the spelling and derives its ID. The numeric `newAccount` remains available for reversible names and numbered subaccounts. Initial services in the genesis code table must have reversible IDs. Registering a different spelling at an occupied ID fails even in an idempotent creation mode. XXH64 (xxHash, seed 0) is a fast identifier function. Authorization still uses the account's authentication service. When accepting a recipient by name, verify the exact spelling against the registered row before signing.

Registration enforces two uniqueness constraints in the same transaction. The numeric primary key must be vacant and an insert-only write must succeed for the spelling and subaccount key. An empty index value still reserves the spelling. An idempotent request succeeds only when the stored ID and full spelling match and the index entry exists with an empty value. Genesis uses the same two keys. A transaction failure rolls back both writes.

The reserved-name generator also checks the ID of each distinct spelling before writing its package. Installing the package creates the reservations on chain. Until installation a package file alone reserves nothing. A conflict stops the installation without transferring ownership. A fixed-width hash cannot guarantee unique IDs for arbitrary inputs, so a second spelling that hashes to an occupied ID is unavailable.

Numeric order has no alphabetical meaning. Service table 3, index 0, contains an empty value for each registered name. Each big-endian 16-bit word packs three base-38 digits, with only the final word padded. A subaccount adds a final word from 1 through 255. That sorts the children in numeric order immediately after their primary. A continuation word of a longer base is always at least 1,444. Prefix queries use a half-open interval of packed keys, including for prefixes that end inside a word.

The Accounts GraphQL query `accountsByPre` returns at most 100 accounts per page. `getAccount` and `getAccounts` return registered spellings. `accountNames` accepts up to 64 IDs in text form and returns the corresponding registered names or nulls in input order. Typed browser decoding batches unknown hashes and checks the returned spelling against the requested ID. Arbitrary text such as a memo is left alone.

Use the spelling index for prefix search and alphabetical pagination. An account ID range can skip matching names, including hashed names. Keep the cursor from the same index across pages. Sorting each page by display name cannot restore alphabetical order across the whole result.

Consensus orders producers by unsigned account ID. With this model the IDs of `a`, `b`, `c` and `d` sort as `a`, `d`, `c`, `b`. The BFT leader for term 1 in that set is `d`. All nodes must agree on numeric order when selecting leaders and checking confirmations.

## Changing the model

The source of truth is `rust/psibase_names/src/account-model.bin`. Run `python3 tools/account-model.py` after replacing the model and `python3 tools/account-model.py --check` to check the generated files. Changes to the model, symbol order, arithmetic termination, or hash can change IDs throughout the chain. Regenerate test vectors and rebuild all services, packages and clients together. A chain initialized with the old numeric layout requires a fresh genesis or an explicit state migration.
