# Building Packages

A [psibase package](../../../specifications/data-formats/package.md) may be composed of one or more crates. It can be built by `cargo psibase package` or installed on a running chain with `cargo psibase install`.

`cargo psibase` reads the `[package.metadata.psibase]` section of `Cargo.toml`. At the minimum, `package-name` must be specified.

## Available fields

In the top-level crate:

- `package-name`: Required.
- `services`: A list of services to include in the psibase package.

In any crate that builds a service:

- `server`: The value is a crate which will handle HTTP requests sent to this service. The other crate will be built and included in the current package. If HTTP requests are handled in the base service, it should reference the service. Can be omitted if service serves no HTTP requests.
- `plugins`: A list of crates to build with `cargo component` and upload onto this service. A plugin whose `[package.metadata.component] package` is `<namespace>:<name>` is served at `/<name>.wasm` (`host:login-prompt` is `/login-prompt.wasm`). Any duplicate data path on a service, including plugin paths and files from `data` directories, is an error. Unknown fields are rejected.
- `flags`: [Flags](../../../specifications/data-formats/package.md#serviceservicejson) for the service.
- `stack-size`: The size of the service's stack in its linear memory, in bytes: what the linker of the service's module is told. A service that says nothing gets the linker's default, which is 1 MiB: such a module starts with at least 17 pages of 64 KiB. The stack lies first in memory, below the service's data, so a service that runs out of it traps; a service with a small stack starts with little memory (16 KiB of stack and little data make a module of one 64 KiB page). `0` and a number that is no multiple of 16 are refused (the stack pointer is kept aligned to 16 bytes); nothing else is judged: whether the stack is large enough is the service's to measure. The key is read from the manifest, so the module is the same from whatever directory it is built. A `rustflags` entry of a cargo configuration file (`-C link-arg=-zstack-size=...`) is found from the working directory instead, and a build started anywhere else silently gets the default stack: do not set the stack that way. A `cargo psibase` from before this key refuses a manifest that has it (`unknown field`), which is wanted: it would otherwise build the service with another stack and say nothing.
- `data`: An array of `{src, dst}` paths to upload to the service's subdomain. `src` is relative to the location of Cargo.toml. If `src` is a directory, its contents will be included recursively.
- `site-store`: Where the service's `data` is kept on chain. `"sites"` (what a service gets that says nothing): each file is stored in the `sites` service. `"files"`: the files become the folder `site` of the service account's files in the Files app (`ipfs`), and the service's own server serves them with `serve_site(&request, "site")`. An install uploads only the chunks the chain does not have, and switches the folder in the same transaction that sets the package's code, so the pages and the code change together. Single-page routing and a content policy are the files `_spa` and `_csp` of the folder. The package must depend on `Ipfs`.

In top-level crate or any crate that builds a service:

- `postinstall`: An array of actions to run when the package is installed. Actions from a single `postinstall` will be run in order. The order of actions from multiple crates is unspecified.
- `dependencies`: Additional packages, not build by cargo, that the package depends on.

## Example

./Cargo.toml

```toml
[package]
name = "example"
version = "0.1.0"
description = "An example package"

[package.metadata.psibase]
# (required) Builds example.psi (<package-name>.psi (case-sensitive))
package-name = "example"
# package includes `service1` service
services = ["service1"]

[package.metadata.psibase.dependencies]
HttpServer = "0.29.0"
```

./service/Cargo.toml

```toml
[package]
name = "service1"
version = "0.1.0"
description = "A service to be included in the package"

[package.metadata.psibase]
# Most services besides the core system services don't need extra flags.
flags = []
# (optional) The service's stack, in bytes. Without it: the linker's default.
stack-size = 65536
# This service handles its own HTTP requests
server = "service1"
# Plugin for the front end
plugins = ["service1-plugin", "service1-admin"]
# Upload the UI
data = [{src = "../ui/dist", dst = "/"}]
# Run the service's init action.
postinstall = [{sender="service1", service="service1", method="init", data={}}]
```
