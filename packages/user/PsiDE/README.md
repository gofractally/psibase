# PsiDE

[Set up the editor](ide/SOURCE.md) from a matching SDK kit or a network that serves its pinned inputs. The browser IDE, build and verification drivers, examples and tests live in [ide](ide). The platform tree keeps the SDK manifest under version control. Compilers and prepared modules are restored and checked locally.

- [Using the IDE](ide/README.md) covers project starters, the disconnected Home workspace, testing and App Store publication.
- [Git in Home](../Git/README.md) explains app-scoped repositories, sharing local versions, offline copies and Vault signing.
- [Git and GitHub](ide/GITHUB.md) covers local branches, merges, rebasing, history transfers and snapshot sync.
- [The project agent](ide/AI-assistant.md) describes model connections, source access and reviewed drafts.
- [The application test chain](test-chain/README.md) describes deterministic scenario testing against the bundled services.

The [client plugin](client-plugin) and [terminal view](cli-view) supply the app commands. The separate [native psidk](https://github.com/gofractally/psisdk/tree/codex/canonical-psidk) runs local development workflows. Home handles account and permission requests. Its offline launcher opens only the isolated local edition of PsiDE.

To exercise the installed experience in a disposable browser profile, build the Home UI and use an uncompressed PsiDE site assembled with `--with-tools`. Set `PSIDE_SITE` to the absolute path of its `site` directory. From `packages/user/Home/ui` run `PSIDE_FULL=1 yarn node e2e/offline-ide.mjs`. The test stops the server and quits the browser before reopening offline. Use `WALK_BROWSER=webkit` for the other browser engine. The harness expects Playwright Core, the selected browser and a test certificate as shown in the test file.

## Terminal commands

`clpsi pside` opens the installed app's terminal view. The terminal hosts the same
command protocol for every account. Run `clpsi pside help` to see the installed version.
For a local project or release, name the folder you want to share.

```sh
clpsi pside sdk
clpsi pside new hall --template rust -o hall.zip
clpsi pside audit ./hall
clpsi pside deps ./hall
clpsi pside test tickets --report json
clpsi pside efficiency tickets
clpsi pside locate ./debug --module site/hall.wasm --offset 0x123
clpsi pside compare ./original ./rebuilt
clpsi pside deploy ./release --account hall
```

Extract the starter ZIP into `hall` before auditing it. Audit checks layout and
pins. Locate reads embedded DWARF from a selected core Wasm file up to
4 MiB. Supply the absolute byte offset in the module. The plugin never
executes the module or opens a path found in its debug symbols.
The deps command checks local interface and library digests. Compare reads
the supplied files in chunks and rejects extra paths, missing files or changed
bytes. Give the folders distinct names. The host can omit hidden files.
Comparison alone cannot prove how either folder was built.

Deployment first previews the files, listing and CID. Review them before
repeating the command with `--publish CID`. Files and App Store approvals
still apply. Multi-account releases and files over the Files limit need a
separate publishing workflow. No approval can be supplied by another app.

`clpsi pside build PROJECT` checks the source and reports its fingerprint,
then exits unsuccessfully because this host cannot run the toolchain.
Use the editor or `psidk build` and `psidk verify` for compilation and
independent reproduction. Browser automation, the coding agent and interactive
debugging use the editor or psidk. A single `clpsi pside ask` request also
requires model sharing, inference consent and a Vault HTTP provider.

## Test the terminal integration

From the platform root, build the client and view modules and run the account
loader test against a disposable local socket. It tests both arbitrary aliases
and the four app accounts with an empty executable search path. Node runs
the test fixture only.

```sh
(cd rust && cargo build --locked --release -p clpsi)
(cd packages/user && cargo build --locked --release --target wasm32-wasip1 \
  -p pside-client-plugin -p pside-cli-view -p git-client-plugin -p git-cli-view \
  -p github-client-plugin -p github-cli-view -p ai-client-plugin -p ai-cli-view)
node packages/user/PsiDE/ide/test/terminal-plugins.mjs \
  rust/target/release/clpsi packages/user/target/wasm32-wasip1/release
```
