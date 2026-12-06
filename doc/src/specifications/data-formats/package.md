# Package

A psibase package is a zip archive that contains the following files:

## meta.json

| Field              | Type   | Description                                                                                                   |
|--------------------|--------|---------------------------------------------------------------------------------------------------------------|
| name               | String | The name of the package                                                                                       |
| version            | String | The package version. Must conform to [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).        |
| scope              | String | Indicates whether the package is installed to the whole network (`"network"`) or to a single node (`"local"`) |
| description        | String | The package description                                                                                       |
| depends            | Array  | Other packages that this package depends on                                                                   |
| depends[n].name    | String | The name of the other package                                                                                 |
| depends[n].version | String | An expression that describes the compatible versions of the dependency                                        |
| accounts           | Array  | Accounts, including services, that are created by this package                                                |
| services           | Array  | Services provided by this package                                                                             |

### Semantic version matching

The `version` field in the dependency list is a string that holds a comma separated list of patterns: `[op] version, [op] version, ...`. The version can be a be a full semantic version, the major and minor versions, or just the major version. If the components of a prefix match the corresponding components of a non-prerelease version, it is considered an exact match.

- `^` matches any compatible version that is not older than the version given. This is the default.
- `~` only allows patch updates.
- Comparison operators `=`, `!=` , `<`, `<=`, `>`, `<=` are evaluated according to [semantic version precedence](https://semver.org/spec/v2.0.0.html#spec-item-11).
- Logical operators `&&` and `||` can be used to combine multiple expressions. `&&` has higher precedence than `||`
- Expressions can be grouped with `()`

Examples:
- `1`: matches `1.0.0` and `1.3.1`, but not `2.0.0` or `1.2.0-rc1`
- `>=1.1.2, <2.0.0` matches `1.1.3` and `2.0.0-beta`
- `>1, <3` matches all versions with major version 2, including prereleases

### Installation order

A package is installed after any packages that might be needed to install it. If the package has no postinstall script, then only the standard services that are used by the package installer are needed. It is an error if there is no possible install order that can satisfy this for all packages.

## service/&lt;service&gt;.wasm

A wasm file that will be deployed to the service account.

## service/&lt;service&gt;.json

Properties associated with a service.

| Field  | Type   | Description                                                       |
|--------|--------|-------------------------------------------------------------------|
| flags  | Array  | Can contain the following strings: `"isPrivileged"`, `"isVerify"`, `"allowSubjectiveMode"`, `"allowCallbackMode"` |
| server | String | The account that will handle HTTP requests for the service        |

### Flags

- `isPrivileged`: The service has access to restricted databases and host functions
- `isVerify`: The service can be used to verify signatures
- `allowSubjectiveMode`: A call that changes the run mode to subjective mode (`CallFlags::runModeRpc`) may name the service. Calls made from inside such a call are not checked
- `allowCallbackMode`: A call that changes the run mode to callback mode (`CallFlags::runModeCallback`) may name the service. Calls made from inside such a call are not checked

## data/&lt;service&gt;/*

Files that will be uploaded to the service's namespace within the the `sites` app, accessible from the service's subdomain.

## script/postinstall.json

Contains an array of actions that will be executed after the service is deployed.
