// THE CHAIN'S COMMAND LINE, FOR A WALK THAT PREPARES ITS OWN CHAIN: what the node's own socket lets a test do on a
// chain made for testing (act as any account), and nothing of a browser. Used by home.mjs and settings.mjs.
//
//   const { P, fuel } = chainTool({ cli, chainDir, host })
//   cli       the psibase command line (<build>/rust/release/psibase)
//   chainDir  the chain's directory: its `socket`, and `psi-token` (the network's token, written by demo-chain.sh)
//   host      the network's host name (PSIBASE_HOST)
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

export const chainTool = ({ cli, chainDir, host }) => {
    /** The chain's command line, as the node's own socket lets it act. A command that fails says what the node said. */
    const P = (args, input) => {
        try {
            return execFileSync(cli, [...args, "-a", `http://${host}/`, "--proxy", `unix:${path.join(chainDir, "socket")}`], { input, stdio: ["pipe", "pipe", "pipe"] }).toString();
        } catch (e) {
            throw new Error(`psibase ${args.slice(0, 3).join(" ")} failed: ${String(e.stderr ?? e.message).replace(/\s+/g, " ").trim().slice(-400)}`);
        }
    };
    /** The network's token (the one it bills in), as the chain's directory says it. */
    const token = () => Number(fs.readFileSync(path.join(chainDir, "psi-token"), "utf8").trim() || 1);
    const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "0" });
    const fromTreasury = (to, units, memo) =>
        P(["push", "-"], JSON.stringify([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token(), from: own("prod"), to, amount: { value: units }, memo, data: "", flags: 0, terms: 0 } }]));
    /**
     * Fuel for an account that is to act, from the treasury (the producer's own tokens), as boot-chain.sh gives it.
     * A BOOTED CHAIN FUELS ONLY ITS FIRST ACCOUNTS: any other that is to push an action of its own is refused,
     * "insufficient resource balance", until it is given this.
     * `units`: how much, in the token's smallest unit.
     */
    const fuel = (account, units = 50000000) => void fromTreasury({ trustee: "vserver", beneficiary: account, kind: 31, tag: "0" }, units, "fuel from the treasury");
    return { P, fuel };
};
