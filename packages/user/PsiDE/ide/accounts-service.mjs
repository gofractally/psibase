// The production Accounts pair is implemented in C++. Both modules and the
// reflection helper use exactly the public headers from the same snapshot.
import { bytes } from "./sdk/input.mjs";
import { sha } from "./cargo-driver.mjs";
import { compileCppService } from "./cpp-service.mjs";
import { generateSchemas } from "./cargo-schema.mjs";
import { optimizeService } from "./cargo-opt.mjs";
const text = new TextDecoder("utf8", { fatal: true });
const utf8 = (value) => new TextEncoder().encode(value);
const helper = String.raw`
#include <psibase/dispatch.hpp>
#undef PSIBASE_DISPATCH
#define PSIBASE_DISPATCH(S)
#include "RAccounts.cpp"
#include "common/schema.cpp"
#include <psio/graphql/pql_client.hpp>

extern "C" void __wasm_call_ctors();
extern "C" void start(std::uint64_t) { __wasm_call_ctors(); }
extern "C" void called() {}
template<class Service> std::string schema() {
  std::vector<psibase::ServiceSchema::Collision> collisions;
  auto data = psibase::ServiceSchema::make<Service>(Service::service, &collisions);
  if (!collisions.empty()) __builtin_trap();
  data.checkValid();
  return psio::to_ijson(data);
}
extern "C" __attribute__((export_name("pside_schema")))
std::uint64_t reflect(std::uint32_t index) {
  if (!index) __wasm_call_ctors();
  using Query = psio::graphql::pql::service<SystemService::AccountsQuery>;
  auto bytes = new std::string(index == 2 ? psio::graphql::pql::to_sdl(Query::schema()) :
      index ? schema<SystemService::RAccounts>() : schema<SystemService::Accounts>());
  return (std::uint64_t(bytes->size()) << 32) | std::uintptr_t(bytes->data());
}
`;
export async function buildAccountsServices(
  sources,
  files,
  platform,
  tools,
  log,
) {
  const project = new Map(),
    headers = new Map();
  function source(path) {
    const data = sources.get(path);
    if (!(data instanceof Uint8Array) || !data.length)
      throw Error("Missing Accounts source " + path);
    text.decode(data);
    return data;
  }
  for (const name of ["Accounts", "AccountIndex", "RAccounts"]) {
    const path = "services/system/" + name + ".hpp";
    headers.set(path, source("include/" + path));
  }
  for (const { name, sha256, size } of platform) {
    if (
      !/^[0-9a-f]{64}$/.test(sha256) ||
      !["Rpc.cpp", "HttpUtil.hpp", "HttpHeaders.cpp", "schema.cpp"].includes(
        name,
      )
    )
      throw Error("Invalid platform input");
    const data = await bytes("cargo/files/" + sha256);
    if (data.length !== size || (await sha(data)) !== sha256)
      throw Error("Damaged PSIDK input " + name);
    project.set("services/common/" + name, data);
  }
  project.set("services/Accounts.cpp", source("src/Accounts.cpp"));
  project.set("services/RAccounts.cpp", source("src/RAccounts.cpp"));
  project.set(
    "services/query.cpp",
    utf8(
      '#include "RAccounts.cpp"\n#include "common/Rpc.cpp"\n#include "common/HttpHeaders.cpp"\n',
    ),
  );
  project.set("services/schema.cpp", utf8(helper));
  const compile = (name) =>
    compileCppService(
      project,
      "services/" + name + ".cpp",
      log,
      undefined,
      undefined,
      false,
      headers,
    );
  const results = await generateSchemas(
    await compile("schema"),
    [
      ["schema/accounts.json"],
      ["schema/accounts+1.json"],
      ["schema/schema.graphql"],
    ],
    null,
    (i, data) => {
      const value = text.decode(data);
      if (i === 2) {
        if (!/\btype Query\s*\{/.test(value))
          throw Error("Missing Accounts query root");
        return;
      }
      const schema = JSON.parse(value);
      if (
        schema.service !== (i ? "accounts+1" : "accounts") ||
        !schema.actions?.[i ? "serveSys" : "getAccount"]?.params
      )
        throw Error("Invalid Accounts schema");
      files.set(
        i ? "server/query.schema.json" : "server/service.schema.json",
        utf8(JSON.stringify(schema) + "\n"),
      );
    },
    "cpp",
  );
  for (const [path, data] of results) files.set(path, data);
  for (const [name, role] of [
    ["Accounts", "service"],
    ["query", "query"],
  ]) {
    const linked = await compile(name);
    log("wasm-opt  " + name);
    files.set(
      "server/" + role + ".wasm",
      tools.finish(await optimizeService(linked)),
    );
  }
}
