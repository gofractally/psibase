// ONE QUESTION TO THE CHAIN'S KEEPER (chain.mjs), from a shell.
//   node chain-ask.mjs stop                              the keeper stops its node and removes the run folder
//   node chain-ask.mjs refused                           the names the proxy was asked for and refused
//   node chain-ask.mjs install <Package.psi> [--reinstall]
//                                                        `psibase install` of that file, signed with the producer's
//                                                        account's key (what it depends on: the packages the node
//                                                        was booted from)
//   node chain-ask.mjs ask <service> <target> [body]     a service of the chain, asked as the admin (POST with a body)
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { OTHERS, RUN, cli, handOff, keeper } from "./chain-lib.mjs";

// (Another's chain is asked, stopped and installed on by its own keeper's asker, never by this one.)
if (OTHERS) {
    console.error("not asked: the environment names another's chain (EX_WALK_...). This asks only the keeper of chain.mjs: run it without them.");
    process.exit(2);
}

const [cmd, ...rest] = process.argv.slice(2);
if (cmd === "install") {
    const [file, ...more] = rest;
    const hand = handOff();
    // A package source of this one file: the file, and an index that names it (make_package_index.sh: its
    // meta.json, its SHA-256, and its handle in Files, which is what names the file to the chain).
    const source = path.join(RUN, "source");
    fs.mkdirSync(source, { recursive: true });
    const name = path.basename(file);
    fs.copyFileSync(file, path.join(source, name));
    const meta = JSON.parse(execFileSync("unzip", ["-p", file, "meta.json"], { encoding: "utf8" }));
    const ipfs = execFileSync(hand.tools.psibase, ["files", "id", file], { encoding: "utf8" }).slice(0, 59);
    fs.writeFileSync(path.join(source, "index.json"), JSON.stringify([{ ...meta, file: name, sha256: createHash("sha256").update(fs.readFileSync(file)).digest("hex").toUpperCase(), ipfs }]));
    const r = await cli(["install", "--package-source", source, "--package-source", hand.tools.packages, "-y", "--sign", hand.keys.active, ...more, meta.name]);
    console.log(r.said.split("\n").filter((line) => line.trim()).slice(-12).join("\n"));
    process.exit(r.code);
} else if (cmd === "ask") {
    const [service, target, body] = rest;
    const said = await keeper({ cmd: "ask", service, target, ...(body === undefined ? {} : { method: "POST", headers: { "Content-Type": body.trim().startsWith("{\"") ? "application/json" : "application/graphql" }, body }) });
    console.log(`${said.status} ${said.text}`);
} else if (cmd === "stop" || cmd === "refused" || cmd === "token") {
    console.log(JSON.stringify(await keeper({ cmd }), null, 2));
} else {
    console.error("usage: see the top of this file");
    process.exit(2);
}
