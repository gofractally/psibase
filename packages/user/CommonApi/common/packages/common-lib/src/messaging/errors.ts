import type { PushRefusal } from "../push-refusal";
import { QualifiedPluginId } from "./plugin-id";

// This is an unrecoverable error
export class PluginError extends Error {
    pluginId: QualifiedPluginId;
    /**
     * Set when the call's transaction was refused by the node: who refused,
     * which top-level action (`actionIndex`, `service`, `method`), and the
     * bytes (push-refusal.ts). The message is what a person is shown.
     */
    refusal?: PushRefusal;
    constructor(pluginId: QualifiedPluginId, message: string, refusal?: PushRefusal) {
        super("");
        this.name = "PluginError";
        this.pluginId = pluginId;
        this.message = message;
        if (refusal) this.refusal = refusal;
    }
}

export class PluginErrorObject {
    name: string;
    pluginId: QualifiedPluginId;
    message: string;
    /** As `PluginError.refusal`. Its bytes cross the frames as bytes. */
    refusal?: PushRefusal;
    constructor(pluginId: QualifiedPluginId, message: string, refusal?: PushRefusal) {
        this.name = "PluginErrorObject";
        this.pluginId = pluginId;
        this.message = message;
        if (refusal) this.refusal = refusal;
    }
}

// The `Object` suffix indicates a class that explicitly *don't* inherit from Error because
// Errors don't serialize properly during a postMessage() and data is lost.
export class RedirectErrorObject {
    name: string;
    pluginId: QualifiedPluginId;
    message: string;
    constructor(pluginId: QualifiedPluginId, message: string) {
        this.name = "RedirectErrorObject";
        this.pluginId = pluginId;
        this.message = message;
    }
}

export class GenericError extends Error {
    name: string;
    constructor(message: string) {
        super(message);
        this.name = "GenericError";
        this.message = message;
    }
}
export class GenericErrorObject {
    name: string;
    message: string;
    constructor(message: string) {
        this.name = "GenericErrorObject";
        this.message = message;
    }
}

export const isGenericError = (error: any): error is Error => {
    return (
        typeof error === "object" &&
        error !== null &&
        "message" in error &&
        typeof error.message === "string" &&
        "name" in error &&
        typeof error.name === "string"
    );
};

export const isPluginError = (error: any): error is PluginError => {
    return isGenericError(error) && "pluginId" in error;
};

export const isGenericErrorObject = (
    error: any,
): error is GenericErrorObject => {
    return (
        typeof error === "object" &&
        error !== null &&
        "message" in error &&
        typeof error.message === "string" &&
        "name" in error &&
        typeof error.name === "string"
    );
};
export const isPluginErrorObject = (error: any): error is PluginErrorObject => {
    return isGenericErrorObject(error) && "pluginId" in error;
};
export const isRedirectErrorObject = (
    error: any,
): error is RedirectErrorObject => {
    return (
        isGenericErrorObject(error) &&
        "pluginId" in error &&
        error.name === "RedirectErrorObject"
    );
};
