# Signing in to the terminal client through the browser

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

Accounts are made on the web with passkeys; a terminal gets the account's active key from the
browser where the account is. This section is the contract between `clpsi` (built:
`rust/clpsi/src/handoff.rs`, `signin.rs`) and the page `cli-login.html` (built:
`packages/user/Vault/ui/src/cli-login`; the supervisor's address of that name only sends the
visitor on to the vault's). The screen is the host's own: no app's view draws it.

The browser hands the terminal both the active key and the vault secret. A user can
end the terminal's access locally; remote revocation of the secret is an
[open question](work.md#terminal-access-and-revocation).

- [Record and delivery](delivery.md) — payload, sealing, listener and paste fallback.
- [Conformance tests](conformance.md) — test vector and tools for the page.

## Terminal setup

**What the terminal does.** It asks FIRST which account it is to act as (the person types the
name; the terminal takes no record for another). Then it makes a one-time P-256 key pair and a
16-byte nonce, listens on `127.0.0.1` (never `localhost`, never `::1`, never another address)
on a port from 1024 to 65535, and shows:

```
https://supervisor.<root>/cli-login.html#v=3&k=<K>&p=<port>&n=<N>&m=<machine>
```

- `<root>` is the network's root as a browser names it: its host, with the port where the
  node's address has one (a development chain: `psibase.localhost:8713`).
- `k`: the one-time public key, the uncompressed SEC1 point (65 bytes, `04 || X || Y`),
  base64url without padding. `n`: the nonce, base64url without padding. `p`: the port, decimal.
- `m`: the name the terminal's machine gives itself (its host name), 1 to 63 characters of
  `A-Z a-z 0-9 . -` (any other character is written `-`; no name at all is `unnamed`). The
  page shows it as THE TERMINAL'S OWN CLAIM, never as a fact: whoever made the link chose it.
- `v`: the version, 3. A page given another version says in words that the page and the
  terminal are of different versions, names both, and says to update the older one; so does
  the terminal of a record of another version.
- Everything is in the FRAGMENT: it reaches no server and no log. `cli-login.html` is a real
  file, not a route (a site answers an unknown route with its index page).
- It tries to open the link with the system's opener (`open`, `xdg-open`); `--no-browser`
  only shows it. BEFORE the link the screen says: _if your browser cannot reach this terminal,
  the page will offer a text to paste; paste it HERE, in this terminal, and nowhere else: not
  in a chat, not in a form, not to a person._ Then, under the link: _The page asks for this
  terminal's code for `<account>`. Type it there: XXXX-XXXX-XXXX_, and _(This terminal tells
  the page it is on "`<machine>`". A page that takes another code is not this sign-in's.)_,
  and a countdown (5 minutes). Esc cancels.

## Approval code

**The code binds the approval to this terminal.** It is made of the terminal's one-time key
and of the account, and the page asks for it BEFORE the passkey:

```
h    = SHA-256( "psibase cli-login v2" || K (65 bytes) || N (16 bytes) || port (2 bytes, big-endian)
                || len(machine) (1 byte) || machine || len(account) (1 byte) || account )
code = ( the first 8 bytes of h as a big-endian number ) mod 31^12, written as 12 letters of the
       alphabet 23456789ABCDEFGHJKMNPQRSTUVWXYZ (base 31, most significant first),
       shown in three groups of four: XXXX-XXXX-XXXX
```

That is 59.45 bits. The alphabet has no `0`, `1`, `I`, `L` or `O`; the page takes it in either
case, with or without the hyphens. The person reads it on the terminal they started and types
it into the page. The page computes the code of the key IN ITS OWN LINK for the account typed,
and seals nothing unless the two are equal: a link that carries somebody else's key (a
look-alike link, a link sent by a person, a link a local program rewrote on its way to the
browser) has another code than the one the person's own terminal shows, and the person cannot
type a code they were not shown. What it costs to defeat: a key whose code for that account
equals the terminal's, about 2^59 key generations for one sign-in that lasts five minutes.

## Browser approval

**What the page does.** Nothing the user reads as a fact comes from the address: the fragment
supplies the key, the port, the nonce and the machine's claimed name.

0. The page refuses to work inside a frame (it is also served with
   `Content-Security-Policy: frame-ancestors 'none'`, so a browser does not draw it in one)
   and when another page opened it (`window.opener`): _open the link from your terminal
   yourself_. Its button is disabled in the HTML and enabled only by the page's own script
   after those checks.
1. The user TYPES the account's name and the terminal's code. The page says which network
   this is, which machine the terminal CLAIMS to be on, and plainly what is given: _the
   terminal whose code you type will be able to act as `<account>` until you replace the
   account's signing key. It will also be able to read everything sealed to `<account>` on
   this network, in every app, including apps you have not opened yet … Replacing the signing
   key does not take that back. The terminal's vault keeps that secret in its memory only,
   never in a file: it is gone when that vault stops or you sign the terminal out._ Only
   that terminal can forget it, by stopping its vault or signing out. Nothing yet takes it
   back from another device (`APP-KEYS-DESIGN.md`, revocation). A code that is not
   the link's for that account is refused THERE: no passkey is asked, nothing is sealed,
   nothing is sent. Then the page checks that this browser holds a passkey for the account and
   has the user approve with it. (Two kinds of account cannot be handed off, and the page says
   so: one signed in to this browser from an imported key file, and one whose passkey does not
   hold its owner key.)
2. It derives the account's ACTIVE key (secp256k1 for a passkey account; the owner key stays
   with the passkey and is never handed off), takes the account's vault secret, and seals the [record](delivery.md) to `K`
   through ONE function (`sealForTerminal` in `Vault/ui/src/cli-login/cli-login-link.ts`), which
   compares the code again itself and is the only sealing the module gives out.
3. It delivers by a form POST in a NEW TAB (a top-level navigation: the one thing every
   browser lets through from an https page to loopback) to exactly
   `http://127.0.0.1:<port>/cli-login`, port a number from 1024 to 65535, the address built by
   the page itself: `Content-Type: application/x-www-form-urlencoded`, fields `b` (the sealed
   record, base64url without padding) and `n` (the nonce as it was in the link). Never a GET:
   a query string stays in the browser's history.
4. The original page stays and says _look at your terminal_. Only there, behind a button
   (_Show a text to paste into it_), does the page show **the text to paste** (the same `b`),
   with the warning: _this text lets whoever has it act as `<account>` until its signing key
   is replaced, and read everything sealed to `<account>`, in every app, which cannot be taken
   back; paste it only into the terminal that showed you the code; anybody who asks you to
   send it to them is trying to take the account. If a website, a message or a person gave
   you the link or the code, stop: only a terminal you started yourself shows them._ It is
   never shown up front.

## Security considerations

**What this does and does not defend against** (written for a reader who is not a
cryptographer; the first item is the one that matters most).

- _Somebody gives a user a link that is not their terminal's_ (a look-alike link in a message,
  a web page that opens the real sign-in page with the attacker's key in it, a local program
  that rewrites the link between the terminal and the browser, a local program that listens
  on the port). The page seals only to the key in its link, and only after the person typed
  the code of THAT key for the account. The person's own terminal shows the code of ITS key;
  the two differ, the page refuses before the passkey, and nothing is sealed. Held by
  `cli-login-link.test.ts` ("another key and the right code") and, in a browser, by
  `Supervisor/ui/e2e/cli-login.mjs` (the other terminal's link with this terminal's code: no
  passkey prompt, no tab, no text, both listeners still waiting); both were seen failing with
  the comparison taken out.
- _The danger that remains: somebody talks a user through the whole of it._ An attacker
  starts a sign-in on HIS OWN terminal for the victim's account, shows the victim his link to
  the REAL page AND tells them his code ("type G5WA-… when it asks"). The code is not a
  secret between the person and their terminal: whoever made the link knows its code. If the
  victim has no terminal of their own in front of them and types a code a person gave them,
  approves with the passkey and then sends "the text the page shows", the attacker has the
  account's signing key and its roots. What stands in the way is what the two screens SAY,
  which is why the wording is part of this specification: the page asks for the code _your
  terminal shows_, names the machine the link claims, shows the text only behind a button
  after the delivery, with the warning that names the scenario (_if a website, a message or a
  person gave you the link or the code, stop: only a terminal you started yourself shows
  them_). The delivery itself goes to the victim's own `127.0.0.1`, where the attacker is
  not: without the paste he gets nothing.
  What would remove the risk and not only warn of it: having no paste at all (then a terminal
  on another machine than the browser needs a key file); or the TERMINAL making its own key
  and the browser merely approving its public half: then no secret is ever shown to the user.
- _The page inside another page, or opened by one._ Refused: served with
  `frame-ancestors 'none'`, and the page itself shows nothing in a frame and nothing when it
  has an opener (the walk holds both).
- _A program already running as the user on the same machine_ can read the terminal's files
  and memory: it is not stopped, here or by any sign-in. Listening on the port first no longer
  gives it the record unless it also put its own key in the link, which the code catches.
- _An old or misdirected record._ The nonce is part of the sealing (`info`), so a record made
  for another sign-in does not open; the chain id, the account and the expiry are inside the
  record (the terminal's clock judges the expiry) and the terminal refuses a record for
  another account than the one it asked for; and the node decides whether the key is the
  account's before anything is kept.
