// WHICH OF THE TWO WORLDS A PAGE LIVES IN
//
// An app's page reaches the chain through one of two things on the
// supervisor's origin:
//
//   the LEGACY SUPERVISOR  (`getSupervisor()`), which loads the app's
//                          plugin and every plugin that one calls, and
//   the HOST               (`clientPlugin()`), which runs the app's one
//                          client plugin and nothing else.
//
// What a page shows around its own content (who is signed in, the accounts
// it may be switched to, the network's name) can be had from either. The
// hooks here ask the one the page already uses: a page gains its load time
// only if it never asks for the legacy supervisor at all, and a page that
// uses the legacy supervisor must not be given a second frame for its menu.
//
// A page that uses ONLY THE HOST says so in its own document:
//
//     <meta name="psibase-plugins" content="host-only" />
//
// It is said there, and not by a call, because it has to be known before
// the first module of the page runs (`./supervisor.ts` starts the legacy
// supervisor as it is imported, in every other page), and because it is
// then one line to look for: `grep -l host-only */ui/*.html` is the list of
// pages that have moved. It is the page's own document that says it:
// nothing in the address can.
//
// Every page without it is a legacy page, exactly as before.

const NAME = "psibase-plugins";
const HOST_ONLY = "host-only";

let said: boolean | undefined;

/**
 * Whether this page uses only the host. Read once, the first time it is
 * asked: what the document says later changes nothing.
 */
export const hostOnlyPage = (): boolean =>
    (said ??=
        typeof document !== "undefined" &&
        document
            .querySelector(`meta[name="${NAME}"]`)
            ?.getAttribute("content") === HOST_ONLY);
