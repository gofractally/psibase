// THE REAL HOOKS: the page on its plugin, the vault and the player
// (`app.mjs` says what each hook is). Nothing here is the mock's.
import { account, clientPlugin, dock, openSettings } from "/common/common-lib.js";
import { fromHex, toHex } from "./blocks.mjs";
import { player } from "./player.mjs";
import { browserCanShare, SETTINGS_FILE } from "./sharing.mjs";

/** A record as the page draws it (the plugin's own names; the id as text). */
const shown = (video) => ({ ...video, id: String(video.id), bytes: String(video.bytes) });
/** The plugin's "sign in first" (a node that answers nobody without a session). */
const wantsSignIn = (error) => /sign in first|permission denied/.test(String(error?.message ?? error));

export const realHooks = async () => {
    const plugin = clientPlugin();
    const me = (await account.ready) ?? "";
    const cached = (name) => `psitube:${me}:${name}`;
    return {
        account: me,
        framed: dock.framed === true,
        canShare: browserCanShare(globalThis),
        openSettings,
        // THE VAULT SEALS IT (bytes in, bytes out, no key here); the file is the account's own, through the plugin.
        seal: me ? { seal: (plain) => plugin.seal(SETTINGS_FILE, plain, me), open: (sealed) => plugin.unseal(SETTINGS_FILE, sealed, me) } : undefined,
        store: me
            ? {
                  read: async () => {
                      const bytes = await plugin.call("settings_read", {});
                      return bytes === null || bytes === undefined ? null : fromHex(bytes);
                  },
                  write: async (bytes) => void (await plugin.call("settings_write", { bytes: toHex(bytes) })),
              }
            : undefined,
        cache: { read: () => localStorage.getItem(cached("settings")), write: (text) => localStorage.setItem(cached("settings"), text) },
        latest: async () => {
            if (!me) return { videos: [], signIn: true };
            try {
                return { videos: (await plugin.call("latest", { before: 0 })).videos.map(shown), signIn: false };
            } catch (error) {
                if (wantsSignIn(error)) return { videos: [], signIn: true };
                throw error;
            }
        },
        video: async (id) => {
            if (!me) return null;
            const video = await plugin.call("video", { id: Number(id) });
            return video ? shown(video) : null;
        },
        // (The first of the record's hosts that is registered with a domain: the one `play` opens.)
        kept: async (video) => (await plugin.call("where_kept", { video: Number(video.id) }))[0] ?? null,
        // THE DOCK'S ANSWER, and the dock's question. Standing alone there is no dock to say or ask: null, and the
        // plugin's own refusal is what the person then reads.
        mayReach: async (domain) => {
            if (dock.framed !== true) return null;
            return dock.hosts.allow(domain, { ask: false });
        },
        askReach: (domain) => dock.hosts.allow(domain, { ask: true }),
        myHosts: () => plugin.call("my_hosts", {}),
        keep: (host, bytes) => plugin.call("upload_block", { host, bytes: toHex(bytes) }),
        write: (host, cut) => plugin.call("upload_manifest", { host, cut }),
        adopt: (host, read) => plugin.call("upload_adopt", { host, read }),
        giveUp: (host) => plugin.call("upload_cancel", { host }),
        publish: (video) => plugin.call("publish", { video: { thumbnail: "", description: "", ...video } }),
        play: player(plugin),
        signIn: () => account.signIn(),
    };
};
