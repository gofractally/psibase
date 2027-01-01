# The client-state compliance audit

`tools/client-state-audit <build-dir>` holds every client plugin of a build to the checks of the
client-state pattern, from built artefacts only (the `.psi` packages of the build; never source text),
prints one table and exits 1 when the result rule below is broken. `ctest -R '^client-state-audit$'`
runs it on the build; `ctest -R '^client-state-audit-unit$'` runs the tool's own tests.

The rules the checks serve are the skill `psibase-client-state` (`.agents/skills/psibase-client-state/SKILL.md`).
This file says what is built.

## The checks

| Id | What fails it | Built |
|---|---|---|
| S1 | a value declared as text (an action's argument or result, an event, a row), unless the package's allow-file names it as real text | yes |
| S2 | REPORTED, never failed: an amount beside a bare token id (the type that joins them is undecided, gofractally/psibase#2545) | yes |
| S3 | bytes or a serialized record declared as text: a text member whose name says hash, key, proof, hex, json, config... | yes |
| S4 | the plugin's wasm imports anything but the host's `psi` (`send`, `log`, `now_ms`) and the six inert WASI calls; or it is a component | yes |
| S5 | a declared UI event with no bound on its packed size, or a bound above 2,048 bytes | yes |
| S6 | the plugin's own schema breaks S1 or S3 | not built: it needs a runner for the plugin's `schema` export. Its cell is `n` for every plugin |
| D1-D8 | the dynamic checks | by the harness (`packages/user/ClientStateAudit`), for a package whose chain test supplies a scenario: see below |
| D3 | (of those) after events, a read of the node for what the plugin already holds: a request it made before, or any read on events of a kind about entities it was sent before. A first sight may read what the views will need: the plugin is their model | the same |
| D9 | with the plugin's HOST holding each answer the plugin gives from its picture to the query service's (the host's debug mode), an answer that is not the query service's as of the same block | the same |
| D10 | the harness's host answering a plugin inside an entry into it (a plugin posts messages and returns; it is answered in a later entry). A plugin's only import is `psi.send`, so a plugin by itself cannot fail this in the harness: it guards the host and the runtime | the same |

A plugin's services are the schemas of its own package and, from any package, the service at the plugin's
account and its sub-accounts. A service whose API is HTTP only declares nothing the audit can read.
S5's size is an upper estimate from the declared type: a list, text or bytes has no bound unless it is
declared with one (`BoundedList`), and a record's `maxDynamicData` bounds what is in it.

Cells: `P` pass, `F` fail, `-` not run, `n` not built for anyone, `.` does not apply, `r` reported only. A
service's UI events are read from the file a build writes beside its schema
(`service/<account>.ui-events.json`); a service with no such file, or an empty one, declares none. Sizes (the service's
wasm, the plugin's wasm, the largest UI event) and the events declared by kind are reported, never failed.
Legacy plugins (`/plugin.wasm`) are named below the table and not audited.

A package's site files are brotli-compressed and Python's standard library reads none: a plugin's wasm is
unpacked by the `brotli` program (`--brotli`, or the one on `PATH`). Without one, S4 and the plugin's
size are `-`: not run, never passed.

## The package files it reads

Without `--declared`, every `.psi` file of the packages directory.

A build folder that is used again keeps the file of a package that has since left the tree. That
file is not this build's, and every tool that lists the folder reads it: this audit, other ctest
entries, `.github/scripts/publish.sh`. So the file has to go, and is not passed over by the one
check that noticed it. `cmake/RetiredPackages.cmake` removes it when the build is configured,
once the package is in that file's list: a package that leaves the tree is added there in the
change that removes it.

To tell such a file, the build writes, when it is configured, `<build-dir>/declared-packages.txt`:
the name of every package file it declares in the packages directory (`Accounts.psi`), one a
line, sorted. The ctest entry gives that file as `--declared FILE`, and by hand:

    tools/client-state-audit <build-dir> --declared <build-dir>/declared-packages.txt

With the option the audit

- reads only the package files the list names;
- FAILS for any other `.psi` file of the directory, with one line that names the file and its
  cure: "`<Name>.psi` is in the packages folder and this build does not declare it. A package
  that left the tree is added to cmake/RetiredPackages.cmake, which removes the file at the next
  configure." The file is not read, so its plugin has no row and no line of its own (such as "a
  new plugin ... fails S1");
- FAILS when the list names a file the directory does not hold, with a line that names it. Every
  package the build declares there is built by the default target, so a missing one is a build
  that did not make what it declares.

In the list a blank line is passed over. A line that is not a plain `<Name>.psi` (a path, `..`)
is refused: exit 2, and nothing is audited.

## Real text: the allow-files

`allow/<Package>.txt`, one leaf a line, as S1 prints it:

    <service> <action|result|event|row> <item> <member>

for example `tokens action transfer memo`. A line allows that one member, in that package (a line
that starts with `#` is a comment). Every other text member fails S1 until a reviewer says it is text.

## The result rule

Two files beside this one: `compliant.txt` (plugins that declared a picture and pass everything, a name a
line) and `known-noncompliant.txt` (`name: the checks it is known to fail`). The run FAILS when

1. a plugin in `compliant.txt` has an `F` or a `-` (not run is not a pass). A check that is not built for
   anyone (`n`: no runner exists, so it is run for no plugin) holds nobody back; the day its runner exists
   it answers `P`, `F` or `-` like the rest, and every plugin in the file passes it or leaves the file;
2. a plugin in neither file has an `F`: a new plugin comes in clean;
3. a plugin in `known-noncompliant.txt` fails a check its line does not name (it got worse);
4. a plugin in `known-noncompliant.txt` passes a check its line names, or that check no longer applies: the
   message says what to delete, so the list is kept true and shrinks as work lands;
5. a name is in both files, or names a plugin no package holds;
6. "only shrink" is broken: a name or a check in `known-noncompliant.txt` that is not in the `CEILING`
   constant of the tool (the first list), or, with `--base FILE`, not in that file (the same list as it is
   on the line being landed on: `git show <base>:tools/client-state/known-noncompliant.txt > FILE`).
   Without `--base` the run says "NOT CHECKED AGAINST A BASE".

Until a package can say so in its `meta.json`, a plugin "declares a picture" by being in `compliant.txt`.

## Adding a dynamic check (D1-D10)

Every check, static or dynamic, is one function in the tool, entered in its `CHECK` table by its id:

    def check(plugin: Plugin, context: Context) -> tuple[str, str]   # (value, words)

`value` is `P`, `F`, `-`, `.` or `r`; `words` is the first thing that is wrong, or why it was not run.
`plugin` gives the built artefacts (`account`, `package`, `services`, `wasm`); `context.build` is the
build directory and `context.result_file(package)` is `<build>/client-state/<Package>.json`, the file a
package's own chain test writes.

D1 to D10 are entered already, as `dynamic("D1")` and so on: each reads its member of that result file.
A harness therefore plugs in WITHOUT touching the tool: its `run` writes

    { "D1": "pass", "D2": "<the first difference>", "D3": "not-run", ... }

where `"pass"` is `P`, `"not-run"` or a missing member is `-`, and any other text is `F` with that text
as its words. No file is `-` ("needs the harness"). A check that needs more than the file replaces its
entry in `CHECK` with a function of the signature above. The result rule (`judge`) takes cells only and
does not change.

## The tool's own tests

`test/test_audit.py` (`python3 -I`), on the made-up artefacts of `test/fixtures/` (written by
`test/make-fixtures.py`): for each check an artefact that must fail it and one that must pass, named for
the fault; and the result rule, case by case.
