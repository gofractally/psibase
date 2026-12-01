// The demo page's script. Everything it knows about keys comes from
// host:vault, called through Supervisor like any plugin function.
import { getSupervisor, siblingUrl } from "/common/common-lib.js";

const $ = (id) => document.getElementById(id);
const supervisor = getSupervisor();
const HARDENED = 0x80000000;
const KEY = { seed: "demo", suite: "bip39-bip32-k1-v1", path: [HARDENED, 0], tweak: undefined, expected: undefined };

const vault = (method, params = []) =>
    supervisor.functionCall({ service: "host", plugin: "vault", intf: "keys", method, params });

const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const unhex = (text) => Uint8Array.from(text.match(/.{2}/g) ?? [], (b) => parseInt(b, 16));

$("o-app").textContent = location.host;
$("o-sup").textContent = new URL(siblingUrl(null, "supervisor", null)).host;
$("o-vault").textContent = new URL(siblingUrl(null, "vault", null)).host;

const fail = (e) => {
    $("error").hidden = false;
    $("error").textContent = e?.message ?? String(e);
};

const WORDS = {
    "signed-out": "you are not signed in to this app",
    none: "this account has no vault in this browser yet",
    locked: "locked",
    unlocked: "unlocked",
    unavailable: "could not be reached",
};

// The compressed public key as a WebCrypto verification key is not
// possible for secp256k1, so the check uses a small verifier of the
// page's own: the curve arithmetic, nothing from the vault.
const P = 2n ** 256n - 2n ** 32n - 977n;
const N = 0xfffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141n;
const G = [0x79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798n, 0x483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8n];
const mod = (a, m = P) => ((a % m) + m) % m;
const pow = (b, e, m) => { let r = 1n; b = mod(b, m); while (e > 0n) { if (e & 1n) r = (r * b) % m; b = (b * b) % m; e >>= 1n; } return r; };
const inv = (a, m) => pow(a, m - 2n, m);
const add = (p, q) => {
    if (!p) return q; if (!q) return p;
    const [x1, y1] = p, [x2, y2] = q;
    if (x1 === x2 && mod(y1 + y2) === 0n) return null;
    const l = x1 === x2 ? mod(3n * x1 * x1 * inv(2n * y1, P)) : mod((y2 - y1) * inv(x2 - x1, P));
    const x3 = mod(l * l - x1 - x2);
    return [x3, mod(l * (x1 - x3) - y1)];
};
const mul = (k, p) => { let r = null; while (k > 0n) { if (k & 1n) r = add(r, p); p = add(p, p); k >>= 1n; } return r; };
const big = (b) => BigInt("0x" + hex(b));
const point = (compressed) => {
    const x = big(compressed.slice(1));
    let y = pow(mod(x * x * x + 7n), (P + 1n) / 4n, P);
    if ((y & 1n) !== BigInt(compressed[0] & 1)) y = P - y;
    return [x, y];
};
const verify = (signature, digest, publicKey) => {
    const r = big(signature.slice(0, 32)), s = big(signature.slice(32));
    if (r <= 0n || r >= N || s <= 0n || s >= N) return false;
    const w = inv(s, N), z = big(digest);
    const at = add(mul(mod(z * w, N), G), mul(mod(r * w, N), point(publicKey)));
    return !!at && mod(at[0], N) === r;
};

let publicKey;

const refresh = async () => {
    $("error").hidden = true;
    try {
        const status = await vault("status");
        $("account").textContent = status.account ?? "nobody";
        $("state").textContent = WORDS[status.state] ?? status.state;
        $("state").className = status.state === "unlocked" ? "ok" : "";
        const unlock = $("unlock");
        unlock.hidden = !(status.state === "none" || status.state === "locked");
        unlock.textContent = "Unlock with your passkey";
        // The account's passkey, on the network's sign-in page, and back.
        unlock.href = `${siblingUrl(null, "supervisor", null)}/sign-in.html?${new URLSearchParams({ step: "vault", account: status.account, return: location.href })}`;
        const signIn = $("sign-in");
        signIn.hidden = status.state !== "signed-out";
        signIn.href = `${siblingUrl(null, "supervisor", null)}/sign-in.html?${new URLSearchParams({ app: location.hostname.split(".")[0], path: "/" })}`;
        const usable = status.state === "unlocked";
        $("use").hidden = $("see").hidden = !usable;
        if (!usable) return;
        publicKey = unhex(await vault("publicKey", [KEY]));
        $("pub").textContent = hex(publicKey);
        // A key under an erasable sub-seed: there while the vault keeps its
        // bytes, gone for good once they are destroyed.
        const erasable = await vault("listErasableSeeds");
        $("erasable").textContent = erasable.includes("erasable/demo")
            ? await vault("publicKey", [{ ...KEY, seed: "erasable/demo" }])
            : "none";
        const names = await vault("listImported");
        $("imported").textContent = names.length ? names.join(", ") : "nothing";
        $("imported-pub").textContent = names.includes("imported/1")
            ? await vault("publicKey", [{ ...KEY, seed: "imported/1", path: [HARDENED + 84, HARDENED, HARDENED, 0, 0] }])
            : "—";
        $("s-app").textContent = `${localStorage.length} localStorage entries, none of them a key`;
        probe();
    } catch (e) {
        fail(e);
    }
};

// An app's page tries the vault directly: nothing comes back.
const probe = () => {
    const frame = document.createElement("iframe");
    frame.hidden = true;
    let answered = false;
    const heard = (event) => {
        if (event.source === frame.contentWindow && event.data?.type === "vault-reply") answered = true;
    };
    window.addEventListener("message", heard);
    frame.addEventListener("load", () => {
        frame.contentWindow.postMessage(
            { type: "vault-request", id: "probe", service: "vaultdemo", account: $("account").textContent, request: { op: "public-key", key: KEY } },
            "*",
        );
    });
    frame.addEventListener("error", () => {});
    frame.src = `${siblingUrl(null, "vault", null)}/frame.html`;
    document.body.append(frame);
    setTimeout(() => {
        window.removeEventListener("message", heard);
        frame.remove();
        $("s-direct").textContent = answered ? "ANSWERED (this must not happen)" : "refused: no answer to this page";
        $("s-direct").className = answered ? "bad" : "ok";
    }, 2500);
};

$("refresh").addEventListener("click", refresh);
$("sign").addEventListener("click", async () => {
    $("error").hidden = true;
    $("sign").disabled = true;
    try {
        const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode($("message").value)));
        $("digest").textContent = hex(digest);
        const started = performance.now();
        const [signature] = await vault("sign", [[{ kind: "ecdsa", key: KEY, payload: hex(digest) }]]);
        $("ms").textContent = `${Math.round(performance.now() - started)} ms`;
        $("sig").textContent = signature;
        const ok = verify(unhex(signature), digest, publicKey);
        $("verified").textContent = ok ? "valid for the public key above" : "NOT VALID";
        $("verified").className = ok ? "ok" : "bad";
    } catch (e) {
        fail(e);
    } finally {
        $("sign").disabled = false;
    }
});

// The words are shown by the vault, on its own page. This page asks for
// that and is given an address to go to, nothing else.
$("export").addEventListener("click", async () => {
    $("error").hidden = true;
    try {
        const page = await vault("requestExport", ["demo"]);
        location.assign(`${page}&return=${encodeURIComponent(location.href)}`);
    } catch (e) {
        fail(e);
    }
});

$("erasable-make").addEventListener("click", async () => {
    $("error").hidden = true;
    try {
        await vault("createErasableSeed", ["erasable/demo"]);
        await refresh();
    } catch (e) {
        fail(e);
    }
});
// Destroying is confirmed on the vault's page, with the passkey.
$("erasable-destroy").addEventListener("click", async () => {
    $("error").hidden = true;
    try {
        const page = await vault("requestDestroy", ["erasable/demo"]);
        location.assign(`${page}&return=${encodeURIComponent(location.href)}`);
    } catch (e) {
        fail(e);
    }
});

// The words are typed on the vault's page. This page learns only that a
// hierarchy now exists under the name it chose.
$("import").addEventListener("click", async () => {
    $("error").hidden = true;
    try {
        const page = await vault("requestImport", ["imported/1"]);
        location.assign(`${page}&return=${encodeURIComponent(location.href)}`);
    } catch (e) {
        fail(e);
    }
});

refresh();
