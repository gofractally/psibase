import { PluginError, type Refusal, QualifiedPluginId, refusalWords } from "@psibase/common-lib";

export class PluginDownloadFailed extends PluginError {
    /** `url`: the address that was tried. The message names the plugin and that address. */
    constructor(pluginId: QualifiedPluginId, url?: string) {
        super(
            pluginId,
            url
                ? `Plugin download failed: ${pluginId.service}:${pluginId.plugin} could not be fetched from ${url}`
                : "Plugin download failed.",
        );
    }
}

export class PluginNameRefused extends PluginError {
    /**
     * `pluginId`: the id as it was given, which is no plugin's (plugin-name.ts). The message says both names as
     * JSON, for either may be something that is no text, and the rule they are held to.
     */
    constructor(pluginId: QualifiedPluginId) {
        super(
            pluginId,
            `Plugin name refused: ${JSON.stringify(pluginId.service)}:${JSON.stringify(pluginId.plugin)} is no plugin's name. The service is an account's name; the plugin's own name is 1 to 32 of a-z, 0-9 and the hyphen, and does not begin with a hyphen.`,
        );
    }
}

export class PluginInvalid extends PluginError {
    constructor(pluginId: QualifiedPluginId) {
        super(pluginId, "Plugin either invalid or called before ready.");
    }
}

export class InvalidUrl extends Error {
    constructor(url: string) {
        super(`Invalid Url: ${url}`);
    }
}

export class InvalidCall extends PluginError {
    constructor(
        pluginId: QualifiedPluginId,
        intf: string | undefined,
        method: string,
    ) {
        super(
            pluginId,
            `Unrecognized call: ${intf ? `${intf}:${method}` : method}`,
        );
    }
}

export interface RecoverableErrorPayload {
    code: number;
    message: string;
    producer: QualifiedPluginId;
    /**
     * Set by the legacy `transact` plugin's `finish-tx` when the node
     * refused the transaction (its `tx-error`): who refused, which
     * top-level action, the bytes as bytes, the service's words.
     */
    refusal?: Refusal;
}

/**
 * The `code` of the error a plugin is given when its push was answered
 * with status 500: the message is then the node's answer as it was sent
 * (`{ cause, error, text }`), which the legacy `transact` plugin reads
 * (its refusal.rs has the same number).
 */
export const REFUSED_PUSH = 500;

/** Whether a request is a push of a transaction. */
export const isPush = (req: { uri: string }): boolean => {
    try {
        return new URL(req.uri, globalThis.location?.href).pathname.endsWith("/push_transaction");
    } catch {
        return false;
    }
};

const isBytes = (value: unknown): value is Uint8Array => value instanceof Uint8Array;
const optional = (value: unknown, type: string) => value === undefined || value === null || typeof value === type;

/**
 * The node's refusal of the transaction, if that is what `e` is: the
 * `refusal` of the error `finish-tx` returned. The bytes are bytes; a
 * member the plugin left out is undefined; `trxId` has no bytes when the
 * node knew no transaction.
 */
export const getPushRefusal = (e: unknown): Refusal | undefined => {
    const said = getRecoverableError(e)?.refusal as any;
    if (
        typeof said !== "object" ||
        said === null ||
        (said.cause !== "service" && said.cause !== "node") ||
        typeof said.text !== "string" ||
        !isBytes(said.bytes) ||
        !isBytes(said.trxId) ||
        !optional(said.actionIndex, "number") ||
        !optional(said.service, "string") ||
        !optional(said.method, "string")
    )
        return undefined;
    return {
        cause: said.cause,
        trxId: said.trxId,
        actionIndex: said.actionIndex ?? undefined,
        service: said.service ?? undefined,
        method: said.method ?? undefined,
        bytes: said.bytes,
        text: said.text,
    };
};

/**
 * What a person is shown for a failed call: a refused transaction's words
 * (the service's own, or the sentence of the node's cause), else the
 * error's message as it is.
 */
export const failureWords = (error: RecoverableErrorPayload): string => {
    const refusal = getPushRefusal(error);
    return refusal ? refusalWords(refusal) : error.message;
};

// A recoverable error should be passed to prior plugins in the callstack, as they
// may choose to handle the error rather than returning an error back to the UI.
export interface RecoverableError {
    name: string;
    message: string;
    payload: RecoverableErrorPayload;
}

/*
  If a recoverable error is returned by a component, the js glue code will wrap it in a 
  thrown ComponentError object. Whereas if a recoverable error is thrown directly by js
  imported into a component, it will in some cases *not* be wrapped in a ComponentError object 
  (depending on the callstack up to the point of the throw).

  In other words, to detect if the error is a recoverable error, and in order to support
  errors thrown by js or returned as the Err variant of a Result object by a wasm component,
  we must check for both the wrapped and unwrapped forms of the error.
*/
export const getRecoverableError = (
    e: any,
): RecoverableErrorPayload | undefined => {
    if (isRecoverableErrorPayload(e)) {
        return e;
    } else if (
        typeof e === "object" &&
        e !== null &&
        "name" in e &&
        typeof e.name === "string" &&
        "message" in e &&
        typeof e.message === "string" &&
        "payload" in e &&
        typeof e.payload === "object" &&
        e.payload !== null &&
        isRecoverableErrorPayload(e.payload)
    ) {
        return e.payload;
    }
    return undefined;
};

export const isRecoverableErrorPayload = (
    payload: any,
): payload is RecoverableErrorPayload => {
    return (
        "code" in payload &&
        typeof payload.code === "number" &&
        "message" in payload &&
        typeof payload.message === "string" &&
        "producer" in payload &&
        typeof payload.producer === "object" &&
        payload.producer !== null &&
        "service" in payload.producer &&
        typeof payload.producer.service === "string" &&
        "plugin" in payload.producer &&
        typeof payload.producer.plugin === "string"
    );
};
