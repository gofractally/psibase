export * from "./key-conversions";
export * from "./rpc";
// A refusal (a refused push, a query whose run failed): who refused, which action, the bytes, the words.
export * from "./refusal";
// A transaction's header: the head block's time and the two modes of replay protection.
export * from "./tapos";
export * from "./verifier";
export * from "./wif";
export * from "./webauthn-recover";
export * from "./messaging";
export * from "./utils";
export * from "./prompts";
export * from "./websocket";
export { type Progress } from "./progress-strip";

export {
    getSupervisor,
    NOT_SIGNED_IN_TO_NETWORK,
    type Supervisor,
    type AutoRedirectConfig,
} from "./supervisor";

// The view API of an app's client plugin (`/client/client-plugin.wasm`).
export * from "./client-plugin";
// The account, for an app's page: who is signed in, and the rounds that
// sign in, switch and sign out.
export * from "./account";
// An app's page in the dock (`home.<network>`): packages/user/Supervisor/DOCK-APPS.md.
export { type DockRefusedWhy, DockRefused, refusedSentence, type DockScheme, type DockWindow, type Peer, type PeerMessage, type PeerErrorCode, type IceServers, type HostRefusal, HostRefused, PeerError, PEER_MAX_BYTES, dockOrigin, appAddressInDock, onlyInHome, ownsTab, takeDockPreferences } from "./dock";
// The user's preferences (appearance first), which every page honours: DOCK-APPS.md, "The user's preferences".
export { type Appearance, type PreferencesListener, type Scheme, type UserPreferences, DEFAULT_PREFERENCES, keepPreferences, lacksPreferences, learnPreferences, preferences } from "./preferences";
// An app's settings for a user: a sealed file in the user's own files (DOCK-APPS.md, "An app's settings").
export { type Settings, type SettingsCache, type SettingsFile, type SettingsOptions, type SettingsSeal, APPS_FOLDER, openSettings, settingsPath } from "./settings";
// Content ids: the id of bytes or of a stream, as the chain's Files and the IPFS tools compute it (also `@psibase/common-lib/cid`).
export { CHUNK, FileId, LINKS, cidBytes, cidFromText, cidText, fileCid, fileTop, rawCid, sha256 } from "./cid";
// The block a page's reads are of or after: raised by its plugin's events; `atLeast()` for a request made by other means.
export { raiseReadFloor, readFloor, atLeast } from "./read-floor";
// A field that takes an account's name and is nobody's sign-in: what it says to a browser and a password manager (quiet-field.ts).
export { type FieldWords, leaveField, quietField, quietProps } from "./quiet-field";
// What is typed into a field where a new account's name is chosen: kept to what a name may be as it is typed, by the facts of the rule a page hands over, the caret left where the person is (typed-name.ts).
export { type NameRule, type TypedField, type TypedRule, cleanName, keepTyped } from "./typed-name";
// An app's badge, read: what its plugin says waits for the person, held to the one form; Home's part for one app's channel (badge.ts; a stand-in for Home, for an app's tests, is badge-stand-in.ts, by its path).
export { type AppNotice, type Badge, type BadgeChannel, type BadgeFollower, type BadgeNotice, type BadgePicture, type BadgeRead, type BadgeRefusal, BADGE_CHANGED, BADGE_LINE_MAX, BADGE_METHOD, BADGE_NOTICES_MAX, BADGE_PATH_MAX, badgePathAllowed, followBadge, mergeNotices, placeOf, readBadge } from "./badge";
// An account's name as its number and back (psibase::AccountNumber). A page that must not depend on the chain's copy of this library imports the file by its path.
export { accountName, accountNumber } from "./account-number";
// A token's coin: the generated picture of a token that has none of its own and the ring round one that has, from its issuer and name; the recipe's lists and its count (coin.ts).
export { type Coin, type CoinColour, type CoinCount, type CoinOptions, type CoinRecipe, COIN_BANDS, COIN_BLANKS, COIN_CENTRES, COIN_EDGES, COIN_FIELDS, COIN_FOLDS, COIN_INKS, COIN_KINDS, COIN_LARGE_FROM, COIN_MARKS, COIN_METALS, COIN_POSES, COIN_RECIPE, coinLooks, tokenCoin } from "./coin";
// A person's image: the coin's ring for the account as its rim, and inside it a robot put together from the account alone, or the account's own picture; the recipe's lists and its count (person-coin.ts). The robots' parts are a large file that is fetched only where a robot is drawn (robots.ts, robot-parts.ts).
export { type Person, type PersonOptions, type PersonRecipe, ROBOT_ACCESSORIES, ROBOT_BODIES, ROBOT_EYES, ROBOT_FACES, ROBOT_FIELDS, ROBOT_MOUTHS, ROBOT_OUTLINE, ROBOT_PAINTS, ROBOT_RECIPE, ROBOT_TONES, ROBOT_TURNS, emptyCoin, personCoin, personLooks } from "./person-coin";
export type { RobotLayer, RobotPart, RobotParts } from "./robot-parts";
export { robotParts } from "./robots";
// The image of a name as it is typed, beside the field it is typed in: one piece for every page that has such a field (name-preview.ts).
export { type NamePreviewOptions, namePreview, namePreviewOf, typedName } from "./name-preview";
// The guide of a person's image and the credit for the robots' drawings: the words every page that draws the image shows, once (image-guide.ts).
export { type GuideExample, type GuideImage, type GuideNeed, type GuideNetwork, GUIDE_PICTURE, IMAGE_GUIDE, ROBOT_CREDIT, imageGuide, robotCredit } from "./image-guide";
// Whether what a press lands on has stood still: a page that asks a person to decide takes a press on a button only when its buttons have stood where they are for a time (standing.ts).
export { type Standing, type StandingButton, type StandingParts, type StandingWindow, STANDING_MS, standing, standingParts } from "./standing";
