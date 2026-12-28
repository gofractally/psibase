import {
    type FunctionCallRequest,
    type GetJsonRequest,
    PluginErrorObject,
    type PreLoadPluginsRequest,
    type QualifiedFunctionCallArgs,
    type QualifiedPluginId,
    buildFunctionCallResponse,
    isQualifiedFunctionCallArgs,
} from "@psibase/common-lib/messaging";

import { camelToKebab } from "./case";
import { serialize } from "./serialize";

// Canonical internal form of intf/method is WIT kebab-case. Apps still pass
//   camelCase strings from hand-written code today; once apps consume generated
//   bindings that already emit kebab, this normalization can go.
const normalizeCallArgs = (
    args: QualifiedFunctionCallArgs,
): QualifiedFunctionCallArgs => ({
    ...args,
    intf: args.intf ? camelToKebab(args.intf) : args.intf,
    method: camelToKebab(args.method),
});

// THREE OF A PAGE'S MESSAGES, AS THE DOOR HEARS THEM: its call (`heardCall`), its request for a plugin's interface
// (`heardGetJson`) and its request to load plugins (`heardPreload`). A message is chosen by its type alone, and what
// stands in it is the page's: so each is held to its shape HERE, before anything reads it.
//   - Its id is text: the answer goes under it, and whoever handles the message reads it as text.
//   - A call's arguments are as common-lib's `isQualifiedFunctionCallArgs` says: the service, the plugin and the
//     method are text, the interface is text or not there, the parameters are a list.
//   - A request for a plugin's interface has a payload; a request to load plugins has one whose plugins are a list.
// A message that is not well made is NOT HANDED ON, and THE PAGE IS ANSWERED AT ONCE: under the id as it was given,
// with a refusal in the host's words, sent where every answer goes (the window above, at the message's own
// origin). A page waits for its answer for as long as it takes, and what fails before a message is handed on has
// nobody else to answer it. (Whether the names name a plugin is not the door's: the set of plugins holds that, for
// every way a name comes: plugin/plugins.ts.)
//
// A message that is well made is handed on, a call with its names in the kebab form, and the door's turn lasts as
// long as that of whoever it was handed to.

const isObject = (value: unknown): boolean => typeof value === "object" && value !== null;

/** The page is told that its message is not well made, and nothing is handed on. */
const refused = (msg: MessageEvent, words: string): void =>
    window.parent.postMessage(buildFunctionCallResponse(msg.data.id, new PluginErrorObject({ service: "host", plugin: "messages" }, words)), msg.origin);

export const heardCall = (
    msg: MessageEvent<FunctionCallRequest>,
    entry: (origin: string, id: string, args: QualifiedFunctionCallArgs, atLeast?: number) => Promise<void>,
): Promise<void> | void => {
    const { id, args, atLeast } = msg.data;
    if (typeof id !== "string" || !isQualifiedFunctionCallArgs(args))
        return refused(
            msg,
            "Call refused: it is not well made. A call has an id that is text, names its service, its plugin and its method as text, its interface as text or not at all, and gives its parameters as a list.",
        );
    return entry(msg.origin, id, normalizeCallArgs(args), atLeast);
};

export const heardGetJson = (
    msg: MessageEvent<GetJsonRequest>,
    getJson: (origin: string, id: string, plugin: QualifiedPluginId) => Promise<void>,
): Promise<void> | void => {
    const { id, payload } = msg.data;
    if (typeof id !== "string" || !isObject(payload))
        return refused(msg, "Request refused: it is not well made. A request for a plugin's interface has an id that is text, and a payload.");
    return getJson(msg.origin, id, payload.plugin);
};

export const heardPreload = (
    msg: MessageEvent<PreLoadPluginsRequest>,
    preload: (origin: string, id: string, plugins: QualifiedPluginId[]) => Promise<void>,
): Promise<void> | void => {
    const { id, payload } = msg.data;
    if (typeof id !== "string" || !isObject(payload) || !Array.isArray(payload.plugins))
        return refused(msg, "Request refused: it is not well made. A request to load plugins has an id that is text, and a payload that gives the plugins as a list.");
    return preload(msg.origin, id, payload.plugins);
};

export interface CallHandler {
    checkType: (param: any) => boolean;
    dispatch: (param: MessageEvent<any>) => void;
}

export const addCallHandler = (
    handlers: CallHandler[],
    checkType: (param: any) => boolean,
    dispatch: (param: MessageEvent<any>) => Promise<void> | void,
) => {
    handlers.push({
        checkType,
        dispatch: (param) => {
            void serialize(async () => {
                await dispatch(param);
            });
        },
    });
};

export const registerCallHandlers = (
    handlers: CallHandler[],
    isValidMessage: (message: MessageEvent<any>) => boolean = (_) => true,
) => {
    window.addEventListener("message", (message: MessageEvent<any>) => {
        if (!isValidMessage(message)) {
            return;
        }

        const index: number = handlers.findIndex(({ checkType }) =>
            checkType(message.data),
        );
        if (index !== -1) {
            handlers[index].dispatch(message);
        }
    });
};
