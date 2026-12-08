import { isPluginError } from "@psibase/common-lib";

/** Whether `error` is host:http refusing a call because the current user's session expired. */
export const isSessionExpiredError = (error: unknown): boolean =>
    isPluginError(error) &&
    error.pluginId.service === "host" &&
    error.pluginId.plugin === "http" &&
    error.message.startsWith("Session expired");
