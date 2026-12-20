export const I_FRAME_INITIALIZED = "I_FRAME_INITIALIZED" as const;
export const FUNCTION_CALL_REQUEST = "FUNCTION_CALL_REQUEST" as const;
export const FUNCTION_CALL_RESPONSE = "FUNCTION_CALL_RESPONSE" as const;
export const GET_JSON_REQUEST = "GET_JSON_REQUEST" as const;

export {
    type FunctionCallResponse,
    buildFunctionCallResponse,
    isFunctionCallResponse,
} from "./function-call-response";

export {
    type FunctionCallRequest,
    isFunctionCallRequest,
    type FunctionCallArgs,
    type QualifiedFunctionCallArgs,
    isQualifiedFunctionCallArgs,
    buildFunctionCallRequest,
    toString,
    getCallArgs,
} from "./function-call-request";

export {
    type ResourceCallArgs,
    type QualifiedResourceCallArgs,
    toQualifiedFunctionCallArgs,
    getResourceCallArgs,
} from "./resource-function-call-request";

export { type QualifiedDynCallArgs } from "./dynamic-function-call-request";

export {
    type PreLoadPluginsRequest,
    isPreLoadPluginsRequest,
} from "./preload-plugins-request";

export {
    SUPERVISOR_PROGRESS,
    type SupervisorProgress,
    type SupervisorProgressMessage,
    isSupervisorProgress,
    buildSupervisorProgress,
} from "./progress";

export {
    type WarmRequest,
    type WarmReport,
    isWarmRequest,
    buildWarmRequest,
} from "./warm-request";

export {
    type PluginId,
    type QualifiedPluginId,
    isEqual,
    pluginId,
    pluginString,
} from "./plugin-id";

export {
    isSupervisorInitialized,
    buildMessageSupervisorInitialized,
    SUPERVISOR_PING,
} from "./supervisor-initialized";

export {
    isSupervisorStartupFailed,
    buildMessageSupervisorStartupFailed,
} from "./supervisor-startup-failed";

export {
    type GetJsonRequest,
    isGetJsonRequest,
    buildGetJsonRequest,
} from "./get-json-request";

export {
    PluginError,
    PluginErrorObject,
    RedirectErrorObject,
    GenericError,
    GenericErrorObject,
    isPluginError,
    isGenericError,
    isPluginErrorObject,
    isRedirectErrorObject,
    isGenericErrorObject,
} from "./errors";

// STOPGAP for gofractally/psibase#2311 phase 4.
export {
    type OwnEvents,
    type OwnEventsRequest,
    type OwnEventsMessage,
    isOwnEventsRequest,
    isOwnEventsMessage,
    buildOwnEventsRequest,
    buildOwnEventsMessage,
} from "./own-events";

// A home page's feed of the user's installed apps (gofractally/psibase#2311).
export {
    type LiveApp,
    type LiveAppError,
    type LiveAppState,
    type LiveCard,
    type LiveNotice,
    type LiveCounters,
    type LiveFeed,
    type LiveAppsPayload,
    type LiveAppsRequest,
    type LiveAppsMessage,
    LIVE_APPS_NOT_GRANTED,
    isLiveAppsRequest,
    isLiveAppsMessage,
    buildLiveAppsRequest,
    buildLiveAppsMessage,
} from "./live-apps";

export {
    CLIENT_PLUGIN_REQUEST,
    CLIENT_PLUGIN_MESSAGE,
    type ClientPluginRequest,
    type ClientPluginPayload,
    type ClientPluginMessage,
    type ClientPluginState,
    type ClientPluginStatus,
    type ClientPluginErrorCode,
    UNDECIDED,
    type Undecided,
    isUndecided,
    undecidedOf,
    undecidedHow,
    isClientPluginRequest,
    isClientPluginMessage,
    buildClientPluginMessage,
    CLIENT_HOST_READY,
    CLIENT_HOST_PROTOCOL,
    CLIENT_HOST_PAGE,
    CLIENT_HOST_ANSWERS,
    type ClientHostAnswer,
    type SignedLogRow,
    isClientHostReady,
    LIVE_QUERY_MAX_BYTES,
    LIVE_ITEM_MAX_BYTES,
    isBytes,
    isLiveItem,
    type Beside,
    CALL_BYTES_MAX,
    CALL_BYTES_MAX_VALUES,
    isBeside,
    packBeside,
    transferOfBeside,
    unpackBeside,
} from "./client-plugin";
