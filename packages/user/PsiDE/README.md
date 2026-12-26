# PsiDE

[Set up the editor](ide/SOURCE.md) from a matching SDK kit or a network that serves its pinned inputs. The browser IDE, build and verification drivers, examples and tests live in [ide](ide). The platform tree keeps the SDK manifest under version control. Compilers and prepared modules are restored and checked locally.

- [Using the IDE](ide/README.md) covers project starters, the disconnected Home workspace, testing and App Store publication.
- [Git in Home](../Git/README.md) explains app-scoped repositories, sharing local versions, offline copies and Vault signing.
- [Git and GitHub](ide/GITHUB.md) covers local branches, merges, rebasing, history transfers and snapshot sync.
- [The project agent](ide/AI-assistant.md) describes model connections, source access and reviewed drafts.
- [The application test chain](test-chain/README.md) describes deterministic scenario testing against the bundled services.

The [client plugin](client-plugin) and [terminal view](cli-view) run in the platform. The [native clpsi commands](../../../rust/clpsi/src) invoke a trusted local SDK. Home handles account and permission requests. Its offline launcher opens only the isolated local edition of PsiDE.

To exercise the installed experience in a disposable browser profile, build the Home UI and use an uncompressed PsiDE site assembled with `--with-tools`. Set `PSIDE_SITE` to the absolute path of its `site` directory. From `packages/user/Home/ui` run `PSIDE_FULL=1 yarn node e2e/offline-ide.mjs`. The test stops the server and quits the browser before reopening offline. Use `WALK_BROWSER=webkit` for the other browser engine. The harness expects Playwright Core, the selected browser and a test certificate as shown in the test file.
