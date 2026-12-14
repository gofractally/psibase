import { Core, Core as Core$1, CoreRequestError, byteRangeFromHalfOpen, debug, liveDelayFor, liveDelayFromWindow, maxLiveLatencyFor, playerBufferFor, runAll, trackMediaElementPlayback } from "p2p-media-loader-core";
import { hlsManifestParser } from "p2p-media-loader-core/hls";
// src/secondary-player.ts
/**
* Whether this HLS.js instance is one HLS.js built beside a primary player,
* rather than the primary itself.
*
* HLS.js makes a second `Hls` instance for an interstitial's ad break and for
* trick-play I-frames, each from the primary's own config — so each carries
* this adapter's loaders and the core behind them, and nothing either loads
* reaches the engine's event handlers. What they load is not the presentation
* the core holds: an ad's playlists, or an I-frame rendition no master
* declared. Left alone they settle into the primary's registry, one stream per
* break or rendition, and are announced in the primary's swarm under `main`,
* the stream ID of a playlist no master named.
*
* `primarySessionId` is what HLS.js puts on both and on no primary; the
* interstitial player also carries `assetPlayerId`, and the I-frame player
* does not, so that one alone would miss it.
*/
function isSecondaryPlayer(config) {
	return config.primarySessionId !== void 0;
}
// src/fragment-loader.ts
var DEFAULT_DOWNLOAD_LATENCY = 10;
/**
* The status a core failure is reported with when it has no HTTP status to
* give: a timeout, a network error, a refusal of a range the core asked for
* itself, a download that prefetch started before the player asked, a peer's
* failure with HTTP off, or a storage fault (the cases of
* `Core.loadSegment`'s `@throws` and `CoreRequestError.httpStatus`). HLS.js retries a fragment by its status,
* and never one with none — status 0 reads as a CORS failure — so on a
* stream of one rendition the first such failure would be fatal. A gateway
* that could not get the segment from upstream is what the adapter is, and
* 502 is what HLS.js's own loader would report for that, so its
* `fragLoadPolicy.errorRetry` applies as it would without P2P.
*/
var CORE_FAILURE_STATUS = 502;
var FragmentLoaderBase = class {
	context;
	config;
	stats;
	#callbacks;
	#createDefaultLoader;
	#defaultLoader;
	#core;
	#reportPlayback;
	#response;
	#request;
	#ofAnotherPlayer;
	#diagnosticsToken = void 0;
	/**
	* @param reportPlayback - Reports the player's buffer to the core now. Called
	* just before each segment request: HLS.js asks for the next fragment right
	* after it appends one, and no media element event has reported the
	* append yet.
	*/
	constructor(config, core, reportPlayback = () => void 0) {
		this.#core = core;
		this.#reportPlayback = reportPlayback;
		this.#ofAnotherPlayer = isSecondaryPlayer(config);
		this.#createDefaultLoader = () => new config.loader(config);
		this.stats = {
			aborted: false,
			chunkCount: 0,
			loading: {
				start: 0,
				first: 0,
				end: 0
			},
			buffering: {
				start: 0,
				first: 0,
				end: 0
			},
			parsing: {
				start: 0,
				end: 0
			},
			total: 1,
			loaded: 1,
			bwEstimate: 0,
			retry: 0
		};
	}
	load(context, config, callbacks) {
		this.context = context;
		this.config = config;
		this.#callbacks = callbacks;
		const { stats } = this;
		const byteRange = byteRangeFromHalfOpen(context.rangeStart, context.rangeEnd);
		this.#request = {
			url: context.url,
			byteRange
		};
		if (this.#ofAnotherPlayer || !this.#core.isSegmentLoadable(context.url, byteRange)) {
			this.#loadByDefaultLoader(context, config, callbacks);
			return;
		}
		const onSuccess = (response) => {
			if (!this.#callbacks || stats.aborted) return;
			this.#response = response;
			const loadedBytes = this.#response.data.byteLength;
			stats.loading = getLoadingStat(this.#response.bandwidth, loadedBytes, performance.now());
			stats.total = loadedBytes;
			stats.loaded = loadedBytes;
			const engineData = this.#response.data;
			if (this.#callbacks.onProgress) this.#callbacks.onProgress(this.stats, context, engineData, null);
			this.#callbacks.onSuccess({
				data: engineData,
				url: context.url
			}, this.stats, context, null);
		};
		const onError = (error) => {
			if (this.stats.aborted) return;
			if (error instanceof CoreRequestError && error.type === "failed") {
				this.#handleError(error);
				return;
			}
			this.#loadByHlsJsInstead(context, config, callbacks, error);
		};
		this.#reportPlayback();
		this.#core.loadSegment(context.url, { byteRange }).then(onSuccess, onError);
	}
	/**
	* The core gave the fragment up without failing it at the origin: it
	* stopped a fragment HLS.js never asked to stop — P2P turned off for the
	* stream, the core destroyed — or it threw — a segment the live window
	* left while the storage started, a storage that failed to start. HLS.js
	* is still waiting for it, and an error would count against the fragment
	* — on a stream of one rendition, a fatal one — and send its retries to
	* the same core. So it is loaded by HLS.js's own loader instead, as a
	* fragment the core does not serve is.
	*/
	#loadByHlsJsInstead(context, config, callbacks, error) {
		if (!this.#callbacks) return;
		this.#request = void 0;
		this.#loadByDefaultLoader(context, config, callbacks);
	}
	/** Loads the fragment by HLS.js's own loader, into this loader's stats. */
	#loadByDefaultLoader(context, config, callbacks) {
		this.#defaultLoader = this.#createDefaultLoader();
		this.#defaultLoader.stats = this.stats;
		this.#defaultLoader.load(context, config, callbacks);
	}
	#handleError(failure) {
		const error = {
			code: failure.httpStatus ?? CORE_FAILURE_STATUS,
			text: failure.message
		};
		this.#callbacks?.onError(error, this.context, null, this.stats);
	}
	#abortInternal() {
		if (!this.#response && this.#request) {
			this.stats.aborted = true;
			this.#core.abortSegmentLoading(this.#request.url, this.#request.byteRange);
		}
	}
	abort() {
		if (this.#defaultLoader) this.#defaultLoader.abort();
		else {
			this.#abortInternal();
			this.#callbacks?.onAbort?.(this.stats, this.context, null);
		}
	}
	destroy() {
		if (this.#defaultLoader) this.#defaultLoader.destroy();
		else {
			if (!this.stats.aborted) this.#abortInternal();
			this.#callbacks = null;
			this.config = null;
		}
	}
};
function getLoadingStat(targetBitrate, loadedBytes, loadingEndTime) {
	const timeForLoading = targetBitrate > 0 ? loadedBytes * 8e3 / targetBitrate : 0;
	const first = Math.max(0, loadingEndTime - timeForLoading);
	return {
		start: Math.max(0, first - DEFAULT_DOWNLOAD_LATENCY),
		first,
		end: loadingEndTime
	};
}
// src/playlist-loader.ts
/**
* The playlists the core reads: the master, a variant's media playlist, an
* audio rendition's, and a subtitle track's. The last registers no stream —
* the master told the core which playlists carry no video or audio — but
* names the fragments HLS.js then asks for, which the core recognises rather
* than counting each a registry miss. The whitelist is the adapter's
* ordinary one, of the request types it handles; see
* specs/player-adapters.md.
*/
var PLAYLISTS_THE_CORE_READS = /* @__PURE__ */ new Set([
	"manifest",
	"level",
	"audioTrack",
	"subtitleTrack"
]);
/**
* The playlists that describe the main level: a variant's media playlist,
* and a media playlist loaded as the manifest itself. An audio or subtitle
* rendition's would describe the same window, and must not place the player.
*/
var MAIN_PLAYLISTS = /* @__PURE__ */ new Set(["manifest", "level"]);
/**
* Wraps HLS.js's own playlist loader so the manifests that describe this
* presentation are also handed to the core: the master and every media
* playlist, fetched by the primary player. What a player HLS.js built beside
* the primary fetches passes through untouched — see `load`.
*
* Loading itself is untouched either way: the core observes the response the
* player already made rather than fetching its own. See
* specs/architecture.md, "Why manifests are observed, not polled".
*/
var PlaylistLoaderBase = class {
	#defaultLoader;
	#core;
	#ofAnotherPlayer;
	#onMainPlaylistProcessed;
	constructor(config, core, onMainPlaylistProcessed) {
		this.#defaultLoader = new config.loader(config);
		this.#core = core;
		this.#ofAnotherPlayer = isSecondaryPlayer(config);
		this.#onMainPlaylistProcessed = onMainPlaylistProcessed;
	}
	/**
	* Read through to the loader doing the work rather than copied from it.
	* HLS.js reads the context back off its playlist loaders — to tell a
	* request already in flight from a new one, and to abort the loader of a
	* level it has dropped — and `load` assigns a fresh one each time, so a
	* copy taken at construction is `null` for the life of this object.
	*/
	get context() {
		return this.#defaultLoader.context;
	}
	set context(value) {
		this.#defaultLoader.context = value;
	}
	get stats() {
		return this.#defaultLoader.stats;
	}
	set stats(value) {
		this.#defaultLoader.stats = value;
	}
	load(context, config, callbacks) {
		const core = this.#core;
		const onMainPlaylistProcessed = this.#onMainPlaylistProcessed;
		const { type } = context;
		const parsed = !this.#ofAnotherPlayer && PLAYLISTS_THE_CORE_READS.has(type);
		this.#defaultLoader.load(context, config, {
			...callbacks,
			onSuccess(response, stats, loaderContext, networkDetails) {
				if (parsed && typeof response.data === "string") {
					const processed = core.processManifest({
						url: response.url || loaderContext.url,
						requestedUrl: loaderContext.url,
						data: response.data
					});
					if (processed && MAIN_PLAYLISTS.has(type)) onMainPlaylistProcessed?.(processed);
				}
				callbacks.onSuccess(response, stats, loaderContext, networkDetails);
			}
		});
	}
	/**
	* HLS.js reads this off the loader it was handed, not off the one doing the
	* work: it is how a live playlist learns how long a CDN held it. Left
	* unanswered, HLS.js pins `ageHeader` to 0, and a blocking reload loses the
	* cached-age term that carries it past what the CDN already has.
	*/
	getCacheAge() {
		return this.#defaultLoader.getCacheAge?.() ?? null;
	}
	abort() {
		this.#defaultLoader.abort();
	}
	destroy() {
		this.#defaultLoader.destroy();
	}
};
// src/engine-static.ts
function injectMixin(HlsJsClass) {
	return class HlsJsWithP2PClass extends HlsJsClass {
		#p2pEngine;
		get p2pEngine() {
			return this.#p2pEngine;
		}
		constructor(...args) {
			const { p2p, ...hlsJsConfig } = args[0] ?? {};
			const p2pEngine = new HlsJsP2PEngine(p2p);
			const { fLoader, pLoader, ...defaults } = p2pEngine.getConfigForHlsJs();
			super({
				...defaults,
				...hlsJsConfig,
				fLoader,
				pLoader
			});
			p2pEngine.bindHls(this);
			this.#p2pEngine = p2pEngine;
			p2p?.onHlsJsCreated?.(this);
		}
	};
}
// src/engine.ts
/**
* The HLS.js enum values the engine uses. HLS.js is imported for its types
* only, so that an integrator's copy is the one that runs; its enums are not
* there at run time, and their values are written out here.
*/
var HLS_EVENTS = {
	LEVEL_UPDATED: "hlsLevelUpdated",
	DESTROYING: "hlsDestroying",
	MANIFEST_LOADING: "hlsManifestLoading",
	MEDIA_DETACHED: "hlsMediaDetached",
	MEDIA_ATTACHED: "hlsMediaAttached"
};
var MAIN_LEVEL_TYPE = "main";
/** Fewest fragments a playlist needs before its window is worth tuning for. */
var MIN_TUNABLE_FRAGMENTS = 4;
/** The two HLS.js settings that bound how far ahead of the playhead it fetches. */
var FORWARD_BUFFER_KEYS = ["maxBufferLength", "maxMaxBufferLength"];
/** The two HLS.js settings that place the playhead behind the live edge. */
var LIVE_SYNC_KEYS = ["liveSyncDuration", "liveMaxLatencyDuration"];
/**
* Whether the integrator placed live streams themselves: any of the four
* live sync settings makes the live delay theirs.
*/
var setsLiveSync = (userConfig) => userConfig.liveSyncDuration !== void 0 || userConfig.liveSyncDurationCount !== void 0 || userConfig.liveMaxLatencyDuration !== void 0 || userConfig.liveMaxLatencyDurationCount !== void 0;
/**
* Represents a Peer-to-Peer (P2P) engine for HLS (HTTP Live Streaming) to enhance media streaming efficiency.
* This class integrates P2P technologies into HLS.js, enabling the distribution of media segments via a peer network
* alongside traditional HTTP fetching. This reduces server bandwidth costs and improves scalability by sharing the load
* across multiple clients.
*
* The engine has three responsibilities (see specs/player-adapters.md): it
* hands the playlists that describe this presentation to the core, routes
* fragment requests through the core, and reports playback state from the
* media element. The core parses the playlists itself; nothing here describes
* streams to it.
*
* @example
* // Creating an instance of HlsJsP2PEngine with custom configuration
* import { HlsJsP2PEngine } from "p2p-media-loader-hlsjs";
*
* const hlsP2PEngine = new HlsJsP2PEngine({
*   core: {
*     simultaneousHttpDownloads: 3,
*     webRtcMaxMessageSize: 64 * 1024, // 64 KB
*     p2pNotReceivingBytesTimeoutMs: 10000, // 10 seconds
*     p2pInactiveLoaderDestroyTimeoutMs: 15000, // 15 seconds
*     httpNotReceivingBytesTimeoutMs: 8000, // 8 seconds
*     httpErrorRetries: 2,
*     p2pErrorRetries: 2,
*     announceTrackers: ["wss://personal.tracker.com"],
*     rtcConfig: {
*       iceServers: [{ urls: "stun:personal.stun.com" }]
*     },
*     swarmId: "example-swarm-id"
*   }
* });
*
*/
var HlsJsP2PEngine = class {
	core;
	hlsInstanceGetter;
	currentHlsInstance;
	playback = trackMediaElementPlayback((state) => this.core.updatePlayback(state));
	/**
	* What this engine last wrote under each forward-buffer key, and what the
	* player holds that it did not write.
	*
	* The ceiling moves with the live window, which on a channel whose DVR
	* window is still filling grows refresh by refresh. Writing only downwards
	* would latch the buffer at the narrowest window ever seen, leaving the
	* player buffering less than the core's urgency threshold — the very
	* failure the ceiling exists to prevent. So what this engine wrote is
	* recognisable as its own and moves in either direction, while a value
	* written from outside is somebody else's latest word and caps it.
	*/
	forwardBuffer;
	/**
	* The live placement this engine wrote, and what the instance held before
	* it did: given back when the engine lets the player go, as the forward
	* buffer is, while the instance still holds what this engine wrote.
	*/
	liveSync;
	debug = debug("p2pml-hlsjs:engine");
	/** This engine's handlers on the HLS.js instance; see specs/diagnostics.md. */
	eventsToken;
	/**
	* Enhances a given HLS.js class by injecting additional Peer-to-Peer (P2P) functionalities.
	*
	* @returns The enhanced HLS.js class with P2P functionalities.
	*
	* @example
	* import Hls from "hls.js";
	* import { HlsJsP2PEngine } from "p2p-media-loader-hlsjs";
	*
	* const HlsWithP2P = HlsJsP2PEngine.injectMixin(Hls);
	*
	* const hls = new HlsWithP2P({
	*   // HLS.js configuration
	*   startLevel: 0, // Example of HLS.js config parameter
	*   p2p: {
	*     core: {
	*       // P2P core configuration
	*     },
	*     onHlsJsCreated(hls) {
	*       // Do something with the HLS.js instance
	*     },
	*   },
	* });
	*/
	static injectMixin(hls) {
		return injectMixin(hls);
	}
	/**
	* Constructs an instance of `HlsJsP2PEngine`.
	* @param config An optional configuration for the P2P engine setup.
	*/
	constructor(config) {
		this.core = new Core$1({
			...config?.core,
			manifestParsers: config?.core?.manifestParsers ?? [hlsManifestParser]
		});
	}
	/**
	* Adds an event listener for the specified event.
	* @param eventName The name of the event to listen for.
	* @param listener The callback function to be invoked when the event is triggered.
	*
	* @example
	* // Assuming `p2pEngine` is an instance of HlsJsP2PEngine
	*
	* // Listening for a segment being successfully loaded
	* p2pEngine.addEventListener('onSegmentLoaded', (details) => {
	*   console.log('Segment Loaded:', details);
	* });
	*
	* @example
	* // Assuming `p2pEngine` is an instance of HlsJsP2PEngine
	*
	* // Handling segment load errors
	* p2pEngine.addEventListener('onSegmentError', (errorDetails) => {
	*   console.error('Error loading segment:', errorDetails);
	* });
	*
	* @example
	* // Assuming `p2pEngine` is an instance of HlsJsP2PEngine
	*
	* // Tracking data downloaded from peers
	* p2pEngine.addEventListener('onChunkDownloaded', (bytesLength, downloadSource, peerId) => {
	*   console.log(`Downloaded ${bytesLength} bytes from ${downloadSource} ${peerId ? 'from peer ' + peerId : 'from server'}`);
	* });
	*/
	addEventListener(eventName, listener) {
		this.core.addEventListener(eventName, listener);
	}
	/**
	* Removes an event listener for the specified event.
	* @param eventName The name of the event.
	* @param listener The callback function that was previously added.
	*/
	removeEventListener(eventName, listener) {
		this.core.removeEventListener(eventName, listener);
	}
	/**
	* Provides the HLS.js configuration the P2P engine needs: its fragment and
	* playlist loaders, and `lowLatencyMode: false` — in low-latency mode
	* HLS.js requests partial segments, which the core does not register, so
	* those requests would bypass P2P. An integration that constructs HLS.js
	* itself spreads this into its config; one that wants low-latency mode
	* regardless sets it after.
	*
	* @returns The fragment loader (`fLoader`), the playlist loader
	* (`pLoader`) and `lowLatencyMode: false`.
	*/
	getConfigForHlsJs() {
		return {
			fLoader: this.createFragmentLoaderClass(),
			pLoader: this.createPlaylistLoaderClass(),
			lowLatencyMode: false
		};
	}
	/**
	* Retrieves the current configuration of the HLS.js P2P engine.
	* @returns A copy of the `HlsJsP2PEngineConfig`; changing it changes
	* nothing in the engine.
	*/
	getConfig() {
		return { core: this.core.getConfig() };
	}
	/**
	* Applies dynamic configuration updates to the P2P engine.
	* @param dynamicConfig The configuration changes to apply.
	*
	* @example
	* // Assuming `hlsP2PEngine` is an instance of HlsJsP2PEngine
	*
	* const newDynamicConfig = {
	*   core: {
	*     // Stop uploading segments to peers
	*     isP2PUploadDisabled: true,
	*     // 60 seconds of segments ahead of the player's request are fetched via HTTP
	*     httpDownloadTimeWindow: 60,
	*     // 100 minutes of segments will be preemptively downloaded via P2P connections
	*     p2pDownloadTimeWindow: 6000,
	*   }
	* };
	*
	* hlsP2PEngine.applyDynamicConfig(newDynamicConfig);
	*/
	applyDynamicConfig(dynamicConfig) {
		if (dynamicConfig.core) this.core.applyDynamicConfig(dynamicConfig.core);
	}
	/**
	* Sets the HLS.js instance used for handling media, or a function that
	* returns it. The function may return nothing while the player has not
	* built one yet; the engine binds when it appears.
	*
	* The instance is not typed as this package's own `Hls`, and deliberately:
	* an application often has a second copy of HLS.js with its own types —
	* `@videojs/hlsjs-video` bundles one, and its `Hls` and ours differ by
	* whole methods — so requiring this package's type would make our
	* development dependency's version part of the integration contract.
	*
	* @param hls The HLS.js instance, or a function that returns it.
	*/
	bindHls(hls) {
		const get = typeof hls === "function" ? hls : () => hls;
		this.hlsInstanceGetter = () => get() ?? void 0;
	}
	initHlsEvents() {
		const hlsInstance = this.hlsInstanceGetter?.();
		if (this.currentHlsInstance === hlsInstance) return;
		const failures = this.currentHlsInstance ? runAll([this.destroy]) : [];
		this.currentHlsInstance = hlsInstance;
		this.updateHlsEventsHandlers("register");
		this.playback.watch(hlsInstance?.media ?? void 0);
		for (const failure of failures) this.debug("letting the previous HLS.js instance go failed: %O", failure);
	}
	updateHlsEventsHandlers(type) {
		const hls = this.currentHlsInstance;
		if (!hls) return;
		const method = type === "register" ? "on" : "off";
		if (type === "register") this.eventsToken = void 0;
		else this.eventsToken = void 0;
		hls[method](HLS_EVENTS.LEVEL_UPDATED, this.handleLevelUpdated);
		hls[method](HLS_EVENTS.DESTROYING, this.destroy);
		hls[method](HLS_EVENTS.MANIFEST_LOADING, this.destroyCore);
		hls[method](HLS_EVENTS.MEDIA_DETACHED, this.handleMediaDetached);
		hls[method](HLS_EVENTS.MEDIA_ATTACHED, this.handleMediaAttached);
	}
	/**
	* Buffer tuning only. Streams and segments reach the core through the
	* playlist loader; live state is derived from the playlist by the core.
	*
	* The main level's playlist is what this reads. An alternate audio track's
	* would describe the same window, and HLS.js announces one through
	* `AUDIO_TRACK_LOADED` — but every fragment it parses from such a playlist
	* carries `PlaylistLevelType.AUDIO`, so listening for it would be work that
	* the fragment type below always turns away. That test is what keeps an
	* alternate rendition's playlist from tuning the main level, and is not
	* redundant with the one on length beside it.
	*/
	handleLevelUpdated = (event, data) => {
		const hls = this.currentHlsInstance;
		const { details } = data;
		if (!hls || details.fragments.length === 0 || details.fragments[0].type !== MAIN_LEVEL_TYPE) return;
		if (!details.live) {
			this.restoreForwardBuffer();
			return;
		}
		if (details.fragments.length < MIN_TUNABLE_FRAGMENTS) return;
		const { userConfig } = hls;
		if (userConfig.maxBufferLength === void 0 && userConfig.maxMaxBufferLength === void 0 && !setsLiveSync(userConfig)) {
			const segment = details.averagetargetduration ?? details.targetduration;
			this.updateMaxBufferLength(segment, details.totalduration);
		}
	};
	/**
	* Places a live player from what the core made of its main playlist, before
	* HLS.js reads that playlist. HLS.js picks where a live stream starts while
	* it reads the first one; set any later, the delay would come after the
	* start. HLS.js 1.7 picks the start again at the first fragment, but 1.6
	* keeps the one it picked, and never moves a playhead nearer the edge than
	* the delay back to it: a player on 1.6 — Video.js 10 ships 1.6.7 — would
	* play near the edge, where there is nothing to share.
	*
	* The main level only, the narrowest window the rule below still places,
	* and the deepest delay where a playlist lists more than one stream.
	*/
	placeLive = (manifest) => {
		let placement;
		for (const stream of manifest.streams) {
			if (stream.type !== "main" || !stream.isLive) continue;
			if (stream.segmentCount < MIN_TUNABLE_FRAGMENTS) continue;
			const target = liveDelayFor({ streams: [stream] });
			if (!target || placement && placement.target.delay >= target.delay) continue;
			placement = {
				target,
				window: stream.declaredWindow ?? stream.end - stream.start
			};
		}
		if (placement) this.updateLiveSync(placement.target, placement.window);
	};
	/**
	* Places the player deep in the live window so that the segments between
	* its buffer and the live edge — the ones peers exchange — are as many as
	* the window allows: where exactly is the core's `liveDelayFor` to say,
	* the same answer every adapter gets, and the player's own forward
	* buffer keeps the fetch positions inside the window as the playhead drifts
	* past the tail. Applied through HLS.js's own `targetLatency` API, with a
	* re-sync threshold at the core's `maxLiveLatencyFor`, two segments beyond
	* it. Set once per value; HLS.js then re-syncs to it on start, on a stall,
	* and when the max latency is exceeded.
	*
	* A window wider than that threshold raises it to the window. HLS.js checks
	* the threshold on every playlist refresh, whatever put the playhead there,
	* so on a DVR window a threshold at the target would pull a viewer who
	* rewound back to it within a refresh. Raised to the window, it leaves them
	* where they chose to be, and brings them back only once a pause has
	* carried them out of the window — the dash.js adapter's rule as well.
	*
	* Both or neither: the threshold is derived from this target, and an
	* integrator who set any of the four live sync settings has a target of
	* their own — a threshold written against ours could sit below it, which
	* HLS.js's own config validation forbids, and the count-based settings and
	* the duration-based ones must not be mixed.
	*/
	updateLiveSync(target, window) {
		const hls = this.currentHlsInstance;
		if (!hls) return;
		const { delay: targetLatency, segment } = target;
		const maxLatency = Math.max(maxLiveLatencyFor(target), window);
		const tolerance = segment / 2;
		const differs = (current, next) => current === void 0 || Math.abs(current - next) >= tolerance;
		if (setsLiveSync(hls.userConfig)) return;
		this.liveSync ??= {
			held: {
				liveSyncDuration: hls.config.liveSyncDuration,
				liveMaxLatencyDuration: hls.config.liveMaxLatencyDuration
			},
			applied: {}
		};
		const ledger = this.liveSync;
		let applied = false;
		if (differs(hls.config.liveSyncDuration, targetLatency)) {
			this.debug(`Setting targetLatency to ${targetLatency}`);
			hls.targetLatency = targetLatency;
			ledger.applied.liveSyncDuration = targetLatency;
			applied = true;
		}
		if (differs(hls.config.liveMaxLatencyDuration, maxLatency)) {
			this.debug(`Setting liveMaxLatencyDuration to ${maxLatency}`);
			hls.config.liveMaxLatencyDuration = maxLatency;
			ledger.applied.liveMaxLatencyDuration = maxLatency;
			applied = true;
		}
		if (applied);
	}
	/**
	* How far ahead of the playhead HLS.js may fetch — `maxBufferLength` is
	* that, in seconds. On a live window it is held a segment short of the live
	* delay, by the rule every adapter shares: the core sets its urgency
	* threshold at half of that buffer, and the other half is the time peers
	* have to fill the player's requests before they become urgent.
	*
	* Each setting is a ceiling, not a target: what HLS.js or the integrator
	* holds below it is left alone, and the ceiling itself is never raised
	* above that. Because the window can grow, a ceiling this engine wrote is
	* given back up to it as well as taken down.
	*
	* @param fragmentDuration - The playlist's average fragment length.
	* @param liveWindow - The live window's length.
	*/
	updateMaxBufferLength(fragmentDuration, liveWindow) {
		if (!this.currentHlsInstance || !(liveWindow > 0 && fragmentDuration > 0)) return;
		const p2pOptimalBufferLength = playerBufferFor({
			delay: liveDelayFromWindow(liveWindow, fragmentDuration),
			segment: fragmentDuration
		});
		const { config } = this.currentHlsInstance;
		this.forwardBuffer ??= {
			held: {
				maxBufferLength: config.maxBufferLength,
				maxMaxBufferLength: config.maxMaxBufferLength
			},
			applied: {}
		};
		const ledger = this.forwardBuffer;
		for (const key of FORWARD_BUFFER_KEYS) {
			const current = config[key];
			if (current !== ledger.applied[key]) ledger.held[key] = current;
			const next = Math.min(ledger.held[key], p2pOptimalBufferLength);
			ledger.applied[key] = next;
			if (current === next) continue;
			this.debug(`Setting ${key} to ${next}`);
			config[key] = next;
		}
	}
	handleMediaAttached = () => {
		this.playback.watch(this.currentHlsInstance?.media ?? void 0);
	};
	handleMediaDetached = () => {
		this.playback.stop();
	};
	destroyCore = () => this.core.destroy();
	/**
	* Gives the instance back the forward buffer it came with, while it is
	* still what this engine left there. An integrator who turns P2P off keeps
	* the player, and a ceiling left behind would hold it to a live window it
	* no longer has an engine for — on VOD, for the rest of the session.
	*
	* Only what this engine wrote, and only where nobody has written since: a
	* value changed from outside is their word and stays.
	*/
	restoreForwardBuffer = () => {
		const ledger = this.forwardBuffer;
		this.forwardBuffer = void 0;
		if (ledger) this.giveBack(FORWARD_BUFFER_KEYS, ledger);
	};
	/**
	* Gives the instance back the live placement it came with, by the forward
	* buffer's rule: only what this engine wrote, and only while the instance
	* still holds it. A target left behind would keep a player that outlives
	* the engine at a delay derived for a window nothing manages any more.
	*/
	restoreLiveSync = () => {
		const ledger = this.liveSync;
		this.liveSync = void 0;
		if (ledger) this.giveBack(LIVE_SYNC_KEYS, ledger);
	};
	/**
	* Writes back each setting of a ledger as it was held before this engine
	* wrote it, where the instance still holds what this engine wrote.
	*/
	giveBack(keys, ledger) {
		const config = this.currentHlsInstance?.config;
		if (!config) return;
		for (const key of keys) {
			const applied = ledger.applied[key];
			if (applied === void 0 || config[key] !== applied) continue;
			this.debug(`Giving ${key} back as ${ledger.held[key]}`);
			config[key] = ledger.held[key];
		}
	}
	/**
	* Cleans up and releases all resources, and unregisters all event handlers.
	* Runs by itself when the bound HLS.js instance is destroyed.
	*
	* Every step runs even when one before it throws, and the first failure is
	* rethrown once all have run. Listeners added with `addEventListener` are
	* not removed: they are on the core, which is emptied, not discarded.
	*/
	destroy = () => {
		const failures = runAll([
			this.destroyCore,
			() => this.updateHlsEventsHandlers("unregister"),
			this.restoreForwardBuffer,
			this.restoreLiveSync,
			() => this.playback.stop()
		]);
		this.currentHlsInstance = void 0;
		if (failures.length) throw failures[0];
	};
	createFragmentLoaderClass() {
		const { core, playback } = this;
		const engine = this;
		return class FragmentLoader extends FragmentLoaderBase {
			constructor(config) {
				super(config, core, () => playback.report());
			}
			static getEngine() {
				return engine;
			}
		};
	}
	createPlaylistLoaderClass() {
		const { core } = this;
		const engine = this;
		return class PlaylistLoader extends PlaylistLoaderBase {
			constructor(config) {
				super(config, core, engine.placeLive);
				engine.initHlsEvents();
			}
		};
	}
};
export { Core, HlsJsP2PEngine };

//# sourceMappingURL=p2p-media-loader-hlsjs.es.js.map