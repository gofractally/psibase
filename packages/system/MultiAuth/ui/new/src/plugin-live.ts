// THE AUTH-MULTI PLUGIN'S LIVE QUERY, for this page (as packages/user/Profiles/ui/src/plugin-live.ts).
//
// The query was prepared when the page was built (queries/shared.graphql, pql-prepared.vite.ts) and is watched by
// live-watch.ts, with this page's own client plugin: what is said there of a watch holds here. This file is what
// the page asks of the plugin, and what it takes out of the plugin's answer.
import { clientPlugin } from "@psibase/common-lib";

import type { Draft, Group, Live, NameRule, Invite } from "./hooks";
import { watching } from "./live-watch";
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

export const plugin = clientPlugin<Methods>();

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

const watch = watching<SharedData>(plugin, sharedQuery);

/** The person's shared accounts: now, and whenever any of it changes. Open for as long as somebody is signed in. */
export const watchShared = (onItem: (item: Live<Group[]>) => void): (() => void) => watch(groupsOf, onItem);
/** The shared accounts the person is invited to: the same query's other part, watched the same way. */
export const watchInvites = (onItem: (item: Live<Invite[]>) => void): (() => void) => watch(invitesOf, onItem);
