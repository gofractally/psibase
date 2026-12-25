# Service API documentation in PsiDE

## Read an API

In **Application** view, open an account’s **API** and search for a member. Expand an action to read its signature, select a type to inspect it, or choose **Read full documentation**. **Queries** describe service requests. **Live queries** describe the client plugin’s local view.

**What does `@tokens.setHalves` do?** A live token’s issuer can tell wallets which two tokens a pool share represents. For example, `setHalves(42, 1, 2)` lets a wallet draw token 42 using tokens 1 and 2. Both records must exist when set and all three IDs must differ. Call `setHalves(42, 0, 0)` to clear the pair. Transfers ignore this display hint. It guarantees neither backing nor redemption.

## Write a reference

1. Build the project. Under **Services**, open the account’s **API docs** to check the compiled names and types.
2. Add structured comments to the selected Rust or C++ source. For longer prose, use **+ Write docs**, **Preview** and **Save documentation**. Use **+ Add note** on another account to keep project notes separate from the SDK reference.
3. Rebuild to regenerate the documentation. Verify with the same SDK. The public source snapshot includes all saved notes. Keep secrets out of them.

### Example for `@tokens.setState`

A Tokens author could use this block in either language. The semantic enum `DepositPolicy` explains the values of `state` while preserving its compiled `u8` type.

```rust
/// @action setState
/// @brief Choose how future deposits from other accounts reach your balance.
/// @param token_id ID of a live token you have accepted.
/// @label token_id TokenId
/// @param state Policy for incoming deposits of this token.
/// @label state DepositPolicy
/// @value state 0 Ask Wait for the recipient to accept each deposit. This is the default.
/// @value state 1 Accept Credit immediately unless the sender requests a wait.
/// @value state 2 Reject Refuse the deposit even if it would otherwise wait.
/// @auth The sender must have accepted this token and can change only their own policy.
/// @emits StateSet goes only to the sender when the policy changes.
/// @example setState(1, 1)
```

Existing holdings and pending transfers stay unchanged. Self-transfers and funds returned to a former trustee always land.

## Comment grammar

Use one contiguous `///` or `//!` group, or one `/** … */` or `/*! … */` block per symbol. [annotations.mjs](annotations.mjs) scans selected files for explicit `@action` and `@type` comments. It never follows imports or infers names. Use the exact, case-sensitive public ABI name.

| Tag | Meaning |
| --- | --- |
| `@action NAME` or `@type NAME` | Select one action or named schema type. |
| `@brief TEXT` | Override the introductory prose used as the summary. |
| `@param NAME TEXT` | Describe each action argument exactly once. |
| `@field NAME TEXT` | Describe a field of a named type. Partial field coverage is allowed. |
| `@label NAME TYPE` | Give a documented parameter or field a semantic name. |
| `@value NAME DECIMAL SYMBOL TEXT` | Define a labeled integer’s symbolic value and meaning. |
| `@auth TEXT`, `@return TEXT`, `@emits TEXT`, `@example TEXT` | Explain authority, result, notifications and usage. Only `@emits` may repeat among these tags. |

Start tags on separate lines outside Markdown code fences. Continuation lines belong to the preceding tag. Examples preserve line breaks and relative indentation. Names follow `[A-Za-z_][A-Za-z0-9_]*`. Type names and labels also allow `::` qualification.

Use decimal integers without leading zeros or a plus sign. Each number and symbol must be unique within its list. Values must fit the compiled signed or unsigned integer width. Reusing an enum label requires identical wire types, values, symbols and descriptions. Enum names cannot collide with named ABI types.

## Generated files and verification

PsiDE compares the linked Wasm’s embedded `service.schema.json` byte for byte with the extracted schema. [schema-docs.mjs](schema-docs.mjs) checks names and values against that schema and emits a sibling file only for documented services.

| Build input | Schema | Documentation when present |
| --- | --- | --- |
| `server/tickets.wasm` | `schema/tickets.json` | `schema/tickets.docs.json` |
| `server/tickets+1.wasm` | `schema/tickets-rpc.json` | `schema/tickets-rpc.docs.json` |
| `server/verify-tkt.wasm` | `schema/verify-tkt.json` | `schema/verify-tkt.docs.json` |
| Rust or C++ artifact declaring a `schemas` directory | `<schemas>/service.schema.json` | `<schemas>/service.schema.docs.json` |

For artifacts, the declared source supplies the comments. For the Tickets profile, PsiDE reads matching service, query, verifier and shared type components. Markdown under `docs/api/<account>/actions/<name>.md` or `docs/api/<account>/types/<name>.md` can supplement or independently document a schema member. An optional `Service/` directory before the filename is accepted. Other notes stay in source.

The UTF-8 JSON file has a 1 MiB limit. Its `format` is `psibase.api-docs`, its `version` is `1`, and `service` names the account. `schemaSha256` covers the exact schema bytes, including whitespace.

- `actions` and `types` map names to records. Annotations supply `origin`, `description`, `params` in ABI order and optional `auth`, `returns`, `emits` and `example`. Markdown supplies `document` and `documentation`.
- Each parameter carries `name`, `description`, its compiled `type` and optional `label`. An `enum` points into `enums`, where each entry stores the wire `type` and numerically sorted `values`. Decimal values are strings to preserve full precision.

`readDocs` checks the format, version, account and schema digest. A matching digest establishes which interface the prose describes. Review the implementation and tests for authorization, effects and business rules. Verification rebuilds generated files from source. Treat descriptions and examples as untrusted text.

## Where the SDK reference comes from

`prepare-accounts.mjs` checks package hashes against the mirror index and reads published service schemas, UI events and query SDL without running services. It enriches `sdk/accounts.json` from the matching checkout’s Rust and C++ comments, the Tokens handbook at `packages/user/Tokens/docs/tokens.md` and selected NFT implementation summaries. The deposit choices come from the Tokens core `State` enum and are checked against the handbook. Member origins identify source files or package entries.

`prepare-client-api.mjs` builds `sdk/client-api.json` separately from reviewed, digest-pinned plugins, interface declarations and live query schemas. The browser reads these catalogs offline. It need not execute a dependency to display its reference.

The AI catalog describes the JSON request and response envelopes alongside the compiled string signatures. Application plugins can call `status`, `submit`, `poll`, `cancel` and `infer`. The remaining methods administer the AI connection and require AI’s own view. PsiDE’s corresponding methods are restricted to its editor.

When preparing an SDK, place the reviewed PsiDE client at `client/client-plugin.wasm`. The default AI input is `build/target-plugin/wasm32-wasip1/release/ai_client_plugin.wasm` under the Psibase checkout. Set `PSIDE_AI_PLUGIN` to select another local build path. Both inputs must match the SHA-256 pins in `prepare-client-api.lock.json` before the tool reads their schemas. Run `node prepare-client-api.mjs /path/to/psibase` and `node --test test/client-api.test.mjs` from the prepared SDK directory.
