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
frame, and what a press does), `said.rs` (a service's description of its
action, as text), `panel.rs` (the same screens as a full-screen page).

## Where it lives

In clpsi itself, not in a terminal view of Home's (`/cli/cli.wasm`). On the
web, Settings is the dock's own frame and not an app's page; in a terminal
clpsi is the dock. And one section is about the vault process, which no
view can address. The screens are functions of the hooks, so moving them
behind a view later changes where they are called from, not what they are.

### The full-screen page

In full-screen clpsi, Settings is a page of the client's own, like its
sign-in screen (`panel.rs`; `tui.rs` shows it in the view's region and
gives it every key while it is up):

- `s` on clpsi's own list of apps, and `F2` on its sign-in screen, open it.
  Both pages say so. F1 (the home key) or Esc from the list of sections
  leaves it.
- An arrow stands at a row; Enter runs THE COMMAND SHOWN UNDER THE ROW,
  through the same function a typed line goes through. The page has no
  presses of its own, so it cannot do what the command line cannot.
- A command with something to fill in (`<seconds>`, `dark|auto|light`)
  opens a line with its fixed words typed; a press that needs a secret asks
  on the page's last line and shows a dot a character.
- "Sign out" is handed to the terminal, which signs out as it does from
  its own list (`o`).

NOT BUILT, and a question for whoever owns the view contract: a way in
FROM INSIDE AN APP'S VIEW, or from the landing page where the network's
`www` is the home. Every key but F1 and Ctrl-G is the view's there, and
taking another (F2 is "rename" in Files' web page) changes that contract.
The way today is F1, then the client's own page. A region on the client's
bar would do it without a key.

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
| **Vault** *(terminal only)* | Unlocked or Locked; Lock now | no such screen: a browser's vault is its passkey's | terminal: the vault process (`vaultd.rs`) |
| | Unlock; Set or change the vault's password; wrong tries | | stub until the vault's lock lands (`claude/app-keys`, 3A); the screens and presses are there against the dummy |
| | "While unlocked, other programs you run can ask this vault to open sealed data." | | shown whenever the vault is unlocked |
| | Stay unlocked for | | terminal. Today `$CLPSI_VAULT_IDLE` (900 s), read when the vault starts; choosing it here is a stub |
| | Sign out of this terminal | | terminal: what `clpsi logout` does, and the vault is locked |
| **Activity** *(the page)* | the list by day, filters, totals, waiting proposals; one entry; a staged transaction | stub (the log, StagedTx) | stub, the same pages as text |

Words that differ from the web's, and why:

- "this device" is "this terminal" wherever the thing is clpsi's own (the
  log, where settings are kept when not in the file, a key "this terminal
  made"): the browser on the same machine has its own.
- "Home" is "clpsi" wherever the web names who does it (counts use, stops a
  transaction, adds an action, states the facts of an entry).
- A service's description of its action: see "What a service says", below.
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

> Not available yet: your account's settings here. This terminal has not
> been given the key to your settings: change them in Home, in a browser.

Nothing is shown in their place: no default drawn as if it were the
account's, no device copy.

### What a terminal needs to open the record (the owner's decision; nothing is built for it)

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

## What a service says about its action

One description, one stored string (the ruling of the supervisor's owner):
there is no second, plain-text interface for a terminal. What is kept of a
description is what the allow-list wrote: text, lists and tables in a few
tags, five class names, no other attribute (Home: `describe.ts`, `TAGS`
and `CLASSES`). The web shows it in a frame that can do nothing; a
terminal shows its TEXT (`said.rs`, a pure function of the string):

```text
    Described by @tokens (bafkreih…dule7q2a; you saw this before approving):
    │ Send 2.0000 PSI to @bob
    │ Memo  “lunch”
    │ From  @alice
    │ ! A transfer cannot be taken back.
```

- A line for each paragraph, list item and table row; a row's cells two
  spaces apart. A service's own spaces, of any kind and number, are one:
  two spaces are a cell's edge and nothing else.
- Each line stands behind a bar, under clpsi's own line that says whose
  words they are. A line too long for the terminal goes on behind a broken
  bar (`╎`), so it is not read as a second line.
- What the frame's sheet writes for a class is written here too: `@`
  before an `account`, quotation marks round a `memo`, `! ` before each
  line of a `warn`.
- Nothing that drives a terminal comes through: control characters (an
  escape above all), and the characters that turn the reading order round
  or hide, are removed.
- The string is taken apart by html5ever's tokenizer (already in the
  workspace's lock file, for mdbook; `clpsi/Cargo.toml` names it), not by
  hand. Whatever is not the allow-list's own writing (another tag or
  attribute, a comment, a tag left open, a table in a table) is refused
  WHOLE: none of it is shown, and the entry says to read it in Home.

`said.rs` is NOT the allow-list: that is the supervisor's. It stays behind
the "Not available yet" hook (`activity_entry`) until the supervisor's
describe lands; today only the dummy hooks give it a string.

## The vault section, and the lock

The vault's lock is being built on `claude/app-keys`
(`APP-KEYS-DESIGN.md`, 3A): a password for each home, never stored; a
locked vault answers nothing but its status, an unlock, and a sign-in from
the browser; it locks again when unused. The screen is drawn against the
five functions 3A gives a settings view (`real.rs VaultPort`):

```text
status()  ->  { has_password, locked, idle_seconds, seconds_left, wrong_tries }
lock_now()    unlock_vault(password)    set_password(old, new)    set_idle(seconds)
```

Until the lock lands the port is answered by a STAND-IN over today's vault
process (`real.rs Today`): `status` is what the process holds, `lock_now`
ends it, and the other three refuse with "Not available yet". When the
lock lands, `Today` is replaced by the vault's own five and nothing else
here changes.

- The screen NEVER starts a vault process by being looked at: a stopped
  vault is asked nothing (a connect would start one).
- Unlocked, the screen says: "While unlocked, other programs you run can
  ask this vault to open sealed data." (3A's limit A, in the words of the
  app-keys builder.)
- `clpsi settings vault unlock` and `… password` ask on the terminal,
  never as an argument, and only after everything that would refuse has
  been looked at: nobody types a password that goes nowhere. A new
  password is typed twice.
- "While it is locked it answers one thing only: a sign-in from your
  browser" and the unlock and password rows are drawn only where the hooks
  say the lock is there (`Vault.gated`). The real hooks say it is not,
  until it is.
- "Stay unlocked for" shows the time and where it comes from.

## A test never has the person's home

`Home::locate` (`$CLPSI_HOME`, or `~/.clpsi`) and `Keep::locate` (the
Keychain, where it can be used) are the only two ways code finds the
person's own home and passphrase store. Built for tests, both PANIC
instead of answering (`config.rs`, `keep.rs`; the environment is not
looked at). A test takes its home explicitly, `Home(<a scratch
directory>)`, and its store with `Keep::with`; a test, or code a test
reaches, that forgot fails loudly, however the suite is run. Two tests are
the ones that forget (`a_test_that_forgets_its_home_is_stopped`,
`a_test_that_forgets_its_store_is_stopped`), and fail if either guard is
taken out.

## Tests

`cargo test -p clpsi` (in `rust/`). Each test's comment names the fault of
the implementation it catches. Every one of them was run against a fault
planted in the code for it (one place changed, the test run, the place put
back) and failed on it; the comments name that fault under "Shown
failing".

- `the_sections_are_the_ones_homes_source_lists…` READS the web's list
  from Home's source in this tree (`packages/user/Home/ui/src/settings/
  settings.ts`, `const SECTIONS`) and compares ids, names and what each is
  about, allowing only "this device" to be "this terminal". While that file
  is not in the tree the test is shown as IGNORED, with that reason
  (`build.rs` tells the test build whether it is there); it runs by itself
  from the day it is. It was run, and seen to fail on a renamed section,
  with the web branch's file put in the tree for the run.
- No test holds the WORDS of a screen to the web's. A snapshot of the text
  would fail on any edit and prove nothing about whether the edit was
  right, so there is none; `clpsi settings screens` is for reading.
- `said.rs` is tested on strings written for the tests. Nothing tests it
  against the output of the real allow-list, which does not exist yet: if
  the established sanitiser that is chosen writes a tag another way, the
  reader refuses the description (it never shows it wrongly), and the
  tests here will not have said so.

Not tested: the two `clpsi` commands as clap parses them (flags before
and after the words), the width taken from a real terminal, colour on a
real terminal, the full-screen page on a real terminal (its frames and
keys are tested; a session against a node was not run), and `sign-out`
against a real home (it is `clpsi logout`'s own function, called through a
pointer).
