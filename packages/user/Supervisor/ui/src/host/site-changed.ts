// WHAT THE HOST ITSELF LISTENS FOR on its event socket, beside the block
// event (gofractally/psibase#2705): THAT AN ACCOUNT'S SITE CHANGED, as the two
// services that serve sites tell everybody. A host runs the client plugin it
// fetched from an app's site; these events are how it hears that the file
// there may be another.
//
//   ipfs   UI event index 1, "this account's site changed"
//          (packages/user/Ipfs/service/src/store.rs `site_changed`): the
//          account, 8 bytes little-endian, then the 32 bytes of its new site
//          folder (all zeros: it has none). It does not say which file.
//   sites  UI event bit 1, `SiteFileChanged { site, path, contentHash }`
//          (packages/user/Sites/include/services/user/Sites.hpp): one file of
//          a site was stored, replaced or removed. An EMPTY path: some file,
//          whose path did not fit.
//
// An event says that a site changed, NOT that its client plugin did: nothing
// here fetches, and what is read out of an event is the account alone.
//
// The host REGISTERS these as listeners on its event socket (events.ts
// `register`): they are sent in each service's one filter, with whatever
// else listens to that service, and the socket hands a listener the events
// of its own kind and bit and no others.
//
// NOT NARROWED AT THE NODE: a filter is a service and a mask of its events
// (services/local/XEvents: no account, no key), so a host that listens is
// told of every such change on the network, whoever's site it is. Anybody
// can cause one by writing to their own site. So what a host does with one
// for an app it does not run must be nothing (host.ts `siteChanged`).
import * as psio from "../../../../../../external/psio/js/src/index";
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { accountNumber } from "../sign-in/account-keys";
import { KIND_UI, eventOf } from "./codec";

const { record, fixedBytes, utf8, u64 } = psio;

/** Where an app's client plugin is on its site. */
export const PLUGIN_PATH = "/client/client-plugin.wasm";

const FILES = "ipfs";
const SITES = "sites";
/** `ipfs`' `UI_SITE_CHANGED`: its event of index 1. */
const FILES_SITE_CHANGED = 1n << 1n;
/** `sites`' `SiteFileChanged::eventBit`. */
const SITES_FILE_CHANGED = 1n;

/** What the host listens for (events.ts `Listener`): the two UI events above, and nothing else of either service. */
export const SITE_FILTERS: { service: string; bits: bigint; kinds: number }[] = [
    { service: FILES, bits: FILES_SITE_CHANGED, kinds: KIND_UI },
    { service: SITES, bits: SITES_FILE_CHANGED, kinds: KIND_UI },
];

const filesService = accountNumber(FILES);
const sitesService = accountNumber(SITES);
// `ipfs` writes its event's data as the bytes themselves, with no header: a record of fixed size.
const SiteChanged = record("SiteChanged", { account: u64, folder: fixedBytes(32) }, { fixed: true });
const SiteFileChanged = record("SiteFileChanged", { site: u64, path: utf8, contentHash: fixedBytes(32) });

/**
 * The account whose client plugin file MAY be another, if that is what the event `body` says: its site changed
 * (`ipfs`), or the file at the plugin's path of its site did, or a file whose path the event could not carry
 * (`sites`). None: any other event, any other file, or bytes that are neither. (Of which KIND an event is, is not
 * looked at here: the socket hands a listener the events of its kinds only.)
 */
export const pluginMayHaveChanged = (body: Uint8Array): string | undefined => {
    const event = eventOf(body);
    if (!event) return undefined;
    try {
        if (event.service === filesService && event.event === FILES_SITE_CHANGED) {
            const change = SiteChanged.view(event.data);
            change.get("folder");
            return accountName(change.get("account")) || undefined;
        }
        if (event.service === sitesService && event.event === SITES_FILE_CHANGED) {
            const change = SiteFileChanged.view(event.data);
            const path = change.get("path");
            change.get("contentHash");
            return path === "" || path === PLUGIN_PATH ? accountName(change.get("site")) || undefined : undefined;
        }
    } catch {
        return undefined;
    }
    return undefined;
};
