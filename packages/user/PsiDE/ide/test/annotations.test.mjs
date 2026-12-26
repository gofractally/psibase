import { test } from "node:test";
import assert from "node:assert/strict";
import { annotations } from "../annotations.mjs";

const rust = (source) => annotations(source, "rust", "services/tokens.rs");
const cpp = (source) => annotations(source, "cpp", "Token.hpp");

test("Rust opt-in comments bind an exact ABI action, label and decimal values", () => {
  const text = `impl Tokens {
    /// Set a token's
    /// deposit policy.
    /// @action setState
    /// @param token_id The token to update.
    /// @label state DepositPolicy
    /// @value state 0 Ask Ask before accepting.
    /// @param state The new policy.
    /// @value state 1 Allow Accept transfers.
    /// @auth Requires the account owner.
    /// @emits changed
    /// @emits policySet
    /// @return The previous state.
    /// @example
    ///   setState({
    ///     token_id: 5, state: 0
    ///   })
    fn set_state() {}
}`;
  const expected = [
    {
      kind: "action",
      name: "setState",
      description: "Set a token's deposit policy.",
      origin: "services/tokens.rs#L4",
      params: [
        { name: "token_id", description: "The token to update." },
        {
          name: "state",
          description: "The new policy.",
          label: "DepositPolicy",
          values: [
            { value: "0", name: "Ask", description: "Ask before accepting." },
            { value: "1", name: "Allow", description: "Accept transfers." },
          ],
        },
      ],
      auth: "Requires the account owner.",
      emits: "changed\npolicySet",
      returns: "The previous state.",
      example: "setState({\n  token_id: 5, state: 0\n})",
    },
  ];
  assert.deepEqual(rust(text), expected);
  assert.deepEqual(rust(text.replaceAll("\n", "\r\n")), expected);
});

test("type fields use the same labels and preserve full-width signed values", () => {
  const src = `/**
 * Preamble.
 * @brief Where to send a token.
 * @type Address
 * @field account Target account.
 * @field kind How to route.
 * @label kind Route
 * @value kind -1 Default Default destination.
 * @value kind 18446744073709551615 All All destinations.
 */
struct Address {};`;
  assert.deepEqual(cpp(src), [
    {
      kind: "type",
      name: "Address",
      description: "Where to send a token.",
      origin: "Token.hpp#L4",
      params: [
        { name: "account", description: "Target account." },
        {
          name: "kind",
          description: "How to route.",
          label: "Route",
          values: [
            {
              value: "-1",
              name: "Default",
              description: "Default destination.",
            },
            {
              value: "18446744073709551615",
              name: "All",
              description: "All destinations.",
            },
          ],
        },
      ],
    },
  ]);
});

test("Rust strings, lifetimes, macros, nested comments and fenced documentation are not annotations", () => {
  const src = [
    "fn read<'a>(x: &'a str) {",
    'let _ = "escaped \\" /// @action wrong";',
    'let _ = br##"a "#\n/// @action wrong\n"##;',
    'let _ = r#"/** @action wrong */"#;',
    "let _ = '\\'';",
    "/* /// @type wrong /* inner */ /** @type wrong */ */",
    "// @action wrong",
    "//// @action wrong",
    "/// Plain docs: @action wrong",
    "/// ```rust",
    "/// @action wrong",
    "/// ```",
    "/// @unsupported does not opt in.",
    "fn untouched() {}",
    "/// Real action.",
    "/// @action read",
    "/// @example",
    "/// ```text",
    "/// @not_a_tag here",
    "/// ```",
    "}",
  ].join("\n");
  const [row, ...other] = rust(src);
  assert.deepEqual(other, []);
  assert.equal(row.name, "read");
  assert.equal(row.description, "Real action.");
  assert.equal(row.example, "```text\n@not_a_tag here\n```");
  assert.equal(row.origin, "services/tokens.rs#L18");
});

test("C++ skips escaped characters, raw strings, numeric separators and ordinary comments", () => {
  const src = [
    'auto a = u8R"TAG(quoted " and',
    "/// @type Bogus",
    ')TAG";',
    'const char* s = "\\" /** @type Bogus */";',
    "auto c = '\\'';",
    "auto i = 8'000; auto j = 0xAA'FF;",
    "// ordinary continuation \\",
    "/// @action wrong",
    "/* @type Bogus */",
    "/** @type Asset */",
    "struct Asset {};",
    "//! Read an asset.",
    "//! @action get",
    "void get();",
  ].join("\n");
  assert.deepEqual(
    cpp(src).map((r) => [r.name, r.origin]),
    [
      ["Asset", "Token.hpp#L10"],
      ["get", "Token.hpp#L13"],
    ],
  );
  assert.deepEqual(cpp("/** @param x ordinary */\n// @action foo\n"), []);
});

test("malformed annotations fail with a source location instead of dropping metadata", () => {
  for (const invalid of [
    "@typo ignored",
    "@param wrong",
    "@field x wrong kind",
    "@value missing 0 Ask orphan",
    "@label missing Enum",
    "@param state A\n@param state B",
    "@param x Description\n@value x 1 One A\n@value x 1 Two B",
    "@param x Description\n@value x 0 Zero A\n@value x 1 Zero B",
    "@param x Description\n@label x A\n@label x B",
    "@return A\n@return B",
    "@type Other",
  ])
    assert.throws(
      () =>
        rust("/// @action issue\n/// " + invalid.replaceAll("\n", "\n/// ")),
      /services\/tokens\.rs#L\d+ @/,
    );
  assert.throws(() => rust("/// @unknown\n/// @action foo"), /#L1 @unknown/);
  assert.throws(
    () => cpp("/** @action foo */\n/** @action foo */"),
    /#L2 duplicate/,
  );
  assert.throws(() => rust("/// @action"), /#L1/);
  assert.throws(() => cpp("/** @action setState"), /unterminated/);
  assert.throws(() => annotations("", "js", "file"), TypeError);
});
