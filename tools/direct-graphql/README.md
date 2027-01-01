# The direct-GraphQL check

## The rule

Queries go through client plugins. A page does not fetch `/graphql` itself, and a plugin does not
send GraphQL text. What the tree still holds of either is listed, and the list only shrinks.

The check keeps that rule for what exists: it counts the places, holds them to the list
[`known.txt`](known.txt), and fails on a place the list does not have.

```sh
python3 -I tools/check-direct-graphql.py <tree> [--known FILE] [--base FILE] [--write-known FILE]
        [--places] [--pages DIR]... [--built NAME]... [--client-plugins DIR]...
```

`<tree>` is the top of the source tree. It exits 0 when the rule holds, 1 when it does not, 2 on an
argument, a list or a tree it cannot read. It prints a table (a line a file, in three groups) and
the totals; `--places` adds every counted line as `path:line: what`. The tests of a build run it as
`direct-graphql-check`, and its own tests as `direct-graphql-unit`.

## What is read

Source text only, never a built file. Where `<tree>` is the top of a git checkout, the tracked
files; where it is not, every file under it except hidden folders and a folder that holds a
`CMakeCache.txt`. git is asked about `<tree>` itself. The `GIT_DIR`, `GIT_WORK_TREE` and
`GIT_INDEX_FILE` that git hands to a hook, and to a command it starts, are not handed on: with them
git would answer for the checkout the check was started in, and not for the tree it was given. Nor
are `GIT_OBJECT_DIRECTORY` and `GIT_COMMON_DIR`, which name another checkout's store. The other
variables by which git is told of a checkout's own parts (`git rev-parse --local-env-vars` prints
them) are handed on as they are.

Where `<tree>` is a git checkout and git cannot be run, or fails there, the check stops with exit 2
and says which. It does not walk the folder then, which would read what is not tracked, and it does
not pass, which would say the rule holds of a tree nobody read.

A file is read by its path from the top of the tree:

| Read as | Files |
| --- | --- |
| a page source | `.ts` `.tsx` `.js` `.jsx` `.mjs` `.cjs` `.mts` `.cts` under `packages/`, `examples/` and `package-templates/`, and under each folder given with `--pages` |
| an old plugin | `.rs` under a folder named `plugin` |
| the old plugin library | `.rs` under `rust/psibase_plugin/` |
| a client plugin | `.rs` under a folder named `client-plugin` or `cli-view`, or whose name ends in `-client-plugin` or `-cli-view`; under `packages/local/XFiles/client/`; and under each folder given with `--client-plugins` |
| the client plugin library | `.rs` under `rust/psibase_client_plugin/` |
| a host | `.rs` under `rust/psicl/` and `rust/psibase_broker/`; of the page host, the three files `deps.ts`, `events.ts` and `pql.ts` of `packages/user/Supervisor/ui/src/host/` |

For a `.rs` file a host is tried first, then the two libraries, then a client plugin, then an old
plugin. So a folder named `plugin` inside a client plugin's folder is the client plugin's.

Never read:

- Tests: a folder named `test`, `tests`, `e2e`, `__tests__`, `fixtures`, `__fixtures__`, `mocks` or
  `__mocks__`; a file named `*.test.*`, `*.spec.*`, `tests.rs`, `test.rs`, `*_test.rs` or
  `*_tests.rs`; in a Rust file, a `mod` under `#[cfg(test)]`, from that line to the `}` that closes
  it. The close is found by counting braces in code (not those in a string, a character or a
  comment), however the lines are laid out. What is code is known by reading the file from its top,
  and the two lines begin a test module only where they stand in code themselves: the same words
  inside a string or a comment begin none. Where the braces do not close before the file ends,
  nothing is left out: the module is read as product.
- What is built, fetched or kept from before: a folder named `node_modules`, `dist`, `build`,
  `target`, `external`, `archived`, `vendor`, `vendored`, `third_party`, `generated` or `pkg`, and a
  folder of each name given with `--built`; a file named `*.d.ts`, `*.min.js`, `.pnp.*` or
  `bindings.rs`.
- A line that is only comment (`//`, and a `/* */` that begins its line), and the end of a line from
  a `//` that is outside a string.
- Everything else: services and query services (they answer `/graphql`), the node, command-line
  tools and their drivers, documents.

## A tree laid out otherwise

The folders above are this tree's. Three switches say what another tree's are; each may be given
more than once, and with none of them the check reads exactly what the tables above say.

| Switch | What it adds |
| --- | --- |
| `--pages DIR` | the sources under `DIR` are read as page sources, beside the built-in folders |
| `--built NAME` | a folder named `NAME` is never read, wherever it lies, beside the built-in names |
| `--client-plugins DIR` | the `.rs` sources under `DIR` are read as a client plugin's, beside the built-in rule |

A `DIR` is a folder by its path from the top of the tree: `home/ui`, `rust/client`. `.` is the tree
itself, for a tree that is one app with its pages at the top or in folders of its own naming:
`--pages .` reads every page source of the tree. What is never read is still left out under a folder
that was given. A `DIR` that is not a folder of the tree, and a `NAME` that is a path, are arguments
the check cannot read (exit 2): a folder that was renamed must not be passed over in silence.

So is a `DIR` the file system finds and under which nothing would be read. The tree's files are
known by their paths as the tree spells them, and the check stops, exit 2, and says which of these
the `DIR` is:

- spelled in another letter case than the folder's own (`Home/ui` for `home/ui`): a file system
  that does not tell letter case finds the folder, and no path of the tree begins so;
- a link, or reached through one: no file is read through a link, so give the folder it leads to;
- a folder whose name is never read, or one inside such a folder (`pkg/ui`; `home/site` together
  with `--built site`);
- where the tree is no git checkout, a hidden folder or a folder that holds a `CMakeCache.txt`, or
  one inside such a folder: those are not entered there. In a git checkout a hidden folder that is
  tracked is a folder like any other.

A `DIR` of a git checkout that holds no tracked file is taken, and reads nothing: the check reads
tracked files, there as everywhere.

`site` is not among the built-in names, though a tree may keep a built bundle in a folder so named.
This tree keeps sources in folders of that name (`packages/system/AuthSig/ui/site`,
`packages/system/MultiAuth/ui/site`), and they would go unread. A tree whose `site` is built says
`--built site`.

The table's first lines say which switches were given, and so does a list written with them: a tree
is held to such a list with the same switches.

To see what another tree holds, give the check an empty list: with `--known` an empty file it lists
every place as not on the list, and exits 1. `--write-known FILE` writes that tree's list, and
`--known FILE` then holds the tree to it:

```sh
python3 -I tools/check-direct-graphql.py <tree> --pages . --built site --write-known its-list.txt
python3 -I tools/check-direct-graphql.py <tree> --pages . --built site --known its-list.txt
```

The ceiling is of the list beside the check, which is this tree's. A list given with `--known` has
no ceiling here: `--base` is what holds it to an older one. The check knows its own list by its
path, and the line `only shrink:` then says `NO CEILING` and names the list it looked for. The same
file given by another spelling of its path (another letter case, where the file system finds it so)
is taken for another list too: the two names in that line show it.

## What is counted

### Pages that ask `/graphql` themselves

In a page source, three things, and a file's count is all of them together:

1. **The address.** `/graphql` as the end of a string: `"/graphql"`, `'/proxy/shop/graphql'`,
   `` `${origin}/graphql` ``; or with `?`, `/` or `#` after it in the string: `"/graphql?query="`,
   `"/graphql/"`. That is where a request is aimed at it, whether `fetch` stands on that line, some
   lines on, or inside a helper the address is handed to.
2. **The string `graphql` alone**: `"graphql"`, the whole of a string. It is the address without its
   slash. A helper that makes an address puts the slash itself
   (`siblingUrl(null, "shop", "graphql")`, `new URL("graphql", base)`), and an old plugin's
   `graphql` function is called by that name (`_call("graphql")`, `method: "graphql"`). The table
   and the totals count it with the address; `--places` and the sentences of a failure say
   `the string "graphql"`.
3. **A call of a helper** that sends a GraphQL request for its caller. The helpers are below.

Not counted: the content type `application/graphql`; a string that is only compared
(`path.endsWith("/graphql")`, `=== "/graphql"`, `kind === "graphql"`, `case "/graphql":`); the
address of a module (`from "@shared/lib/graphql"`, `from "graphql"`); a longer word
(`"/graphql-ws"`, `"/graphql.html"`, `"rows.graphql"`, `"a graphql query"`); a helper being
declared; a page's prepared query posted to `/pql`.

A request made through a helper that is handed its address shows twice in its file, once for the
address and once for the call (`chain-endpoints.ts`, `service-context.ts` and `utils.ts` on the
first list). Both go when the request goes.

#### The helpers whose calls are counted

| Helper | Where it is | What it does | Its calls are counted in |
| --- | --- | --- | --- |
| `postGraphQL` | `common-lib/src/rpc.ts` | posts text as `application/graphql` to the address it is handed | every page source |
| `postGraphQLGetJson` | `common-lib/src/rpc.ts` | `postGraphQL`, and reads the answer's JSON | every page source |
| `queryOwnService` | `common-lib/src/supervisor.ts` | asks the page's own service through the supervisor, which names `/graphql` as the target | every page source |
| `useGraphQLQuery`, `useGraphQLPagedQuery` | `CommonApi/common/resources/useGraphQLQuery.mjs` | hooks over `postGraphQLGetJson` | every page source |
| `graphql` | `shared-ui/lib/graphql.ts` | posts `{ query }` to `<host>/graphql` | a source that imports it from a module file named `graphql`: an address that ends `/graphql`, `/graphql.ts` or `/graphql.js` |
| `graphqlAuth` | `shared-ui/lib/graphql/graphql-auth.ts` | hands the text to an old plugin's `graphql` function, which sends it | every page source |
| `askPicture` | `shared-ui/lib/pictures.ts` | posts its caller's query to a service's `/graphql` | every page source |
| `adminGraphql` | `XAdmin/ui/src/lib/admin-graphql.ts` | `graphql`, with the admin pages' own fetch | every page source |
| `adminPostGraphQL` | `XAdmin/ui/src/lib/admin-fetch.ts` | posts text as `application/graphql` to the address it is handed | every page source |
| `graphql` | `CommonApi/common/default-pages/page.js` | the default page's own: posts to `/proxy/<service>/graphql` | that file alone |
| `asked` | `Home/ui/src/roles-hooks.ts` | that file's own: posts its caller's query through the page's host | that file alone |

A call is the helper's name, then its type arguments if any, then `(`. Type arguments are read to
the `>` that closes their first `<`, however deep they go and whatever they hold
(`graphql<Record<string, Array<Row>>>(`, `graphql<{ done: (row: Row) => void }>(`).

**A helper the check does not know fails where the address is spelled as the check counts it, and
nowhere else.** A new helper that posts to `/graphql` and spells it in one of the two ways above is
a new place in its own file, and a file that is not on the list has none. A new helper that is
handed its address spells none, and each caller that spells the address so fails instead. A helper
that comes by the address another way (put together from parts, read from a setting, handed in by a
source the check does not read) is not seen, and nor are its callers: "What it cannot see" below
names each such way. A helper found later that was in the tree already is added to `PAGE_HELPERS` in
the check, with its callers on the list and the ceiling raised by as many: a change to the check,
reviewed as one.

### Plugins that send GraphQL text

In a plugin source:

1. A call of `post_graphql_get_json`, the old plugin library's sender (however it is reached:
   `server::`, `Server::`, `CommonServer::`, `host::server::`, or by a `use`). The `use` line and
   the function's own declaration are not calls.
2. A body made as GraphQL text: `BodyTypes::Graphql(` on a line that holds no `=>`. (A `match` arm
   that only names the variant, `BodyTypes::Graphql(_) => ...`, is so left out.)
3. The address, in either spelling, as in a page source: `"/graphql"`, and the string `graphql`
   alone (`endpoint: "graphql".to_string()`).

A client plugin reads through its host (`host::query`, `host::read`, `host::read_at`,
`host::subscribe`): that is the read the rule asks for, and it is not counted. A client plugin that
posts to `/graphql` itself is counted, and a new one fails. The first list has two, each a post to
another network's node.

### A host's door for a plugin's read

A read that did go through a client plugin is sent on by the host. Where the service publishes a PQL
schema the host compiles the text and posts to `/pql`; where it publishes none, the text still goes
to `/graphql`. That last step is the door: the address in a host's source, in either spelling. It is
a group of its own so that nobody takes it for a page that went round its client plugin. These
places stay until the services behind them publish a PQL schema, and the list only shrinks here too.

One place of this group is no plugin's read. The terminal client has a development switch for its
tests (`to_break` in `rust/psicl/src/driver.rs`, set by `PSICL_BREAK_QUERY`) that sends a query the
service refuses to `/graphql`. It is part of the program people run, not compiled out of it, so it
is counted; the list says so over that file's line. It stays whatever the services publish.

## The result rule

- A file has exactly the count its line says. More fails. Fewer fails too, with the words
  `lower the list`: a place that was removed cannot come back under an old count.
- A file without a line has none.
- A line for a file the check does not read fails.

When a place goes, lower its line in the same change, and delete a line that reaches none; then
lower the group's number in `CEILING` by as many. The check says what the line becomes, and then
what the number becomes.

## Only shrink

Two things hold the list to what it was: the ceiling, always, and a base, when one is given.

**The ceiling.** `CEILING` in the check holds three numbers, a group's total each, and they are the
totals of the list beside the check. For each group there are three cases:

| The list's total of a group | The check |
| --- | --- |
| more than its number in `CEILING` | fails: `more than the check's CEILING of N, and the list only shrinks` |
| fewer than its number | fails: `lower CEILING to N in the same change` |
| the same | holds |

So the three numbers always say what the list totals, a place that went cannot come back under an
old ceiling, and no group's total goes up unless its number in the check goes up. Raising a number
is a change to the check, and is reviewed as one. It is the ceiling of the list beside the check,
and is not applied to another list given with `--known`.

The numbers began at 42 pages, 47 plugins and 5 doors, 94 in all: the first list. They were raised
once, when the string `graphql` alone began to be counted. That found two places the tree held
already, one of pages (`packages/shared-ui/lib/plugins/authorized-graphql-plugin.ts`) and one of
plugins (the old sender's own endpoint, `packages/user/Host/plugin/http/src/lib.rs`), so the ceiling
became 43, 48 and 5: 96 in all. They were lowered when five old plugins stopped handing GraphQL text
on for their callers (those of Accounts, Registry, SetCode, Sites and Transact, a place each): 43,
43 and 5, 91 in all, in 48 files. They were lowered again when AuthDyn's old plugin left whole (a
place, and its file): 43, 42 and 5, 90 in all, in 47 files; and again when Home's page stopped
asking the accounts service itself whom an account's signing is done by (two calls of `asked` in
`packages/user/Home/ui/src/roles-hooks.ts`; the accounts client plugin reads it): 41, 42 and 5, 88
in all, in 47 files. And again when the old plugin of Packages left whole (three places, in its one
file): 41, 39 and 5, 85 in all, in 46 files; and again when Home's page stopped asking the accounts
service itself what an account given by a hashed number is called (the one place of
`packages/user/Home/ui/src/main.ts`; the accounts client plugin asks its host): 40, 39 and 5, 84
in all, in 45 files. And again when the sign-in page stopped asking the accounts service in text
whether a name is an account (the one place of `packages/user/Supervisor/ui/src/sign-in/device.ts`;
it posts a prepared query to the service's `/pql`): 39, 39 and 5, 83 in all, in 44 files; and again
when the legacy frame stopped asking the branding service in text for the network's name (the
address and the helper's call in `packages/user/Supervisor/ui/src/utils.ts`; a prepared query to
the service's `/pql`): 37, 39 and 5, 81 in all, in 43 files. And again when the sign-in page
stopped asking the branding service in text whether the node still honours a session (the one place
of `packages/user/Supervisor/ui/src/sign-in/main.ts`; it posts the same prepared query and reads the
status): 36, 39 and 5, 80 in all, in 42 files; and again when Home's page stopped asking the
branding service in text which document is the network's profile (the one place of
`packages/user/Home/ui/src/brand.ts`; a prepared query to the service's `/pql`, through the dock's
own host): 35, 39 and 5, 79 in all, in 41 files. And again when the sign-in page stopped asking
the accounts service in text for an account's last transaction sequence (the one place of
`packages/user/Supervisor/ui/src/sign-in/owner-tx.ts`; a prepared query to the service's `/pql`):
34, 39 and 5, 78 in all, in 40 files. And again when the billing app left the tree and its old
plugin with it (five places, in its two files): 34, 34 and 5, 73 in all, in 37 files.

One line of the list went up with that change, and it is accepted with it. The admin page asks the
chain who bills where it had named the app, so
`packages/local/XAdmin/ui/src/hooks/use-server-specs.ts` went from one place to two; a file beside
it that held one place left (`use-network-variables.ts`), so the pages' number did not move. A run
of the check with the list of before that change as its base names that line and no other. The line
returns to one when the admin page reads who bills by prepared query:
https://github.com/gofractally/psibase/issues/3736.

They were lowered again when the vault's pages stopped asking the signing service in text for an
account's record (the one place of `packages/user/Vault/ui/src/cli-login/chain-record.ts`; the
pages' one prepared query of the record, to the service's `/pql` through the vault's own host): 33,
34 and 5, 72 in all, in 36 files; and again when the old plugin of Branding left whole (a place,
and its file): 33, 33 and 5 now, 71 in all, in 35 files.

**`--base FILE`**, an older list. A line that is not in the base, or is higher than in the base,
fails. To hold a change to the list it started from:

```sh
git show <base>:tools/direct-graphql/known.txt > older.txt
python3 -I tools/check-direct-graphql.py . --base older.txt
```

The line `only shrink:` over the result says what was found of the two. Of the ceiling:
`within the check's CEILING`, `NOT THE CHECK'S CEILING (below)` or, for another list than the
check's own, `NO CEILING` with the path of the check's own list. Of the base:
`within the base given`, `NOT WITHIN THE BASE GIVEN (below)` or
`NOT CHECKED AGAINST A BASE (no --base)`.

**What is not held.** The build's test `direct-graphql-check` gives no base: it has no older list to
give. The check's last lines say so each time (`NOT CHECKED AGAINST A BASE`). Without a base:

- **A swap inside one group passes.** One place out of one file and a new place in another file of
  the same group, with the list changed for both, leaves the group's total what it was. The ceiling
  does not see it. A base does: the new file's line `was added to the list`. Whoever lands a change
  that touches the list runs the two lines above.
- **A swap inside one file passes always**, with a base too. One place out and another in leaves the
  file's count what it was. The list holds a number a file, and does not know one place from
  another.

`--write-known FILE` writes the list the tree would hold to, with its headings and with what the
check says of one file over that file's line; nothing is judged then. The first list was written so.

## When the check is red and your code asks nothing

The check counts spellings, and honest code can spell the address and ask nothing: a comparison, a
message, a label. There are two honest ways out. The check has no switch that lets a line pass.

**1. Write the line so that it is not counted.** A string that is only compared is not counted, and
the check knows a comparison by what stands right before the string: `endsWith(`, `startsWith(`,
`includes(`, `==`, `!=` or `case` (in Rust `ends_with(`, `starts_with(`, `contains(`, `==`, `!=`);
or right after it: `==`, `!=` or `=>`. Where the string begins its own line, as a formatter wraps a
long comparison, what ends the code line before it is looked at. A string that goes on after the
address is not the address either, unless `?`, `/` or `#` is what follows.

| Counted | Not counted |
| --- | --- |
| `["/graphql", "/pql"].includes(path)` | `path === "/graphql" \|\| path === "/pql"` |
| `url === base + "/graphql"` | `url.endsWith("/graphql")` |
| a message, `"no answer at /graphql"` | `"no answer at /graphql of the service"` |
| `if let BodyTypes::Graphql(text) = body` | a `match` arm, `BodyTypes::Graphql(text) => ...` |
| test support in a folder named `testing` | a folder named `test` or `tests`, or a file named `*.test.ts` |

**2. Add the place to the list**, where the line cannot honestly be written otherwise: a literal
type `"/graphql" | "/pql"`, `text.replace("/graphql", "/pql")`, a label `title="POST /graphql"`, a
member of an interface that is named as a helper is. Raise the file's line and the group's number in
`CEILING` in the same change, and say in the commit message which line it is and why it asks
nothing. That is a change to the check and is reviewed as one. Under `--base` it shows as a line
that was added, which it is.

**A file that was renamed.** The list names files, so rename the file's line in the same change.
Until then the check says of the old path `delete its line` and of the new one `is not on the list`.
Under `--base` the renamed line fails as `was added to the list`, because the base has the old path.
Rename that line in `older.txt`, the copy of the older list, before giving it as the base, and say
so in the change.

**An app made from the template.** The plugin of `package-templates/basic-01` calls the old sender,
and its line is on the list. An app made from that template in this tree has the same call in a new
file, which no list has, so it is red from its first commit. That is the rule at work: take the call
out of the new app and read through a client plugin. The template is what has to change.

## What it cannot see

The check reads lines of text. It does not follow a value or a call.

- **A query built or sent by another crate's helper.** A plugin that calls a function of another
  crate, which calls the sender, is counted where the sender's call is written and nowhere else; and
  there only if the check reads that crate, which the next item is about.
- **A plugin in a folder of another name.** A plugin's source is known by the name of a folder above
  it: `plugin`, `client-plugin`, `cli-view`, a name that ends `-client-plugin` or `-cli-view`, and
  the folders the table of "What is read" names. A crate in a folder of any other name is not read
  at all, whatever it sends: a folder named `plugins`, for one. Of the crates that use a plugin
  library and are no test's, four lie so today, and none holds a place (run with each given as
  `--client-plugins`): the example app's terminal view in `examples/todo/cli`, which new apps copy;
  two crates that client plugins share, `packages/user/ClientPicture` and
  `packages/system/AuthSig/record`; and the admin page's component, `packages/local/XAdmin/ui/wasm`.
- **Three spellings of a body made as GraphQL text.** Only `BodyTypes::Graphql(` is counted, and
  only on a line that holds no `=>`. Not counted: the variant handed on as a function
  (`text.map(BodyTypes::Graphql)`); the variant brought in by a `use` and written short
  (`use ...::BodyTypes::Graphql;`, then `Graphql(text)`); a body made on a line that holds `=>`
  (`Some(text) => post(BodyTypes::Graphql(text))`). A body of another kind sent to the string
  `graphql` is counted for the string (`endpoint: "graphql".to_string()`).
- **A helper, or the old sender, under another name.** One imported `as` another name
  (`use ...::post_graphql_get_json as ask;` in a plugin too), or handed on as a value
  (`let send = server::post_graphql_get_json;`): the place that hands it on is not a call, and what
  is done with it further on is not seen.
- **The old sender's name and its `(` on two lines.** In a plugin a call is the name and `(` on one
  line, as the formatter writes it.
- **The helper `graphql` through another module.** Its calls are counted where the source imports
  the name, in braces, from a module file named `graphql`, in whatever folder. Imported through an
  index that hands it on (`from "@shared/lib"`), as a member of a whole module (`import * as lib`,
  then `lib.graphql(...)`) or by `await import(...)`, its calls are not counted.
- **GraphQL text handed to an old plugin's `graphql` function as a member.** Where the function is
  named by the string `graphql` it is counted. Where it is reached as a member of a plugin's object
  (`plugins.invite.authorized.graphql`, called or handed to a hook) nothing is counted: the one
  string behind all such members is in
  `packages/shared-ui/lib/plugins/authorized-graphql-plugin.ts`, and it is one place however many
  pages use it.
- **A page source the check does not read.** One with another ending (`.vue`, `.svelte`); one
  outside the three folders of pages and outside every folder given with `--pages`; one in a folder
  whose name is among those never read, so a page at `ui/src/pages/build/list.tsx` is not read
  (`build`), nor is one under a folder named `external`, `target`, `generated`, `pkg` or `test`.
- **The callers of a function of one file**, but for the two in the table. A function that spells
  the address once and is called many times in its file is one place.
- **An address that no one string spells**: put together from parts (`"/" + door`), read from a
  setting, or taken from a value made elsewhere. A constant that spells it is one place, where it is
  spelled, however many requests use it.
- **Four spellings of the address that one string does spell.** Each can be a working request, and
  none is counted:
  - a value put in right after the address: `` `${origin}/graphql${search}` ``;
  - the string `graphql` with `?`, `/` or `#` after it: `"graphql?query="`,
    `new URL("graphql/", base)`;
  - the address before an escaped quote, as in text written as JSON: `"{\"path\":\"/graphql\"}"`;
  - the address before a space, as in the first line of a request: `"POST /graphql HTTP/1.1"`.
- **Honest lines that the counted spellings turn red**, of two kinds. "When the check is red and
  your code asks nothing" gives the two ways out; which one a line has is said here.
  - The string `graphql` alone is counted wherever it is not compared: as a key
    (`queryKey: ["graphql", id]`), a label (`language="graphql"`), a member's name
    (`plugin["graphql"]`), a literal type (`"graphql" | "pql"`), a message. A message can be given
    more words (`"graphql failed"` is not counted). The others are what they are, and go on the
    list.
  - The address is counted where a call only looks at it and is not one the check knows for a
    comparison (`path.indexOf("/graphql")`, `url.split("/graphql")`, `strip_suffix("/graphql")`,
    `matches!(path, "/graphql")`, the first pattern of `"/graphql" | "/pql" =>`); and, with `/`, `?`
    or `#` after it, outside any string too: in a regular expression (`/\/graphql/.test(path)`) and
    in the text between tags. Where a comparison the check knows says the same
    (`path.includes("/graphql")`, `path == "/graphql"`), write that; the others go on the list.
- **A new helper that is handed its address**, in its own file. Its callers are seen where they
  spell the address.
- **A host's own reads.** A host that asks for itself through its own door adds no address: the
  door's one address is what is counted. The page host has eight such reads today, in `host/host.ts`
  and `host/publish-roots-doors.ts` of the Supervisor's page, each handing its text to the door as
  GraphQL. A ninth would not be seen.
- **Where a client plugin's read ends.** Which services still answer at `/graphql` is not in the
  sources of the hosts.
- **Comments and strings it cannot tell.** A comment that begins after code and runs over several
  lines is read as code from its second line. So is the text of a string that runs over several
  lines. That is for what is counted in such a line: a place spelled there is counted. It is not so
  for the two lines that begin a Rust test module, which are taken only where they stand in code. A
  quoted word inside another string (`"say 'graphql' twice"`) is taken for a string of its own.
- **Test code it cannot tell.** A test outside a `#[cfg(test)]` module, or a test module in a file
  whose name does not say so, is read as product. So is a test module under another attribute
  (`#[cfg(all(test, feature = "mock"))]`), and one whose `{` stands on the line after its name.
- **Other languages.** A script inside an `.html` file, and a plugin that is not Rust.

## Its tests

`test_check.py` runs the check on small source trees it makes in a folder of its own and removes
when each test ends. Four of the tests make such a tree a git checkout. They run git without the
five variables named under "What is read", so the tests started from a hook write into the tree they
made, and into no checkout they were started in: not into its index, and not into its store of
objects. One test reads the list beside the check, and no source of the real tree.

```sh
python3 -I tools/direct-graphql/test_check.py
```
