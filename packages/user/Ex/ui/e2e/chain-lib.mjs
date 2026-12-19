// WHAT THE EXCHANGE'S NODE WALKS SHARE: where the walk's chain is, and how a walk asks its keeper (chain.mjs).
//
// ONE RUN FOLDER, a constant: everything a run makes is under it (its CA, the chain's directory, the copies of the
// walk scripts it runs, pictures), and the keeper removes it when it ends. Nothing here takes a path from outside.
//
// NO NAME SERVER IS ASKED. The chain's name is lvh.me-shaped (to WebKit every *.localhost host is a site of its
// own, Tokens ui/e2e/accept-all.mjs), and nothing looks it up: Chromium is told the names are this machine and
// that no other name is anywhere; WebKit and the command line go through the keeper's proxy, which takes the
// chain's names to the node and refuses, and lists, every other name.
import { execFile } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";

export const RUN = "/tmp/ex-walk-h4";
export const HOST = "exh4.lvh.me";
export const PORT = 8611;
export const PROXY_PORT = 8612;
export const ROOT = `${HOST}:${PORT}`;
export const PROXY = `http://127.0.0.1:${PROXY_PORT}`;
export const CA = path.join(RUN, "ca");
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
    const { token } = await keeper({ cmd: "token" });
    return new Promise((resolve) => {
        const child = execFile(
            hand.tools.psibase,
            [...args, "-a", `https://${HOST}:${PORT}/`, "--ca", hand.network.caCert, "--token", token],
            { encoding: "utf8", timeout: 600000, maxBuffer: 64 << 20, env: { ...process.env, HTTPS_PROXY: PROXY, https_proxy: PROXY } },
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
