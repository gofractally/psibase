# Choose your key type (mock) — gofractally/psibase#2554

**Mock — proposed, nothing here is on a chain.** Home → Settings (the real full-frame Settings look) → a new section
"Account & keys": one card per kind of key, the one in use marked "In use", one button "Apply", enabled only when
another card is chosen. Apply = ONE passkey use and ONE transaction; then "Saved" and the new card is in use. Nothing
to type, copy or format. Same root secret; only the key the account shows to the network changes.

## Rebuild and walk

    PATH=/opt/homebrew/opt/node@22/bin:$PATH node build.mjs [out-dir]     # milliseconds; default ./dist; open dist/index.html
    node walk.mjs [built-dir] [shots-dir]                                 # headless Chromium over file://, both sizes, pictures
    PLANT=apply node walk.mjs                                             # planted fault (Apply sends nothing): red

`build.mjs` copies Home's real `dock.css` and `roles.css` in unchanged (Settings' styles are in `dock.css`), adds one
generated rule for the mock's Dark / Auto / Light switch, then `src/` (`hooks.js`, `ui.js`, `mock.css`, `index.html`).

## The hook interface (`src/hooks.js`)

```
KeyHooks {
  types()                 [{ id, tech, bytes, verifier, built, experimental }]   in the order offered
  inUse(person)           id of the type in use
  apply(person, typeId)   person → auth-sig::setKey(<chosen type's key, from the same secret>), signed with the key in use
                          → { ok: true, tx } | { ok: false, why }       (why: a sentence a person can read)
  pretendAllBuilt(on)  fuelLow(on)                                      the mock's own switches
  state()  last()  log()  reset()
}
```

Proposed state row (Details, before → after): `auth-sig { account, verifier, type, keyFingerprint }`.

| card | technical name | signature per transaction | verifier (proposed) | choosable in the mock |
| --- | --- | --- | --- | --- |
| 1 | secp256k1 | 64 bytes | verify-sig | yes (in use at the start) |
| 2 | P-256 | 64 bytes | verify-sig | yes |
| 3 | P-384 | 96 bytes (1.5×) | verify-p384 | yes |
| 4 | ML-DSA-44 | 2,420 bytes (38×) | verify-mldsa | "Not available yet" unless "Pretend all are built" |
| 5 | ML-DSA-65 | 3,309 bytes (52×) | verify-mldsa | same |
| 6 | FN-DSA-512 (Falcon) | 666 bytes (10×) | verify-falcon | same; says "experimental" on its face |

## Two naming options (switch "Names: A / B" in the mock's strip)

| | A (as relayed) | B (no jargon at all) |
| --- | --- | --- |
| secp256k1 | Standard | Everyday |
| P-256 | Standard, passkey-style | Everyday, device-style |
| P-384 | Stronger | Extra strong |
| ML-DSA-44 | Quantum-safe | Future-proof |
| ML-DSA-65 | Quantum-safe, stronger | Future-proof, extra strong |
| FN-DSA-512 | Quantum-safe, compact (experimental) | Future-proof, small (experimental) |

A says what the key is for those who have heard the word "quantum"; B says only why a person would pick it. A third
thought, not drawn: since cards 1 and 2 cost the same and differ in nothing a person can feel, show ONE "Standard" card
and let the network pick which of the two it is.

## Decisions made here

- **In a role** (alice as shop-2026) the section draws NO cards: "shop-2026 has no key of its own. You act as
  shop-2026 with your own key", and one button "Return to @alice-2026". (Chosen over leaving the section out: a
  person who looks for it in a role is told where it is.)
- **Too little fuel** is said BEFORE the passkey is asked for, so a passkey use is never spent on a refusal: "You
  don't have enough fuel to change your key. Get resources, then try again. Nothing was changed."
- **A type that is not built** is drawn greyed, dashed, "Not available yet", its radio disabled; the store refuses it
  too. Its Details still open (the cost is honest either way).
- **Cost on the face**, in a person's words, relative to the first card: "Each thing you sign is about 38× larger, so
  it costs more fuel every time." No byte counts, curve or verifier names on a face (the walk checks); they are
  behind each card's own Details, with "Your sign-in and your secret do not change; only the key your account shows
  to the network changes. You can switch back at any time."
- **Apply** keeps to the foot of the stage so it is in reach under six cards.
- Switching back gives the first key again (same secret, same type → same key); the walk checks the fingerprint.

## What is faked

The passkey (a stand-in sheet), fuel (a switch), keys and fingerprints (a hash of name and type), the other Settings
sections (drawn, inert), the transaction.

## Questions this mock raises

1. **"38× larger signature" is not "38× the fuel".** The fuel a transaction costs also counts its body and the CPU to
   check it (ML-DSA verifies quickly, P-384 slowly). The card should say the measured fuel ratio once it is known.
2. **Signed with the OLD key — and if that key is the weak one?** Moving to a quantum-safe key is authorised by the
   classical key, so it protects only from the switch on. Is that said anywhere?
3. **Switching back** to a classical key from a quantum-safe one: free at any time (as drawn), or should it stop the
   person with a sentence?
4. **Other places that hold the old key**: sessions signed in on other devices, published keys others seal to, app
   keys, roles (shared accounts list members by account, so they should not care — confirm), a pending hand-over or
   proposal signed under the old key. Do any of them break at the switch?
5. **Other devices**: each derives the new type's key from the same passkey secret, so they need no new sign-in — if
   every device's vault already knows how to derive that type. A device with an older Home?
6. **One account, several keys?** The owner's words are "which type of key they want on their account": one at a
   time, as drawn. Is keeping a classical AND a quantum-safe key (either or both must sign) wanted later?
7. **Who decides "built"?** All pieces = the verify service on the chain, the vault's derivation, the signer in every
   client (web, clpsi). Is "Not available yet" per network (a chain row) or per device (this Home)?
8. **Experimental**: may a network's producers switch Falcon off after people chose it? What does such an account see?
9. **Cards 1 and 2** differ in nothing a person can feel. One card?
10. **Where it lives**: "Account & keys" is a new Settings section here; today the user menu has rows "Account &
    keys" and "Sign-in & security", and Settings has "Published keys". Three places with "keys" in the name.
