# The Roles plugin: a person's roles as a live query

The roles registry's client plugin (`roles`, this crate) answers two ways.

| method | what | who may call |
|---|---|---|
| `live(query)` | the signed-in person's own roles, answered now and again whenever the registry says a row of theirs changed | the Roles app's own view |
| `refresh()` | reads the registry again now and answers the open live queries again | the Roles app's own view |
| `roles_of(who)` | one read: the roles of `who` (the person, or a role they hold), without a service's own sub-accounts | whoever the broker lets call |

"The Roles app's own view": the request began in a view of `roles` and its
sender is a view (`host::origin() == host::service()` and
`envelope::is_view(host::sender())`, the rule of Profiles' plugin). Home's
dock asks as that view. Another app's plugin and another app's view are
refused with `this is for the Roles app's own view`, and nothing is asked
of the node for them.

## The schema

Published as `api/schema.bin` (what queries are prepared against;
`roles_client_api::live::SCHEMA`) and `api/schema.graphql` (the same with
its descriptions). Both are written by the test `tests/schema.rs` run with
`PSIO_WRITE_FIXTURES=1`, and that test fails when either differs from what
the plugin answers by.

```graphql
type Query {
  rolesOf: [Role!]
}

type Role {
  account: String!       # the account's name
  authService: String!   # the auth service that says so: the account's own
  level: String!         # view | propose | approve (through another account: the lowest along the way)
  public: Boolean!       # anyone may view the account
  owned: Boolean!        # owned outright
  via: String            # the account it is reached through; null: the person's own role
  deeper: Boolean!       # it has roles of its own
  waiting: Int!          # proposals waiting for the one it is reached by to approve
  ready: Int!            # proposals that have their approvals and only wait to be sent
  more: Boolean          # on the last row only: true if the registry cut its answer short
}
```

The fields, their names and their types are those of the registry's query
service (`roles+1`, `rolesOf(who)`); nothing is added. `rolesOf` takes no
argument: it is the signed-in account's, and nobody else's can be asked
for. The rows are all the rows the registry answers, in its order: the
person's own roles and, under each, the roles that role has in turn
(`via`). A page that shows only the person's own picks `via == null`.

A field that fails is null, with the reason as the answer's first error:

- `not-signed-in`: nobody is signed in. Nothing is asked of the node.
- the registry's own sentence, when it refuses the query;
- the host's words, when the node could not be read (`the connection to
  the node was lost`);
- `the roles registry could not be followed: <why>`, when the first
  subscription ended before it answered.

A failure is never an empty list, and the rows from before are not shown
under it.

Each item (`psibase_client_plugin::live::Live`) says:

- `block`: the block the rows are as of (0 when there are none);
- `followed`: true while the node sends this plugin the registry's events;
  false once the subscription has ended and until the next one is followed
  (the node has no place for a subscriber, the connection was lost). A page
  says "not live" then;
- `pending`: never set. The plugin changes nothing of the registry.

## What makes the registry be read

The plugin keeps the registry's last answer in memory (`src/picture.rs`)
while a live query is open and answers every query from it. The registry
is asked only by these, and never because time passed:

1. THE FIRST QUERY. While a live query is open there is one subscription
   to the registry, and its query is `rolesOf` of the signed-in account:
   the subscription's own answer is the first read. No read beside it.
2. AN EVENT, `RolesUi::Set` or `RolesUi::Removed`, emitted by `roles` and
   naming the signed-in account as its `user`: one
   `read_at(rolesOf, the event's block)`. Several such events in one block
   are one read. There is ONE declaration of the events, `roles-core`
   (packages/system/Roles/core): the service emits by it and the plugin
   decodes a subscriber's body by it (`picture::event`). `tests/shape.rs`
   holds each event's number and bytes to the ones the registry's own
   suite holds the service's type to, and the plugin's reading to the
   same case and fields.
3. `refresh()`: one read, now. With no live query open it reads nothing.
4. A QUERY THAT IS OPENED while the events are not followed, or while the
   last read is a failure: one read, now. Queries opened together share it.
5. FOLLOWING BEGINS AGAIN after a break: the new subscription's own answer
   replaces what is held. Nothing more is read for it.

Not a cause: a block without such an event, an event that names somebody
else, another service's event, a second query of what is already held, a
full node answering and ending the subscription again and again (those
answers are not taken; the plugin subscribes again at once and the host
holds the subscription; the plugin has no pause and no timer).

Reads go out one at a time, in the order asked. An answer of an EARLIER
block than what is held is dropped: what is held stays.

A read that fails is kept as the reason and every open query says it. It
is not tried again until an event comes, `refresh` is called or a query is
opened. `refresh` itself fails with the reason (and with the kind
`not-signed-in` for nobody).

## What makes an open query be answered again

Whenever what is held changed (the rows, their block, a failure, whether
the events are followed) each open query is run again, and the result is
sent if it differs from the item sent last for that query. So a read that
finds the same rows at a later block gives a new item (its `block`), and a
`refresh` that finds nothing new at the same block gives none.

When the last live query is let go of, the subscription is let go of at
its next update and what was held is dropped: the next query starts anew.

## The gap: what no event of the registry says

The registry tells a person when a row that names them is set or removed
(`roles::tell`, `set`, `clear`). Two things change what it answers a person
and are told to nobody:

- AN ACCOUNT SELECTS ANOTHER AUTH SERVICE. A row is answered only while
  its service is the account's auth service: the rows of the service the
  account left stop being answered, those of the service it selected are
  answered from then on. `accounts` does not call the registry.
- AN OWNER IS NAMED IN `auth-delg` (an owned account is made for the
  person, given to them, or given to somebody else). The accounts a person
  owns are not rows of the registry: it reads them from `auth-delg` for
  each answer, and `auth-delg` tells it nothing.

A live query keeps the old rows until something else makes the registry be
read.

`refresh()` is the only cover. The view calls it when the person opens the
list, and after the person's own command that changes an account's auth
service or its owner.

An event says a row was written, not that it is still answered: only the
account's auth service writes a row (`roles` refuses anybody else, and then
nobody is told), and the registry answers it only while that service is
still the account's auth service. The plugin never takes a row from an
event; an event only makes it ask `rolesOf` again.

The same holds for everything else an answer says that no event of the
person's announces:

- rows reached through a role (`via` not null): an event names the user of
  its row, which for such a row is the role, not the person;
- `public`, `waiting`, `ready`, `deeper`: the auth service's and the walk's.
  `waiting` and `ready` are as of the last read and are not kept current.

## Sub-accounts are left out

A service's own sub-account (a name with `+`, as `roles+1`) is not shown
as a role: installing a package makes them, owned by the service, and the
registry answers them to whoever owns the service. The one place that says
which: `query::is_sub_account` (`src/query.rs`). `query::shown` applies it
in BOTH ways of asking, the live answer and `roles_of`, and keeps `more`
on the last row that is answered when the registry's last row was one that
was left out.

A sub-account's row is read before it is left out: its name must be an
account's name as the chain writes one (`ex+1`; not `ex+`, `ex+256`, `+1`)
and its level a level. A row that is neither makes the whole answer a
failure in both ways of asking, never an answer with fewer roles.

## What a page cannot rely on

- `deeper: true` does not mean a row is shown under it: when the only
  roles an account has are its sub-accounts, it says `deeper` and no row
  has it as `via`.
- `more`: if EVERY row the registry answered is left out, there is no row
  to say it on, and it is lost (both ways of asking).
- `waiting`, `ready`, `public`, `deeper`, and every row with a `via`, are
  as of the last read: no event of the person's announces their change
  (see the gap above).
- whether a row is answered at all after its account selected another
  auth service, and which accounts the person owns: as of the last read,
  until `refresh`.
- that the person's real roles are all in the answer. The registry reads
  the first 64 rows that name a person, by account number, and says `more`
  when there are others. Only an account's auth service writes a row, so
  no service fills that read with rows of accounts that never selected it.
  But whoever makes accounts on an auth service of its own can name the
  person an actor of each: one row, and one event to the person (one read
  by this plugin), for each account it paid to make. Enough of them cut a
  real answer short. The cure is in the registry's order of reading (the
  person's own roles first, or rows the person has not acknowledged last)
  and is not made yet.

## How it is built

The plugin has the chain crate in it (`psibase`, through `roles-core`), so
it is a wasm32-wasip1 module, as Profiles' and auth-multi's client plugins
are: `packages/system/MultiAuth/ui/roles-ui.cmake` builds it with
`cargo build -r --target wasm32-wasip1 -p roles-client-plugin` in
packages/user's workspace and copies it to
`dist/client/client-plugin.wasm`. Its imports are `psi.send`, `psi.log`,
`psi.now_ms` and the six WASI functions both hosts allow (`fd_write`,
`environ_get`, `environ_sizes_get`, `clock_time_get`, `proc_exit`,
`random_get`). Built for wasm32-unknown-unknown the chain crate brings
imports no host allows, and the module is refused.

Its tests run on the build machine, with a host played by the tests
(`tests/common`): `cargo test -p roles-client-plugin` in packages/user's
workspace, started from a directory that is not under `packages/` (whose
`.cargo/config.toml` makes wasm32-wasip1 the target of every build started
below it).

## What Home must change to use it

Today Home's dock asks `roles_of(who)` once each time the panel is opened
or a role is entered (`packages/user/Home/ui/src/roles-hooks.ts`,
`rolesOf`). For the signed-in person's own roles:

1. Prepare this query when Home is built, against `api/schema.bin` of this
   crate (psio's `prepareArtifact`, as `packages/user/Profiles/ui` does
   with `pql-prepared.vite.ts` and its `queries/*.graphql`), and read each
   answer with the reader made for it (`loadPrepared`):

   ```graphql
   { rolesOf { account authService level public owned via deeper waiting ready more } }
   ```

2. Open it on the dock's channel to `roles` (the channel `ask` opens with
   `view: "roles"`): the request `live` with the prepared bytes, `live-stop`
   to let go of it. Home's `carry.ts` has `ask` for the dock's own
   questions and carries `live` for pages; the dock has no live query of
   its own there yet.
3. Take the rows from each item in place of the one-shot answer. The names
   are the schema's (`authService`; `via` and `more` are null where the
   one-shot call says `""` and `false`). Home's own filter stays: the
   person's roles are the rows with `via == null`, and `more` is read from
   the last row of the answer.
4. `data.rolesOf == null` is "could not ask", with `errors[0].message` as
   the reason; never "no roles".
5. `followed == false`: the menu says it is not live.
6. Call `refresh` (the dock's `ask("roles", "refresh")`) at these moments
   and no others: when the person opens the menu, and after the person's
   own command that changes an account's auth service or its owner is
   applied. Never on a timer.
7. Open the query anew when the signed-in account changes: a plugin
   instance is one account's.

## Still one-shot, on purpose

- `roles_of(who)` for the roles of a ROLE in use (`who` is not the
  person). The registry's events go to the user a row names; nothing tells
  this plugin that a role's rows changed, so there is nothing to follow.
  It is asked when the role is entered and when its list is opened.
- `roles_of` keeps its own answer (`roles_client_api::Role`: snake case,
  `via: ""`, `more: false`), its own caller rule and its own parsing. It
  leaves a service's sub-accounts out as the live answer does. (It used to
  refuse a whole answer that had a sub-account's row, taking a name with a
  `+` for no account: the owner of a service was told an error.)

## Not built here

- Who may act as an account (`roles+1`: `actorsOf(account)`,
  `actorsOfEach(accounts)`, answered to anybody): no method of this plugin
  asks them yet. No event says them either: the registry's events go to the
  user of a row, not to the account.
- `waiting` and `ready` live: they are the auth services' own, and would
  come from each auth service's own plugin.
- The "in a role" state (`roles-use`): the supervisor frame's.
- Anything in Home.
