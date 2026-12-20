// THE AUTH-MULTI PLUGIN'S LIVE QUERY, for this page (as packages/user/Profiles/ui/src/plugin-live.ts).
//
// The query was prepared when the page was built (queries/shared.graphql, pql-prepared.vite.ts): at run time it is
// constant bytes handed to `clientPlugin().live`, and each answer's bytes are read with the reader made for that
// query (psio's `loadPrepared`). Nothing here is compiled, and nothing is asked twice: the watch is answered now and
// again whenever the plugin says what it selects changed.
//
// The watch follows the session: it is open while somebody is signed in, and opened anew when the account changes
// or the plugin is started again (what was read is void then).
import { type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import { PqlPrepared, loadPrepared } from "../../../../../../external/psio/js/src/pql-prepared";
import type { Draft, Group, Live, NameRule, Invite } from "./hooks";
import sharedQuery from "./queries/shared.graphql";

export type Methods = {
    name_rule: { args: Record<string, never>; result: NameRule };
    /** `invited`: everybody but the person, each at a level in the service's word. */
    create: { args: CreateArgs; result: string };
    accept_invite: { args: { account: string }; result: null };
    decline_invite: { args: { account: string }; result: null };
};

export type CreateArgs = { name: string; needed: number; control: number; invited: { person: string; level: string }[] };
/**
 * What the plugin's `create` is asked for a draft `maker` sends: the maker is in it at once (never among the
 * invited), everybody else is invited at the level that approves, and a change of who is in it needs as many as a send.
 */
export const createArgs = (maker: string, draft: Draft): CreateArgs => {
    if (!maker || !draft.people.includes(maker)) throw new Error("You are one of its people.");
    return { name: draft.name, needed: draft.needed, control: draft.needed, invited: draft.people.filter((person) => person !== maker).map((person) => ({ person, level: "approve" })) };
};

/**
 * The page's plugin, made when it is first asked and not when this file is loaded: the page's entry loads this file
 * before it knows whether it stays (main.ts: at this app's own address the tab goes to Home and nothing is made).
 * `clientPlugin` hands back the one connection each time.
 */
export const livePlugin = () => clientPlugin<Methods>();

/** The answer's data, as the query's reader hands it over (the names are the schema's). */
export type SharedData = {
    /** The accounts the person is making that the network has not said yet. */
    creating: string[];
    invites:
        | {
              account: string;
              by: string;
              people: { account: string; level: number }[];
              needed: number;
              accepting: boolean;
              declining: boolean;
          }[]
        | null;
    shared:
        | {
              account: string;
              people: { account: string; level: number }[];
              invited: { account: string }[];
              needed: number;
              waiting: {
                  id: number | bigint | string;
                  proposer: string;
                  reason: string;
                  approved: string[];
                  needed: number;
                  yours: boolean;
                  ready: boolean;
                  sendable: boolean;
              }[];
          }[]
        | null;
};

/** The level of a member that approves (auth_multi_client_api::live::APPROVE). */
const APPROVE = 3;

const approvers = (people: { account: string; level: number }[]) => people.filter((person) => person.level === APPROVE).map((person) => person.account);

/** What the page lists, out of the plugin's answer; undefined: the answer does not have it. */
export const groupsOf = (data: SharedData): Group[] | undefined => {
    const held = data.shared?.map((group) => {
        const people = approvers(group.people);
        return {
            account: group.account,
            pending: false,
            people,
            // (Invited: in it only once they accept. Not among the people, not counted.)
            invited: group.invited.map((person) => person.account),
            needed: group.needed,
            approvers: people.length,
            waiting: group.waiting.map((waiting) => ({
                id: Number(waiting.id),
                proposer: waiting.proposer,
                reason: waiting.reason,
                approvals: waiting.approved.length,
                needed: waiting.needed,
                yours: waiting.yours,
                // (Whether it has its approvals, and whether the person may send it, are the plugin's to say.)
                ready: waiting.ready,
                sendable: waiting.sendable,
            })),
        };
    });
    if (!held) return undefined;
    // (One that is being made: the plugin says its name, and nothing of it until the network has it.)
    const making = (data.creating ?? []).filter((name) => !held.some((group) => group.account === name));
    return [...held, ...making.map((account) => ({ account, pending: true, people: [], invited: [], needed: 0, approvers: 0, waiting: [] }))];
};

/** The shared accounts the person is invited to, out of the plugin's answer; undefined: the answer does not have it. */
export const invitesOf = (data: SharedData): Invite[] | undefined =>
    data.invites?.map((invite) => {
        const people = approvers(invite.people);
        return { account: invite.account, by: invite.by, people, needed: invite.needed, approvers: people.length, pending: invite.accepting ? "accepting" : invite.declining ? "declining" : "" };
    });

const UPDATED = "Shared accounts was updated. Reload this page.";

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) =>
    message === "not-signed-in" ? "Sign in first." : message === undefined || message === "" ? "It could not be read." : message;

/** The person's shared accounts: now, and whenever any of it changes. Open for as long as somebody is signed in. */
export const watchShared = (onItem: (item: Live<Group[]>) => void): (() => void) => watch(groupsOf, onItem);
/** The shared accounts the person is invited to: the same query's other part, watched the same way. */
export const watchInvites = (onItem: (item: Live<Invite[]>) => void): (() => void) => watch(invitesOf, onItem);

const watch = <T>(pick: (data: SharedData) => T | undefined, onItem: (item: Live<T>) => void): (() => void) => {
    const prepared = loadPrepared<Record<string, never>, SharedData>(sharedQuery);
    let stop: (() => void) | undefined;
    let user: string | undefined;
    const open = () => {
        stop?.();
        stop = livePlugin().live(
            prepared.request({}),
            (item) => {
                let answer;
                try {
                    answer = prepared.read(item.answer);
                } catch (e) {
                    return onItem({ pending: item.pending, followed: item.followed, error: (e as Error)?.message ?? String(e) });
                }
                // (Whether it is followed is the plugin's to say: each item carries it.)
                const followed = item.followed;
                const picked = answer.data ? pick(answer.data) : undefined;
                if (picked !== undefined) return onItem({ pending: item.pending, followed, data: picked });
                // (A field that failed is null in the data, and its reason is the answer's first error.)
                onItem({ pending: item.pending, followed, error: PqlPrepared.otherDefinitions(item.answer) ? UPDATED : said(answer.errors?.[0]?.message) });
            },
            (error) => onItem({ pending: false, followed: false, error: said(error ?? "It ended.") }),
        );
    };
    const follow = (state: ClientPluginState) => {
        const now = state.status === "starting" ? undefined : state.user;
        if (now === user) return;
        user = now;
        stop?.();
        stop = undefined;
        if (user) open();
    };
    const stops = [
        livePlugin().onState(follow),
        // The plugin was started again, or the account changed: what was read is void, and it is asked anew.
        livePlugin().onSession((state) => {
            user = undefined;
            follow(state);
        }),
    ];
    return () => {
        for (const end of stops) end();
        stop?.();
    };
};
