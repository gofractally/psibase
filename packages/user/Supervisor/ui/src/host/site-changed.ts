// WHAT THE HOST ITSELF LISTENS FOR on its event socket, beside the block
// event (gofractally/psibase#2705): THAT AN ACCOUNT'S SITE CHANGED, as the two
// services that serve sites tell everybody, and the one that keeps the entry
// an account's address is answered from. A host runs the client plugin it
// fetched from an app's site; these events are how it hears that the file
// there may be another.
//
//   ipfs     UI event index 1, "this account's site changed"
//            (packages/user/Ipfs/service/src/store.rs `site_changed`): the
//            account, 8 bytes little-endian, then the 32 bytes of its new
//            site folder (all zeros: it has none). It does not say which
//            file.
//   sites    UI event bit 1, `SiteFileChanged { site, path, contentHash }`
//            (packages/user/Sites/include/services/user/Sites.hpp): one file
//            of a site was stored, replaced or removed. An EMPTY path: some
//            file, whose path did not fit.
//   setcode  UI event index 1 (its bit 2), `EntryChanged { account, kind,
//            hash }` (packages/system/SetCode/service-rs/src/lib.rs
//            `entry_changed`): the account's entry of that kind is that hash
//            from here on (all zeros: it has none). Of the PAGES' kind alone
//            (1, `psibase::SITE_KIND`): what an account's address answers is
//            decided from that entry AND from what the store published, and
//            `ipfs` tells only when it is told to follow an entry. An entry
//            that changed and was not followed changes what the address
//            answers all the same (gofractally/psibase#3446), and this event
//            is the only word of it. Its index 0 is a change of an account's
//            code, which is nothing to a site.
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
// can cause one by writing to their own site or changing their own entry.
// So what a host does with one for an app it does not run must be nothing
// (host.ts `siteChanged`).
import * as psio from "../../../../../../external/psio/js/src/index";
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { accountNumber } from "../sign-in/account-keys";
import { KIND_UI, eventOf } from "./codec";

const { record, fixedBytes, utf8, u8, u64 } = psio;

/** Where an app's client plugin is on its site. */
export const PLUGIN_PATH = "/client/client-plugin.wasm";

const FILES = "ipfs";
const SITES = "sites";
const CODE = "setcode";
/** `ipfs`' `UI_SITE_CHANGED`: its event of index 1. */
const FILES_SITE_CHANGED = 1n << 1n;
/** `sites`' `SiteFileChanged::eventBit`. */
const SITES_FILE_CHANGED = 1n;
/** `setcode`'s `ENTRY_CHANGED_EVENT_BIT`: its event of index 1. */
const CODE_ENTRY_CHANGED = 1n << 1n;
/** `psibase::SITE_KIND`: the kind of the entry that names the folder an account's pages and plugins are served from. */
const SITE_KIND = 1;

/** What the host listens for (events.ts `Listener`): the three UI events above, and nothing else of any of the services. */
export const SITE_FILTERS: { service: string; bits: bigint; kinds: number }[] = [
    { service: FILES, bits: FILES_SITE_CHANGED, kinds: KIND_UI },
    { service: SITES, bits: SITES_FILE_CHANGED, kinds: KIND_UI },
    { service: CODE, bits: CODE_ENTRY_CHANGED, kinds: KIND_UI },
];

const filesService = accountNumber(FILES);
const sitesService = accountNumber(SITES);
const codeService = accountNumber(CODE);
// `ipfs` writes its event's data as the bytes themselves, with no header: a record of fixed size.
const SiteChanged = record("SiteChanged", { account: u64, folder: fixedBytes(32) }, { fixed: true });
const SiteFileChanged = record("SiteFileChanged", { site: u64, path: utf8, contentHash: fixedBytes(32) });
// `setcode` writes its event's data as a record that MAY GAIN MEMBERS: the size of its fixed part stands before it,
// and what a later service appended is skipped by this reader. So no length is asked of the data here.
const EntryChanged = record("EntryChanged", { account: u64, kind: u8, hash: fixedBytes(32) });

/**
 * The account whose client plugin file MAY be another, if that is what the event `body` says: its site changed
 * (`ipfs`), or the file at the plugin's path of its site did, or a file whose path the event could not carry
 * (`sites`), or its entry of the pages' kind changed (`setcode`). None: any other event, any other file, an entry
 * of any other kind, or bytes that are none of these. (Of which KIND an event is, is not looked at here: the
 * socket hands a listener the events of its kinds only.)
 */
export const pluginMayHaveChanged = (body: Uint8Array): string | undefined => {
    const event = eventOf(body);
    if (!event) return undefined;
    if (event.service === filesService && event.event === FILES_SITE_CHANGED) {
        if (!SiteChanged.validate(event.data).ok) return undefined;
        return accountName(SiteChanged.decode(event.data).account) || undefined;
    }
    if (event.service === sitesService && event.event === SITES_FILE_CHANGED) {
        if (!SiteFileChanged.validate(event.data).ok) return undefined;
        const { site, path } = SiteFileChanged.decode(event.data);
        return path === "" || path === PLUGIN_PATH ? accountName(site) || undefined : undefined;
    }
    if (event.service === codeService && event.event === CODE_ENTRY_CHANGED) {
        if (!EntryChanged.validate(event.data).ok) return undefined;
        const { account, kind } = EntryChanged.decode(event.data);
        return kind === SITE_KIND ? accountName(account) || undefined : undefined;
    }
    return undefined;
};
