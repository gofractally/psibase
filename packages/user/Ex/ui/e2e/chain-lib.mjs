// WHAT THE EXCHANGE'S NODE WALKS SHARE: where the walk's chain is, and how a walk asks its keeper (chain.mjs).
//
// ONE RUN FOLDER, a constant: everything a run makes is under it (its CA, the chain's directory, the copies of the
// walk scripts it runs, pictures), and the keeper removes it when it ends. The keeper takes no path from outside.
//
// ANOTHER'S CHAIN, FOR ONE RUN OF A WALK (a gate machine's own, or another walk's keeper's). The environment
// names it, all six or none:
//   EX_WALK_HOST        the chain's name (an app is at <app>.<name>)
//   EX_WALK_PORT        its https port, at this machine
//   EX_WALK_RUN         the folder that holds its hand-off, `handoff.json` (below), and, where it has a keeper of
//                       this shape, `keeper.sock`. A walk writes nothing there and removes nothing there.
//   EX_WALK_CA          the folder that holds its certificate authority, `ca.pem`
//   EX_WALK_OUT         a folder of the walker's own for what a walk writes (its note of the tokens it made, the
//                       model's vector, pictures); made when it is not there
//   EX_WALK_PROXY_PORT  the port, at this machine, of a proxy that takes the chain's names to the node (WebKit and
//                       the command line go through it). 0: there is none; the command line then finds the name
//                       as the machine does, and WebKit is not walked.
// What a walk reads of `handoff.json`: `playwright` (a folder that holds node_modules/playwright-core),
// `network.chainDir` (a folder that holds the node's certificate, `tls.leaf.pem`), `network.caCert`,
// `tools.psibase`, `keys.active` (the key file the producer's account, `prod`, signs with), and `keeper` where
// there is one. With no keeper the command line is given the hand-off's `token`, where the chain answers it only
// as the admin, and no token where the hand-off has none.
// THE KEEPER AND ITS ASKER REFUSE TO RUN WITH THESE (chain.mjs, chain-ask.mjs): the folder the keeper removes is
// only ever the constant.
//
// NO NAME SERVER IS ASKED. The chain's name is lvh.me-shaped (to WebKit every *.localhost host is a site of its
// own, Tokens ui/e2e/accept-all.mjs), and nothing looks it up: Chromium is told the names are this machine and
// that no other name is anywhere; WebKit and the command line go through the keeper's proxy, which takes the
// chain's names to the node and refuses, and lists, every other name.
import { execFile } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";

const GIVEN = ["EX_WALK_HOST", "EX_WALK_PORT", "EX_WALK_RUN", "EX_WALK_CA", "EX_WALK_OUT", "EX_WALK_PROXY_PORT"];
/** The chain is another's, named by the environment for this run. */
export const OTHERS = GIVEN.some((name) => process.env[name] !== undefined);
if (OTHERS && !GIVEN.every((name) => process.env[name])) throw new Error(`another's chain is named by all of ${GIVEN.join(", ")}; not given: ${GIVEN.filter((name) => !process.env[name]).join(", ")}`);
export const RUN = OTHERS ? process.env.EX_WALK_RUN : "/tmp/ex-walk-h5";
export const HOST = OTHERS ? process.env.EX_WALK_HOST : "exh5.lvh.me";
export const PORT = OTHERS ? Number(process.env.EX_WALK_PORT) : 8641;
export const PROXY_PORT = OTHERS ? Number(process.env.EX_WALK_PROXY_PORT) : 8642;
if (!Number.isInteger(PORT) || PORT < 1 || !Number.isInteger(PROXY_PORT) || PROXY_PORT < 0) throw new Error(`EX_WALK_PORT and EX_WALK_PROXY_PORT are port numbers (${process.env.EX_WALK_PORT}, ${process.env.EX_WALK_PROXY_PORT})`);
export const ROOT = `${HOST}:${PORT}`;
export const PROXY = `http://127.0.0.1:${PROXY_PORT}`;
export const CA = OTHERS ? process.env.EX_WALK_CA : path.join(RUN, "ca");
/** Where a walk writes what is its own: the run folder, or with another's chain the walker's own folder. */
export const OUT = OTHERS ? process.env.EX_WALK_OUT : RUN;
export const CHAIN = path.join(RUN, "chain");
export const KEEPER = path.join(RUN, "keeper.sock");
export const HANDOFF = path.join(RUN, "handoff.json");
export const originOf = (app) => `https://${app}.${ROOT}`;

/** Chromium: the chain's names are this machine, and no other name is any address (nothing is looked up). */
export const ONLY_THIS_MACHINE = `--host-resolver-rules=MAP ${HOST} 127.0.0.1, MAP *.${HOST} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;

/** What the keeper wrote when the chain was up: the hand-off of part 1, and the walk's own additions. */
export const handOff = () => {
    if (!fs.existsSync(HANDOFF)) throw new Error(`no chain is up: ${HANDOFF} is not there (start one: node chain.mjs)`);
    return JSON.parse(fs.readFileSync(HANDOFF, "utf8"));
};

/** One question to the keeper, which holds the admin's browser: `{ cmd, ... }`, answered `{ ok, ... }`. */
export const keeper = (question, ms = 120000) =>
    new Promise((resolve, reject) => {
        const socket = net.connect(KEEPER);
        let text = "";
        const timer = setTimeout(() => socket.destroy(new Error(`the keeper did not answer ${question.cmd} in ${ms / 1000} s`)), ms);
        socket.on("connect", () => socket.write(`${JSON.stringify(question)}\n`));
        socket.on("data", (chunk) => (text += chunk));
        socket.on("end", () => {
            clearTimeout(timer);
            try {
                const said = JSON.parse(text);
                if (said.ok) resolve(said);
                else reject(new Error(`the keeper: ${said.error}`));
            } catch {
                reject(new Error(`the keeper answered ${text.slice(0, 200)}`));
            }
        });
        socket.on("error", (e) => (clearTimeout(timer), reject(new Error(`the keeper cannot be asked (${e.message}): is chain.mjs running?`))));
    });

/**
 * The chain's command line, signed with the producer's account's key (the hand-over's stand-in for a person's
 * key, part 1) and asked as the admin (a chain that asks every visitor to sign in answers nobody else). Through
 * the keeper's proxy: the name is not looked up.
 */
export const cli = async (args, input) => {
    const hand = handOff();
    // (A chain with no keeper: the hand-off's own token, or none where it has none.)
    const token = hand.keeper ? (await keeper({ cmd: "token" })).token : hand.token;
    return new Promise((resolve) => {
        const child = execFile(
            hand.tools.psibase,
            [...args, "-a", `https://${HOST}:${PORT}/`, "--ca", hand.network.caCert, ...(token ? ["--token", token] : [])],
            { encoding: "utf8", timeout: 600000, maxBuffer: 64 << 20, env: PROXY_PORT ? { ...process.env, HTTPS_PROXY: PROXY, https_proxy: PROXY } : process.env },
            (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, said: `${out}${err}` }),
        );
        if (input !== undefined) child.stdin.end(input);
    });
};
/** Actions pushed as the producer's account, in one transaction. A refusal ends the walk with the chain's words. */
export const pushAsProducer = async (actions) => {
    const hand = handOff();
    const r = await cli(["push", "--sign", hand.keys.active, "--sequenced", "-"], JSON.stringify(actions));
    if (r.code !== 0) throw new Error(`the chain refused ${actions.map((a) => `${a.service}.${a.method}`).join(", ")}: ${r.said.replace(/\s+/g, " ").trim().slice(-600)}`);
    return r.said;
};
