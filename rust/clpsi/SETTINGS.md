# Settings in the terminal

`clpsi settings` is Home's Settings (the web's full frame at `/#settings`,
`packages/user/Home/ui/src/settings/` on `claude/ui-track`) in a terminal:
the same sections, the same names, the same order, the same words, and one
section more that only a terminal has. `clpsi activity` is Home's Activity.

```text
clpsi settings                       the sections
clpsi settings <section>             general apps limits activity keys connections vault
clpsi settings <section> <press…>    a press: each row shows its own, on a line that starts "$"
clpsi activity [--app …] [--state failed|refused|open] [--search …]
clpsi activity <id>                  one entry whole
clpsi activity staged <n> [accept|reject]

clpsi settings screens               EVERY screen from made-up data: 4 scenarios, at 80 and 120 columns
clpsi settings <…> --mock empty|typical|heavy|as-web [--width <n>]     one of them
```

The code is `src/settings/`: `hooks.rs` (everything a screen asks: one
trait), `screens.rs` (the screens), `text.rs` (blocks to lines; colour),
`spend.rs` (Home's rules for a typed limit), `dummy.rs` (made-up answers,
for looking), `real.rs` (what a terminal answers today), `mod.rs` (the
frame, and what a press does).

## Where it lives

In clpsi itself, not in a terminal view of Home's (`/cli/cli.wasm`). On the
web, Settings is the dock's own frame and not an app's page; in a terminal
clpsi is the dock. And one section is about the vault process, which no
view can address. The screens are functions of the hooks, so moving them
behind a view later changes where they are called from, not what they are.

NOT BUILT: a way into Settings from clpsi's full-screen pages (the landing
page, an app's view). Today it is the two commands, printed as text; the
full screen has no "Settings" entry and no keys for these screens.

## The frame

| Web | Terminal |
|---|---|
| Wide: the sections down the side, one open beside | 100 columns and more: the same. `clpsi settings` alone opens General, as the web does |
| 700 px and under: the list; then a section with a row back | Under 100 columns: `clpsi settings` is the list (each with what it holds and its command); a section starts with `< Settings` |
| A row is pressed | A row shows the command that is the press. A press prints the section again, and what the press said |
| A switch, a segmented choice | `[x]` / `[ ]`, `(*)` / `( )` |
| A question before something is taken away (Clear history) | The press without `--yes` prints the question and changes nothing; with `--yes` it is done |
| A password field (a relay's) | Asked on the terminal by clpsi, never an argument |

Lines are never laid wider than the terminal, nor wider than 120 columns.

**Colour is the terminal's.** Bold, dim, and the terminal's own red, green
and yellow; no background, no palette. None at all where output is not a
terminal, where `NO_COLOR` is set to anything, or where `TERM` is `dumb`.
What a network or an app wrote (a name, a host, a refusal) is shown as
text: a control character in it is never written to the terminal.

**Dark / Auto / Light** is the account's setting for every app's page. The
terminal shows it and can change it; it does not apply it to itself. The
General section says so.

## Section by section

`same record`: the value is in the account's settings record (below), the
one the web reads and writes. `terminal`: kept by this terminal. `stub`: no
hook answers it yet, here or on the web, and the screen says "Not
available yet".

| Section | Row | Web | Terminal |
|---|---|---|---|
| **General** | Appearance: Dark, Auto, Light | same record (`appearance`) | same record. Not applied to the terminal |
| | Install the network on this device | the dock's own rows (PWA) | said in one line: a terminal has nothing to install |
| | Favourite apps | same record (`favourites`), starred in the dock's list | same record, shown; starred in Home (no press here) |
| | Ways to use the network | a page of Home's | named; read in a browser |
| | Forget where each app was | this browser's own memory | not there: clpsi remembers no place in an app |
| | "Kept in your files…" / "Kept on this device…" | whether the record is the file's | the same line ("on this terminal") |
| **Apps** | May reach you when closed; May ring you; May use the camera and microphone | same record (`reach`, `media`; ringing is not in Home yet, no row) | same record, same switches. They govern the apps' pages in a browser |
| | May contact hosts outside this network | same record (`hosts`: the dock's own approvals) | same record |
| **Fuel limits** | All apps together; Ask above; Each app; For a new app | same record (`spend`) | same record; a typed limit is refused by Home's own rules, in its words (`spend.rs`) |
| | Use: the ring, the bars, "Limit reached", "ends in" | stub (`limitsEnforced` false: "Not in force yet") | stub, the same words; drawn by the dummy hooks |
| **Activity** | Show apps' descriptions before I approve | same record (`describe_first`) | same record |
| | Keep entries for / Keep at most | same record (`activity`) | same record |
| | See activity; Clear history; how many are kept | stub (the supervisor's log) | stub (clpsi keeps no log yet). The log, when there is one, is this terminal's own |
| **Published keys** | each app's key: Remove, Publish again | stub (`claude/app-keys`) | stub |
| **Connections** | Your host; Your own servers; Add; Try first; Relay only | stub (`claude/chat`) | stub |
| | May contact these hosts | stub: Home cannot read the supervisor's list | **real, terminal**: `outside.json`, the list clpsi itself enforces (`outside.rs`). Remove works |
| **Vault** *(terminal only)* | Open or Locked; Lock now | no such screen: a browser's vault is its passkey's | terminal: the vault process (`vaultd.rs`) |
| | Your app keys are here / are not here | | terminal: in the vault's memory, from a sign-in through the browser |
| | Stay open for | | terminal. Today `$CLPSI_VAULT_IDLE` (900 s), read when the vault starts; choosing it here is a stub |
| | Sign out of this terminal | | terminal: what `clpsi logout` does, and the vault is locked |
| **Activity** *(the page)* | the list by day, filters, totals, waiting proposals; one entry; a staged transaction | stub (the log, StagedTx) | stub, the same pages as text |

Words that differ from the web's, and why:

- "this device" is "this terminal" wherever the thing is clpsi's own (the
  log, where settings are kept when not in the file, a key "this terminal
  made"): the browser on the same machine has its own.
- "Home" is "clpsi" wherever the web names who does it (counts use, stops a
  transaction, adds an action, states the facts of an entry).
- A service's description of its action is HTML and CSS, which a terminal
  does not draw. An entry says who described it and whether it was seen
  before approving, and that the words are read in Home. **Open question for
  the owner**, below.
- An entry the chain refused says "In no block: the chain refused it." The
  web says "Not sent, so in no block" of it, which is not so: it was sent.

## The settings record, and why a terminal cannot open it yet

There is ONE record: `files.<network>/@<user>/apps/home/preferences`, a
pjson document `{ "v": 1, "at": <ms>, "values": { appearance, favourites,
reach, media, hosts, spend, describe_first, activity } }`, sealed by the
vault under Home's settings key for the account (common-lib `settings.ts`;
Vault `session.ts sealBytes`: AES-256-GCM, the network, account, app and
name bound in). The terminal must read and write THAT record: there is no
terminal copy of any of these values, and none is to be made.

Reaching the bytes is possible today: Home's client plugin
(`packages/user/Home/client-plugin`: `settings_read`, `settings_write`)
goes through the Files plugin, and clpsi hosts client plugins.

**Opening them is not.** The settings key is `K(P_home, 6, home)`, from P,
the vault secret from the passkey (Vault `derive.ts`). A terminal is handed
the account's signing key and the app-key roots at sign-in
(`psibase_vault::roots`), and on `claude/app-keys` the app-keys master M;
its consent sentence says app settings "are not given (both come from P by
other steps)". So in a terminal, today, every hook of the record refuses:

> Not available yet: your account's settings in a terminal. They are one
> sealed file in your files, and the key that opens it comes from your
> passkey: a terminal is not handed it. Change them in Home, in a browser.

Nothing is shown in their place: no default drawn as if it were the
account's, no device copy.

### What a terminal needs to open the record (a decision, not built)

One of, and it is the owner's to choose because it is what a terminal is
trusted with and cannot be taken back from one that has it:

1. **Home's settings key only** (32 bytes, `K(P_home, 6, home)`), handed at
   sign-in beside the roots and held in the vault's memory as they are.
   The terminal can then read and write Home's settings and nothing else
   that comes from P. The smallest grant that makes this screen real.
2. **P itself.** Every app's settings key, and whatever else is from P.
   `claude/app-keys` already notes this as "the owner's to choose and a
   change of the one payload".
3. **Neither**: the terminal's Settings stays as it is (the vault, the
   outside hosts, and "Not available yet"), and the account's settings are
   changed in a browser.

With 1 or 2 the vault process needs two operations (`seal` and `open` of an
app's data for an account and a name, the key never leaving it), the same
two the web's vault has; `real.rs` then answers the record's hooks through
Home's plugin and those two, and `--mock as-web` is what the screens show.

## The vault section, and the gate

The owner's ruling: the vault's socket is locked except for the sign-in
hand-off import. That gate is being built on `claude/app-keys`. The screen
here is drawn against one small port (`real.rs VaultPort`: `runs`,
`holds_open`, `holds_app_keys`, `lock`), answered today by `VaultClient`;
the gate's functions take its place there and nowhere else.

- The screen NEVER starts a vault process by being looked at: a stopped
  vault is asked nothing (a connect would start one).
- "While it is locked it answers one thing only: a sign-in from your
  browser" is drawn only where the hooks say the gate is there
  (`Vault.gated`). The real hooks say it is not, until it is.
- "Stay open for" shows the time and where it comes from. Choosing it here
  needs a place the vault reads it from when it starts: not built; the
  press says so.

## Tests

`cargo test -p clpsi settings::` (in `rust/`). Each test's comment names
the fault of the implementation it catches. Every one of them was run
against a fault planted in the code for it (one line changed, the test run,
the line put back) and failed on it; most comments name that fault under
"Shown failing". Three are weak, and say so:

- `the_sections_are_the_webs_six…` compares the sections with a list
  written beside it. It catches an accidental rename or reorder here; it
  cannot tell that the list is still the web's (`settings.ts SECTIONS`,
  another branch, TypeScript). Compare by eye when the web changes.
- `the_words_are_the_owners`, on Favor: no screen names Favor today.
- No test holds the WORDS of a screen to the web's. A snapshot of the text
  would fail on any edit and prove nothing about whether the edit was
  right, so there is none; `clpsi settings screens` is for reading.

Not tested: the two `clpsi` commands as clap parses them (flags before
and after the words), the width taken from a real terminal, colour on a
real terminal, and `sign-out` against a real home (it is `clpsi logout`'s
own function, called through a pointer).
