# Mail

Letters between two accounts of a network: compose to one account, an
inbox, reading, a reply, and the letters sent. Nothing else yet (no
attachments, folders, search, drafts, several receivers, or threads beyond
"this answers that").

The account is `mail`; its site (the page, the client plugin, the terminal
view, the store's listing) is kept in Files and served by `r-mail`. The
package lists itself in the App Store (`appstore.listIfReady` in the
service's postinstall and postboot). It is in no default package set:
`psibase install Mail`.

## What is where

| What | Where | Who can read it |
|---|---|---|
| A letter (from, to, subject, text, time, what it answers) | never stored as it is | — |
| The letter **sealed to the receiver** | the SENDER's own files, a part of the folder `apps/mail/to/<receiver>/` | the receiver's vault only |
| The same letter **sealed to the sender** (so that Sent works on every device) | the same part | the sender's vault only |
| A notice "`from` has letters for `to`" | the chain, one row for the pair (service `mail`) | the two accounts by query; whoever runs a node |
| The letters the device has opened, each with whether it was read and when the device first saw it | the device only, SEALED (the plugin's table `MailBox`) | the account's vault on this device |
| What the device read of each folder (content ids, which part is the first) | the device only, sealed (`MailFile`) | the same |
| The secret the two tables are sealed with | the device only, sealed by the vault (`DeviceStoreSecret`) | the same |

So a node operator can learn THAT one account wrote to another (the notice,
and the folder's name and its parts' sizes in the sender's files), not
what, and not how often beyond the parts growing. The letter itself, subject included, is
sealed.

## The schema (pssz; `client-plugin/api/src/lib.rs`)

    Letter { id: bytes(16 random), from: String, to: String, subject: String,
             body: String (plain text), time_ms: u64 (the sender's clock),
             in_reply_to: Option<bytes(16)> }
    Sealed { to_box: bytes, own_box: bytes }     // one letter, two boxes
    Outbox { letters: Vec<Sealed> }              // ONE PART, the file apps/mail/to/<receiver>/<n>; the oldest first
    Head { first: u32 }                          // the file apps/mail/to/<receiver>/head: the first part; no file: 0

THE LETTERS OF A PAIR ARE A FOLDER OF PARTS, numbered from `Head.first` up
with no gap. A part is FULL once its file is `PART_FULL` (8 KiB) or more;
a letter goes into the newest part unless that one is full, and then into
the next. So a send reads one part and writes one, and a reader fetches
only the parts whose content id changed (Files says a file's id without
its bytes). The parts of a pair are at most `MAX_KEPT` (1,000,000) bytes:
past it the sender's next send writes `head` with the new first number and
then REMOVES the oldest parts, with their letters. A reader holds nothing
of a part before the first.

What the device keeps is sealed rows of the `device-store` crate
(`packages/user/DeviceStore`): `MailBox`, one row for each box the device
has seen (the letter where it opened, read or not, when first seen), and
`MailFile`, one row for each folder (the ids of its parts as read). With
them a read that finds nothing new asks the node once, asks Files once for
all senders' ids, fetches no file and does not ask the vault for a box; a
start of the plugin asks the vault once to open the store's secret. Where
the secret no longer opens (the account's keys are others) the device
starts over: the rows are erased, the letters are read again and every
letter is unread again.

THE EARLIER FORM (one file `apps/mail/to/<receiver>` for all letters of a
pair) IS NOT READ. A sender's next letter to that account removes the file.
Letters stored in that form are no longer shown to anybody.

A letter's `time_ms` is its writer's word, any number at all. A view shows it
as it is. Wherever a letter's time ORDERS letters (the inbox, the letters
sent) or makes a notice of the badge, it counts as the earlier of that time
and when this device first saw the letter (kept with it), so a letter dated in
the future is a letter first seen now and is on top only until a newer one
comes. Two devices of one account may order such a letter differently.

Known limit: letters dated ahead that a device first sees at one read, and
whose ids start with the same 20 bits, share one notice of the badge. The
count is the truth; a notice may stand for more than one letter.

The `<receiver>` of `apps/mail/to/<receiver>/` is THE ACCOUNT'S OWN TEXT, the
text of its number (`api::outbox_name`), so it is one text however the
account was written: a readable account's name (`bob`), and for a hashed
account `#` and 13 characters (`#lahl5g6q6hxia`), the one written form such
an account has everywhere. It is no rule of Mail's: Files takes the text as
a name as it is, and where a name goes into an address it is escaped there.
The sender who writes the parts, the receiver who reads them and the list of
the letters sent all make or read the name there. A folder in `to/` whose
name is not the text its own number gives (a hashed account's name, say) is
not read.

Wherever Mail takes an account (who a letter is for, the notice, what a box
is bound to, who wrote a letter that was found) it takes the account's name
or the text of its number, and compares by number. A letter says its writer
as the writer's host wrote it. One thing waits outside Mail: the key
directory (KeyRoots) is asked for the receiver's key with the text that was
typed and takes a name only, so a letter to an account typed as `#` and 13
characters is refused there (`"#..." is not an account name`); the test
`a_letter_to_an_account_typed_as_its_number_is_sent_and_found` is ignored
until it does.

A box is `eph[33] || AES-256-GCM(pssz(Letter))` as `psibase_app_keys::seal_to`
makes it, bound to the network, the account it is for, the app `mail` and a
kind: `mail.letter/1` for the receiver's box, `mail.own-copy/1` for the
sender's own.

## Send: what one press does

1. What was typed is checked (a name, not oneself, not empty, the bounds).
2. The key directory's plugin is asked what to seal to for the receiver in
   this app (`key-roots`' `key_of`). Mail publishes no key of its own, so
   the answer is **the app's child of the receiver's published first-contact
   key**: the receiver need never have opened Mail. No key, no such account,
   or a key that changed since this device last used it: said to the person,
   and nothing is sealed or sent.
3. The letter is sealed twice: to that key, and to the sender's own key in
   this app (`host::app_pub("enc")`).
4. If the pair has no notice on the chain yet: `mail.notify(to)`, a
   transaction of the sender's.
5. The sender's file for that receiver is read, the two boxes are added,
   and it is written back through Files' plugin (`app_write`: a second
   transaction of the sender's, under the quota the person gave Mail in
   Files; the first write asks for that, once, on Files' own page).

**The first letter to an account is therefore two transactions; every later
one to the same account is one.** (The very first write of all has one more
before it: the person's Allow on Files' page is Files' own `grant`.) (The owner's rule is one. One would need
Files' plugin and this one to build a transaction together, which Files'
`app_write` does not offer.) The notice goes first so that a failure in
between leaves a notice with nothing under it, which shows nothing, and
never a letter stored twice.

## Inbox

`r-mail`'s `notices` says who left a notice at the account. Files is asked
ONCE for two content ids of each sender (`head` and the part the device
would read next); where an id is another, that part and the ones after it
are read from THEIR files (Files' `app_read_of`), and the account's vault
gives the secret of every box the device does not know in one ask
(`host::app_decap` with the first-contact key; the plugin never has a key).
With nobody's notice neither the device's store nor the vault is asked.
A letter counts only if it says it is from the account in whose files it was
found and to this account: only where a letter is stored says who wrote it.
Nothing is signed and nothing is sent. What cannot be opened is counted, not
shown.

## Read, Reply, Sent

Opening a letter is written to the letter's sealed row on the device and
nowhere else.
A reply is a new letter to the writer whose `in_reply_to` is the id of the
letter answered. Sent reads the account's own files and opens the sender's
own boxes with the account's own key in this app.

## How a view has its letters

By LIVE QUERIES of the plugin (`live`, prepared against the schema the
plugin publishes, `client-plugin/api/schema.bin`): `inbox`, `sent` and
`letter(id)`. The plugin answers from what it holds and answers again
whenever that changes; a folder that was not read yet is read when a query
first selects it. There is no call that answers a folder.

NOTHING TELLS THE PLUGIN OF A NEW LETTER (a letter is a write to the
sender's own files), so every answer says `followed: false` and when it was
read, and the views say "Not live" with that time. The plugin reads again
when a view calls `check`: the page when it comes to the front, when a
folder is chosen, on Back from a letter and on its Check button; the
terminal view on `r`. No view has a timer. `send` and `mark_read` change
what is held at once, with no read.

## Who may call the plugin

Mail's own page and its terminal view. No other app's page or plugin is
given an account's opened letters or may send one (`may_call`).

## Not built, and what is not as the design says

- **Fetching from the sender directly (peer to peer) is the designed first
  step and is not built.** Tonight the receiver always reads the sender's
  files on the network. A host of the sender's (`x-files`) is not used
  either.
- **The notice is Mail's own row, not the network's inbox (`mailbox`).**
  The design is one entry for a pair in the receiver's inbox, kept by the
  `mailbox` service and written by whoever coordinates the account (Home).
  As built on head, `mailbox`'s plugin answers only Home's own page, Home
  has no coordinator, and the supervisor signs another service's action for
  an app's page only with that service's own word that the person allowed
  it. None of that could be changed for one app in one night without
  weakening a rule the others rely on, so `mail` keeps a row of the same
  shape (to, from). Moving to `mailbox` is: drop the table, and replace
  `notify`/`notices`/`noticed` by the coordinator's calls.
- **The notice carries no content root.** The design's entry is (sender,
  root); here the receiver reads a fixed path in the sender's files, and
  the files' own service says what is there.
- **A notice is never cleared** by the page (the service has `clear`).
  Nothing asks the receiver to sign.
- The parts of a pair hold at most 1,000,000 bytes: past it the oldest parts
  go from the sender's files with their letters, and a receiver's device
  drops what it kept of them at its next read.
- Files' plugin interface does not yet declare the id calls this plugin
  uses (`app_id_of`, `app_ids_of`, the `id` of a list's entry): they are
  declared here in `client-plugin/src/files_next.rs` until Files' own
  interface has them, and no real host has answered them yet.
- No ask for the receiver's privately derived key (the key design's 6C):
  every letter is sealed to the first-contact child.
- New letters are found when the inbox is opened or checked again; nothing
  is pushed.

## Tests

- `client-plugin/tests/letters.rs`: sealing and opening between people whose
  vaults are played with the real key library; a third account opens
  nothing; what is stored has no readable text; a part's file.
- `client-plugin/tests/flow.rs`: the plugin end to end over a played world:
  one send is one notice and one file; the inbox; a reply; a forged letter;
  an account that cannot be sealed to; who may call.
- `client-plugin/tests/live.rs`, `schema.rs`: the live queries and the
  published schema; the bytes the page's and the terminal view's tests read
  are written there (`ui/src/fixtures/`).
- `client-plugin/tests/badge.rs`, `hashed.rs`: the badge, when a letter was
  first seen, the letters opened; accounts whose name does not fit their
  number. Every one of these reads a folder as a view does, by a live query
  (`tests/common`: `inbox`, `sent`, `text`), and what the plugin holds only
  together with what a view is answered (`held_inbox`).
- `client-plugin/tests/kept.rs`: what a read costs, counted (twenty senders;
  nothing new; one new letter); a send reads one part and writes one; the
  cut past the most bytes; the earlier one-file form; the device's rows
  say nothing; a store that no longer opens; the badge and the store.
- `cli-view/tests/driven.rs`: the terminal view driven by keys with the plugin
  played from its own kept bytes: when it opens a query, lets go of one, and
  has the plugin read.
- `cli-view/tests/screen.rs`, `ui/src/*.test.ts(x)`: what is shown and what
  a press does.
- `service/src/tests.rs`: the notices on a tester chain (`rs-test-Mail`).
- `e2e/tonight.mjs`: the walk, two people (and a third who only reads) in
  Home. Written and never run by its writer: no chain was there.

## Where the page runs

Inside Home, and nowhere else. The page has no sign-in of its own and
frames no supervisor: it has an account only as a frame of Home. Opened at
its own address it starts nothing (no plugin, no account, no key) and says
"Mail opens in Home."; `ui/src/main.tsx` has the one place where
common-lib's shared hand-over to Home is to be called.
