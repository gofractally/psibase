// \0rolldown/runtime.js
var __create = Object.create;
var __defProp = Object.defineProperty;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __getProtoOf = Object.getPrototypeOf;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __commonJSMin = (cb, mod) => () => (mod || (cb((mod = { exports: {} }).exports, mod, mod.exports), cb = null), mod.exports);
var __exportAll = (all, flags) => {
	let target = Object.setPrototypeOf({}, null);
	for (var name in all) __defProp(target, name, {
		get: all[name],
		enumerable: true
	});
	if (!(flags & 1)) __defProp(target, Symbol.toStringTag, { value: "Module" });
	return flags & 2 ? target : Object.preventExtensions(target);
};
var __copyProps = (to, from, except, desc) => {
	if (from && typeof from === "object" || typeof from === "function") {
		for (let key of __getOwnPropNames(from)) if (!__hasOwnProp.call(to, key) && key !== except) {
			desc = __getOwnPropDesc(from, key);
			__defProp(to, key, {
				get: desc && desc.get && !desc.configurable ? desc.get : () => from[key],
				enumerable: !desc || desc.enumerable
			});
		}
	}
	return to;
};
var __toESM = (mod, isNodeMode, target) => (target = mod != null ? __create(__getProtoOf(mod)) : {}, __copyProps(isNodeMode || !mod || !mod.__esModule || !__hasOwnProp.call(mod, "default") ? __defProp(target, "default", {
	value: mod,
	enumerable: true
}) : target, mod));
// src/webtorrent/webtorrent-client/webrtc-utils.ts
var win = typeof window !== "undefined" ? window : {};
var peerConnection = win.RTCPeerConnection ?? win.webkitRTCPeerConnection ?? win.mozRTCPeerConnection;
/**
* Whether the page has WebRTC, under any of its names. Read when the module
* loads: a browser with WebRTC switched off has none from the start.
*/
var isWebRtcAvailable = peerConnection !== void 0;
var PeerConnection = peerConnection;
var SessionDescription = win.RTCSessionDescription ?? win.webkitRTCSessionDescription ?? win.mozRTCSessionDescription;
/**
* Detects whether the current browser environment natively supports Promise-based WebRTC APIs
* (specifically pc.createOffer and pc.createAnswer).
*
* For example:
* - Chrome < 50: Callback-only for all WebRTC APIs.
* - Chrome 50: Promise support for setLocalDescription/setRemoteDescription, but callback-only for createOffer/createAnswer.
* - Chrome 51+: Promise support for all WebRTC APIs.
*
* Probing this statically once at startup prevents the need to repeatedly execute throw/catch blocks
* during runtime connection negotiations, avoiding unnecessary exception-handling overhead.
*/
var supportsPromiseWebRTC = (() => {
	if (!win.RTCPeerConnection && !win.webkitRTCPeerConnection && !win.mozRTCPeerConnection) return false;
	let pc;
	try {
		pc = new PeerConnection();
		const p = pc.createOffer();
		if (typeof p?.then === "function") {
			p.catch(() => {});
			return true;
		}
	} catch {} finally {
		try {
			pc?.close();
		} catch {}
	}
	return false;
})();
/**
* Safe, backward-compatible wrapper for RTCPeerConnection.createOffer.
*
* Falls back to legacy callback-based signature on older engines (like Chrome 50 and below)
* while leveraging native Promises on modern browsers, avoiding runtime throwing or exception latency.
*/
function safeCreateOffer(pc, options) {
	if (supportsPromiseWebRTC) return pc.createOffer(options);
	return new Promise((resolve, reject) => {
		try {
			pc.createOffer(resolve, reject, options);
		} catch (err) {
			reject(err);
		}
	});
}
/**
* Safe, backward-compatible wrapper for RTCPeerConnection.createAnswer.
*
* Falls back to legacy callback-based signature on older engines (like Chrome 50 and below)
* while leveraging native Promises on modern browsers, avoiding runtime throwing or exception latency.
*/
function safeCreateAnswer(pc, options) {
	if (supportsPromiseWebRTC) return pc.createAnswer(options);
	return new Promise((resolve, reject) => {
		try {
			pc.createAnswer(resolve, reject, options);
		} catch (err) {
			reject(err);
		}
	});
}
/**
* Safe, backward-compatible wrapper for RTCPeerConnection.setLocalDescription.
*
* Falls back to legacy callback-based signature on older engines (like Chrome < 50)
* while leveraging native Promises on modern browsers.
*/
function safeSetLocalDescription(pc, description) {
	if (supportsPromiseWebRTC) return pc.setLocalDescription(description);
	return new Promise((resolve, reject) => {
		try {
			pc.setLocalDescription(description, resolve, reject);
		} catch (err) {
			reject(err);
		}
	});
}
/**
* Safe, backward-compatible wrapper for RTCPeerConnection.setRemoteDescription.
*
* Falls back to legacy callback-based signature on older engines (like Chrome < 50)
* while leveraging native Promises on modern browsers.
*/
function safeSetRemoteDescription(pc, description) {
	if (supportsPromiseWebRTC) return pc.setRemoteDescription(description);
	return new Promise((resolve, reject) => {
		try {
			pc.setRemoteDescription(description, resolve, reject);
		} catch (err) {
			reject(err);
		}
	});
}
// ../../node_modules/.pnpm/ms@2.1.3/node_modules/ms/index.js
var require_ms = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	/**
	* Helpers.
	*/
	var s = 1e3;
	var m = s * 60;
	var h = m * 60;
	var d = h * 24;
	var w = d * 7;
	var y = d * 365.25;
	/**
	* Parse or format the given `val`.
	*
	* Options:
	*
	*  - `long` verbose formatting [false]
	*
	* @param {String|Number} val
	* @param {Object} [options]
	* @throws {Error} throw an error if val is not a non-empty string or a number
	* @return {String|Number}
	* @api public
	*/
	module.exports = function(val, options) {
		options = options || {};
		var type = typeof val;
		if (type === "string" && val.length > 0) return parse(val);
		else if (type === "number" && isFinite(val)) return options.long ? fmtLong(val) : fmtShort(val);
		throw new Error("val is not a non-empty string or a valid number. val=" + JSON.stringify(val));
	};
	/**
	* Parse the given `str` and return milliseconds.
	*
	* @param {String} str
	* @return {Number}
	* @api private
	*/
	function parse(str) {
		str = String(str);
		if (str.length > 100) return;
		var match = /^(-?(?:\d+)?\.?\d+) *(milliseconds?|msecs?|ms|seconds?|secs?|s|minutes?|mins?|m|hours?|hrs?|h|days?|d|weeks?|w|years?|yrs?|y)?$/i.exec(str);
		if (!match) return;
		var n = parseFloat(match[1]);
		switch ((match[2] || "ms").toLowerCase()) {
			case "years":
			case "year":
			case "yrs":
			case "yr":
			case "y": return n * y;
			case "weeks":
			case "week":
			case "w": return n * w;
			case "days":
			case "day":
			case "d": return n * d;
			case "hours":
			case "hour":
			case "hrs":
			case "hr":
			case "h": return n * h;
			case "minutes":
			case "minute":
			case "mins":
			case "min":
			case "m": return n * m;
			case "seconds":
			case "second":
			case "secs":
			case "sec":
			case "s": return n * s;
			case "milliseconds":
			case "millisecond":
			case "msecs":
			case "msec":
			case "ms": return n;
			default: return;
		}
	}
	/**
	* Short format for `ms`.
	*
	* @param {Number} ms
	* @return {String}
	* @api private
	*/
	function fmtShort(ms) {
		var msAbs = Math.abs(ms);
		if (msAbs >= d) return Math.round(ms / d) + "d";
		if (msAbs >= h) return Math.round(ms / h) + "h";
		if (msAbs >= m) return Math.round(ms / m) + "m";
		if (msAbs >= s) return Math.round(ms / s) + "s";
		return ms + "ms";
	}
	/**
	* Long format for `ms`.
	*
	* @param {Number} ms
	* @return {String}
	* @api private
	*/
	function fmtLong(ms) {
		var msAbs = Math.abs(ms);
		if (msAbs >= d) return plural(ms, msAbs, d, "day");
		if (msAbs >= h) return plural(ms, msAbs, h, "hour");
		if (msAbs >= m) return plural(ms, msAbs, m, "minute");
		if (msAbs >= s) return plural(ms, msAbs, s, "second");
		return ms + " ms";
	}
	/**
	* Pluralization helper.
	*/
	function plural(ms, msAbs, n, name) {
		var isPlural = msAbs >= n * 1.5;
		return Math.round(ms / n) + " " + name + (isPlural ? "s" : "");
	}
}));
// ../../node_modules/.pnpm/debug@4.4.3/node_modules/debug/src/common.js
var require_common = /* @__PURE__ */ __commonJSMin(((exports, module) => {
	/**
	* This is the common logic for both the Node.js and web browser
	* implementations of `debug()`.
	*/
	function setup(env) {
		createDebug.debug = createDebug;
		createDebug.default = createDebug;
		createDebug.coerce = coerce;
		createDebug.disable = disable;
		createDebug.enable = enable;
		createDebug.enabled = enabled;
		createDebug.humanize = require_ms();
		createDebug.destroy = destroy;
		Object.keys(env).forEach((key) => {
			createDebug[key] = env[key];
		});
		/**
		* The currently active debug mode names, and names to skip.
		*/
		createDebug.names = [];
		createDebug.skips = [];
		/**
		* Map of special "%n" handling functions, for the debug "format" argument.
		*
		* Valid key names are a single, lower or upper-case letter, i.e. "n" and "N".
		*/
		createDebug.formatters = {};
		/**
		* Selects a color for a debug namespace
		* @param {String} namespace The namespace string for the debug instance to be colored
		* @return {Number|String} An ANSI color code for the given namespace
		* @api private
		*/
		function selectColor(namespace) {
			let hash = 0;
			for (let i = 0; i < namespace.length; i++) {
				hash = (hash << 5) - hash + namespace.charCodeAt(i);
				hash |= 0;
			}
			return createDebug.colors[Math.abs(hash) % createDebug.colors.length];
		}
		createDebug.selectColor = selectColor;
		/**
		* Create a debugger with the given `namespace`.
		*
		* @param {String} namespace
		* @return {Function}
		* @api public
		*/
		function createDebug(namespace) {
			let prevTime;
			let enableOverride = null;
			let namespacesCache;
			let enabledCache;
			function debug(...args) {
				if (!debug.enabled) return;
				const self = debug;
				const curr = Number(/* @__PURE__ */ new Date());
				self.diff = curr - (prevTime || curr);
				self.prev = prevTime;
				self.curr = curr;
				prevTime = curr;
				args[0] = createDebug.coerce(args[0]);
				if (typeof args[0] !== "string") args.unshift("%O");
				let index = 0;
				args[0] = args[0].replace(/%([a-zA-Z%])/g, (match, format) => {
					if (match === "%%") return "%";
					index++;
					const formatter = createDebug.formatters[format];
					if (typeof formatter === "function") {
						const val = args[index];
						match = formatter.call(self, val);
						args.splice(index, 1);
						index--;
					}
					return match;
				});
				createDebug.formatArgs.call(self, args);
				(self.log || createDebug.log).apply(self, args);
			}
			debug.namespace = namespace;
			debug.useColors = createDebug.useColors();
			debug.color = createDebug.selectColor(namespace);
			debug.extend = extend;
			debug.destroy = createDebug.destroy;
			Object.defineProperty(debug, "enabled", {
				enumerable: true,
				configurable: false,
				get: () => {
					if (enableOverride !== null) return enableOverride;
					if (namespacesCache !== createDebug.namespaces) {
						namespacesCache = createDebug.namespaces;
						enabledCache = createDebug.enabled(namespace);
					}
					return enabledCache;
				},
				set: (v) => {
					enableOverride = v;
				}
			});
			if (typeof createDebug.init === "function") createDebug.init(debug);
			return debug;
		}
		function extend(namespace, delimiter) {
			const newDebug = createDebug(this.namespace + (typeof delimiter === "undefined" ? ":" : delimiter) + namespace);
			newDebug.log = this.log;
			return newDebug;
		}
		/**
		* Enables a debug mode by namespaces. This can include modes
		* separated by a colon and wildcards.
		*
		* @param {String} namespaces
		* @api public
		*/
		function enable(namespaces) {
			createDebug.save(namespaces);
			createDebug.namespaces = namespaces;
			createDebug.names = [];
			createDebug.skips = [];
			const split = (typeof namespaces === "string" ? namespaces : "").trim().replace(/\s+/g, ",").split(",").filter(Boolean);
			for (const ns of split) if (ns[0] === "-") createDebug.skips.push(ns.slice(1));
			else createDebug.names.push(ns);
		}
		/**
		* Checks if the given string matches a namespace template, honoring
		* asterisks as wildcards.
		*
		* @param {String} search
		* @param {String} template
		* @return {Boolean}
		*/
		function matchesTemplate(search, template) {
			let searchIndex = 0;
			let templateIndex = 0;
			let starIndex = -1;
			let matchIndex = 0;
			while (searchIndex < search.length) if (templateIndex < template.length && (template[templateIndex] === search[searchIndex] || template[templateIndex] === "*")) {
				if (template[templateIndex] === "*") {
					starIndex = templateIndex;
					matchIndex = searchIndex;
					templateIndex++;
				} else {
					searchIndex++;
					templateIndex++;
				}
			} else if (starIndex !== -1) {
				templateIndex = starIndex + 1;
				matchIndex++;
				searchIndex = matchIndex;
			} else return false;
			while (templateIndex < template.length && template[templateIndex] === "*") templateIndex++;
			return templateIndex === template.length;
		}
		/**
		* Disable debug output.
		*
		* @return {String} namespaces
		* @api public
		*/
		function disable() {
			const namespaces = [...createDebug.names, ...createDebug.skips.map((namespace) => "-" + namespace)].join(",");
			createDebug.enable("");
			return namespaces;
		}
		/**
		* Returns true if the given mode name is enabled, false otherwise.
		*
		* @param {String} name
		* @return {Boolean}
		* @api public
		*/
		function enabled(name) {
			for (const skip of createDebug.skips) if (matchesTemplate(name, skip)) return false;
			for (const ns of createDebug.names) if (matchesTemplate(name, ns)) return true;
			return false;
		}
		/**
		* Coerce `val`.
		*
		* @param {Mixed} val
		* @return {Mixed}
		* @api private
		*/
		function coerce(val) {
			if (val instanceof Error) return val.stack || val.message;
			return val;
		}
		/**
		* XXX DO NOT USE. This is a temporary stub function.
		* XXX It WILL be removed in the next major release.
		*/
		function destroy() {
			console.warn("Instance method `debug.destroy()` is deprecated and no longer does anything. It will be removed in the next major version of `debug`.");
		}
		createDebug.enable(createDebug.load());
		return createDebug;
	}
	module.exports = setup;
}));
// src/diagnostics.ts
var import_browser = /* @__PURE__ */ __toESM((/* @__PURE__ */ __commonJSMin(((exports, module) => {
	/**
	* This is the web browser implementation of `debug()`.
	*/
	exports.formatArgs = formatArgs;
	exports.save = save;
	exports.load = load;
	exports.useColors = useColors;
	exports.storage = localstorage();
	exports.destroy = (() => {
		let warned = false;
		return () => {
			if (!warned) {
				warned = true;
				console.warn("Instance method `debug.destroy()` is deprecated and no longer does anything. It will be removed in the next major version of `debug`.");
			}
		};
	})();
	/**
	* Colors.
	*/
	exports.colors = [
		"#0000CC",
		"#0000FF",
		"#0033CC",
		"#0033FF",
		"#0066CC",
		"#0066FF",
		"#0099CC",
		"#0099FF",
		"#00CC00",
		"#00CC33",
		"#00CC66",
		"#00CC99",
		"#00CCCC",
		"#00CCFF",
		"#3300CC",
		"#3300FF",
		"#3333CC",
		"#3333FF",
		"#3366CC",
		"#3366FF",
		"#3399CC",
		"#3399FF",
		"#33CC00",
		"#33CC33",
		"#33CC66",
		"#33CC99",
		"#33CCCC",
		"#33CCFF",
		"#6600CC",
		"#6600FF",
		"#6633CC",
		"#6633FF",
		"#66CC00",
		"#66CC33",
		"#9900CC",
		"#9900FF",
		"#9933CC",
		"#9933FF",
		"#99CC00",
		"#99CC33",
		"#CC0000",
		"#CC0033",
		"#CC0066",
		"#CC0099",
		"#CC00CC",
		"#CC00FF",
		"#CC3300",
		"#CC3333",
		"#CC3366",
		"#CC3399",
		"#CC33CC",
		"#CC33FF",
		"#CC6600",
		"#CC6633",
		"#CC9900",
		"#CC9933",
		"#CCCC00",
		"#CCCC33",
		"#FF0000",
		"#FF0033",
		"#FF0066",
		"#FF0099",
		"#FF00CC",
		"#FF00FF",
		"#FF3300",
		"#FF3333",
		"#FF3366",
		"#FF3399",
		"#FF33CC",
		"#FF33FF",
		"#FF6600",
		"#FF6633",
		"#FF9900",
		"#FF9933",
		"#FFCC00",
		"#FFCC33"
	];
	/**
	* Currently only WebKit-based Web Inspectors, Firefox >= v31,
	* and the Firebug extension (any Firefox version) are known
	* to support "%c" CSS customizations.
	*
	* TODO: add a `localStorage` variable to explicitly enable/disable colors
	*/
	function useColors() {
		if (typeof window !== "undefined" && window.process && (window.process.type === "renderer" || window.process.__nwjs)) return true;
		if (typeof navigator !== "undefined" && navigator.userAgent && navigator.userAgent.toLowerCase().match(/(edge|trident)\/(\d+)/)) return false;
		let m;
		return typeof document !== "undefined" && document.documentElement && document.documentElement.style && document.documentElement.style.WebkitAppearance || typeof window !== "undefined" && window.console && (window.console.firebug || window.console.exception && window.console.table) || typeof navigator !== "undefined" && navigator.userAgent && (m = navigator.userAgent.toLowerCase().match(/firefox\/(\d+)/)) && parseInt(m[1], 10) >= 31 || typeof navigator !== "undefined" && navigator.userAgent && navigator.userAgent.toLowerCase().match(/applewebkit\/(\d+)/);
	}
	/**
	* Colorize log arguments if enabled.
	*
	* @api public
	*/
	function formatArgs(args) {
		args[0] = (this.useColors ? "%c" : "") + this.namespace + (this.useColors ? " %c" : " ") + args[0] + (this.useColors ? "%c " : " ") + "+" + module.exports.humanize(this.diff);
		if (!this.useColors) return;
		const c = "color: " + this.color;
		args.splice(1, 0, c, "color: inherit");
		let index = 0;
		let lastC = 0;
		args[0].replace(/%[a-zA-Z%]/g, (match) => {
			if (match === "%%") return;
			index++;
			if (match === "%c") lastC = index;
		});
		args.splice(lastC, 0, c);
	}
	/**
	* Invokes `console.debug()` when available.
	* No-op when `console.debug` is not a "function".
	* If `console.debug` is not available, falls back
	* to `console.log`.
	*
	* @api public
	*/
	exports.log = console.debug || console.log || (() => {});
	/**
	* Save `namespaces`.
	*
	* @param {String} namespaces
	* @api private
	*/
	function save(namespaces) {
		try {
			if (namespaces) exports.storage.setItem("debug", namespaces);
			else exports.storage.removeItem("debug");
		} catch (error) {}
	}
	/**
	* Load `namespaces`.
	*
	* @return {String} returns the previously persisted debug modes
	* @api private
	*/
	function load() {
		let r;
		try {
			r = exports.storage.getItem("debug") || exports.storage.getItem("DEBUG");
		} catch (error) {}
		if (!r && typeof process !== "undefined" && "env" in process) r = process.env.DEBUG;
		return r;
	}
	/**
	* Localstorage attempts to return the localstorage.
	*
	* This is necessary because safari throws
	* when a user disables cookies/localstorage
	* and you attempt to access it.
	*
	* @return {LocalStorage}
	* @api private
	*/
	function localstorage() {
		try {
			return localStorage;
		} catch (error) {}
	}
	module.exports = require_common()(exports);
	var { formatters } = module.exports;
	/**
	* Map %j to `JSON.stringify()`, since no Web Inspectors do that by default.
	*/
	formatters.j = function(v) {
		try {
			return JSON.stringify(v);
		} catch (error) {
			return "[UnexpectedJSONParseError]: " + error.message;
		}
	};
})))(), 1);
// src/types.ts
/**
* Base class for all errors and warnings emitted by the library, carrying a
* machine-readable `type` discriminator. Use `instanceof TypedError` to catch
* any library error regardless of its specific class.
*/
var TypedError = class extends Error {
	type;
	/**
	* The error that caused this one, if any — for example the `PeerError`
	* behind a `"peer-closed"` `RequestError`. Set by the constructor, because
	* `ErrorOptions.cause` is not available before ES2022.
	*/
	cause;
	constructor(type, message, cause) {
		super(message);
		this.type = type;
		this.cause = cause;
	}
};
/** Represents an error that occurred during a peer connection. */
var PeerError = class extends TypedError {
	/** Always `"PeerError"`; logs and stack traces show it in place of the generic `"Error"`. */
	name = "PeerError";
};
/** Represents a warning that occurred during a peer connection. */
var PeerWarning = class extends TypedError {
	/** Always `"PeerWarning"`; logs and stack traces show it in place of the generic `"Error"`. */
	name = "PeerWarning";
};
/** Represents an error that occurred during a tracker request. */
var TrackerError = class extends TypedError {
	/** Always `"TrackerError"`; logs and stack traces show it in place of the generic `"Error"`. */
	name = "TrackerError";
};
/** Represents a warning that occurred during a tracker request. */
var TrackerWarning = class extends TypedError {
	/** Always `"TrackerWarning"`; logs and stack traces show it in place of the generic `"Error"`. */
	name = "TrackerWarning";
};
/** Represents an error that occurred while establishing a peer connection. */
var PeerConnectError = class extends TypedError {
	/** Always `"PeerConnectError"`; logs and stack traces show it in place of the generic `"Error"`. */
	name = "PeerConnectError";
};
/**
* Represents an error that can occur during the request process, with a timestamp for when the error occurred.
* @template T - The specific type of request error.
*/
var RequestError = class extends TypedError {
	/** Always `"RequestError"`; logs and stack traces show it in place of the generic `"Error"`. */
	name = "RequestError";
	/** Error timestamp. */
	timestamp;
	/**
	* The status of an HTTP response the core refused for its status — a 404,
	* a 503 — to a request for the segment as the playlist gives it. Prefetch
	* makes such requests too: `CoreRequestError.httpStatus` is the status for
	* the player. Absent otherwise: a timeout, a network error, a body of the
	* wrong length, a peer's failure, and any answer to a range the core asked
	* for to go on from bytes it held (a `416`, a `403`), or to a byte range
	* answered with another status than `206`.
	*/
	httpStatus;
	/**
	* Constructs a new RequestError.
	* @param type - The specific error type.
	* @param message - Optional message describing the error.
	* @param cause - Optional underlying cause of the error.
	* @param httpStatus - The status of the HTTP response refused for it.
	*/
	constructor(type, message, cause, httpStatus) {
		super(type, message, cause);
		this.timestamp = performance.now();
		this.httpStatus = httpStatus;
	}
};
/**
* Custom error class for errors that occur during core network requests.
*
* A `"failed"` request is most often one whose HTTP attempt failed at the
* origin: the core makes one for each request of the player, after a peer
* that has the segment was tried where there was one, and leaves the
* retries to the player. Its `cause` is then that attempt's `RequestError`.
* A request also fails with no HTTP attempt, and then has no `cause` and no
* `httpStatus`: when the segment storage throws, when the loader cannot
* start, and, with HTTP off (`httpErrorRetries` 0), when a peer fails it.
*/
var CoreRequestError = class extends TypedError {
	/** Always `"CoreRequestError"`; logs and stack traces show it in place of the generic `"Error"`. */
	name = "CoreRequestError";
	/**
	* The status of the HTTP response that failed the request, for an
	* integration to report to its player as the player's own loader would —
	* a player retries by it. Absent where the failure has no such status: a
	* timeout, a network error, a body of the wrong length, or an answer to a
	* range the core asked for itself (see `RequestError.httpStatus`). Absent
	* too where the request joined an HTTP download that prefetch had started
	* before the player asked: a live segment fetched as soon as the playlist
	* lists it can meet a 404 that the player's own, later request would not.
	*/
	httpStatus;
	/**
	* @param type - The specific error type.
	* @param message - Optional message describing the error.
	* @param cause - Optional underlying cause of the error.
	* @param httpStatus - The status for the player to retry by.
	*/
	constructor(type, message, cause, httpStatus) {
		super(type, message, cause);
		this.httpStatus = httpStatus;
	}
};
// src/utils/abort-controller.ts
var AbortSignalPolyfill = class {
	aborted = false;
	#listeners = /* @__PURE__ */ new Set();
	addEventListener(_type, listener) {
		this.#listeners.add(listener);
	}
	removeEventListener(_type, listener) {
		this.#listeners.delete(listener);
	}
	dispatchEvent(_type) {
		this.aborted = true;
		for (const listener of this.#listeners) try {
			listener();
		} catch {}
		this.#listeners.clear();
	}
};
var AbortControllerPolyfill = class {
	signal = new AbortSignalPolyfill();
	abort() {
		this.signal.dispatchEvent("abort");
	}
};
var isAbortControllerSupported = typeof AbortController !== "undefined";
var SafeAbortController = isAbortControllerSupported ? AbortController : AbortControllerPolyfill;
// src/http-loader.ts
var HttpRequestExecutor = class {
	request;
	httpConfig;
	priority;
	onPeerBytesRejected;
	abortController = new SafeAbortController();
	/** The peer whose bytes or size this attempt failed on, if one did. */
	faultPeerId;
	expectedBytesLength;
	requestByteRange;
	onChunkDownloaded;
	isAborted() {
		return this.abortController.signal.aborted;
	}
	/**
	* @param priority - The fetch priority of the request the core builds:
	* `"high"` for a segment its player has requested, `"low"` for prefetch.
	* A browser without fetch priorities ignores it; a request built by
	* `httpRequestSetup` keeps its own.
	* @param onPeerBytesRejected - Called with the peer whose bytes this
	* download went on from, when they prove wrong, and why: the whole segment
	* failed `validateP2PSegment`, or HTTP gave another size. The caller closes
	* the connection to that peer with that cause.
	*/
	constructor(request, httpConfig, eventTarget, priority, onPeerBytesRejected = () => void 0) {
		this.request = request;
		this.httpConfig = httpConfig;
		this.priority = priority;
		this.onPeerBytesRejected = onPeerBytesRejected;
		this.onChunkDownloaded = eventTarget.getEventDispatcher("onChunkDownloaded");
		const { byteRange } = this.request.segment;
		if (byteRange) this.requestByteRange = { ...byteRange };
	}
	execute() {
		const startControls = {
			onAbort: () => this.abortController.abort(),
			notReceivingBytesTimeoutMs: this.httpConfig.httpNotReceivingBytesTimeoutMs,
			firstByteTimeoutMs: this.httpConfig.httpFirstByteTimeoutMs
		};
		if (this.request.tryCompleteByLoadedBytes(void 0, startControls, this.httpConfig.validateP2PSegment, this.onPeerBytesRejected)) return;
		if (this.request.loadedBytes !== 0) {
			this.requestByteRange = this.requestByteRange ?? { start: 0 };
			this.requestByteRange.start = this.requestByteRange.start + this.request.loadedBytes;
		}
		if (this.request.totalBytes) this.expectedBytesLength = this.request.totalBytes - this.request.loadedBytes;
		const requestControls = this.request.start({ downloadSource: "http" }, startControls);
		this.fetch(requestControls);
	}
	async fetch(requestControls) {
		const { segment } = this.request;
		let activeReader;
		let response;
		if (this.isAborted()) return;
		const onAbort = () => {
			try {
				activeReader?.cancel().catch(() => {});
			} catch {}
		};
		this.abortController.signal.addEventListener("abort", onAbort);
		const abortSignal = isAbortControllerSupported ? this.abortController.signal : void 0;
		try {
			let request = await this.httpConfig.httpRequestSetup?.(segment.url, segment.byteRange, abortSignal, this.requestByteRange);
			if (this.isAborted()) throw new DOMException("Request aborted", "AbortError");
			if (!request) {
				const headers = new Headers();
				if (this.requestByteRange) headers.set("Range", `bytes=${this.requestByteRange.start}-${this.requestByteRange.end ?? ""}`);
				const requestOptions = {
					headers,
					priority: this.priority
				};
				if (abortSignal) requestOptions.signal = abortSignal;
				request = new Request(segment.url, requestOptions);
			}
			if (this.isAborted()) throw new DOMException("Request aborted before request fetch", "AbortError");
			response = await window.fetch(request);
			if (this.isAborted()) throw new DOMException("Request aborted", "AbortError");
			requestControls.startResponse();
			this.handleResponseHeaders(response);
			if (!response.body || typeof response.body.getReader !== "function") {
				const arrayBuffer = await response.arrayBuffer();
				if (this.isAborted()) throw new DOMException("Request aborted", "AbortError");
				const value = new Uint8Array(arrayBuffer);
				requestControls.addLoadedChunk(value);
				this.onChunkDownloaded(value.byteLength, "http", void 0, segment.stream.type, this.request.infoHash);
			} else {
				const reader = response.body.getReader();
				activeReader = reader;
				for (;;) {
					if (this.isAborted()) throw new DOMException("Request aborted", "AbortError");
					const { done, value } = await reader.read();
					if (done) break;
					if (this.isAborted()) throw new DOMException("Request aborted", "AbortError");
					requestControls.addLoadedChunk(value);
					this.onChunkDownloaded(value.byteLength, "http", void 0, segment.stream.type, this.request.infoHash);
				}
			}
			if (this.isAborted()) throw new DOMException("Request aborted", "AbortError");
			const { heldBytes } = this.request;
			const { sizePeer } = heldBytes;
			if (sizePeer !== void 0 && heldBytes.isOverflow) throw this.rejectPeer(sizePeer, "p2p-segment-size-mismatch", "HTTP sent more than its size");
			if (heldBytes.isShort || heldBytes.isOverflow) throw new RequestError("http-bytes-mismatch", `HTTP response ${heldBytes.isShort ? "truncated" : "too long"}: received ${this.request.loadedBytes} of ${this.request.totalBytes} bytes`);
			if (this.request.loadedBytes === 0) {
				this.request.clearLoadedBytes();
				throw new RequestError("http-bytes-mismatch", "HTTP response carried no bytes");
			}
			if (this.isPeersDownload()) {
				const isValid = await this.request.validateData(this.httpConfig.validateP2PSegment);
				if (this.isAborted()) throw new DOMException("Request aborted", "AbortError");
				if (!isValid) throw this.rejectPeer(this.request.heldBytes.owner, "p2p-segment-validation-failed", "the segment failed validation");
			}
			requestControls.completeOnSuccess();
		} catch (error) {
			if (!activeReader && response?.body && !response.bodyUsed) response.body.cancel().catch(() => {});
			this.handleError(error, requestControls);
		} finally {
			this.abortController.signal.removeEventListener("abort", onAbort);
		}
	}
	handleResponseHeaders(response) {
		if (!response.ok) {
			const resumed = this.request.loadedBytes !== 0;
			const playerStatus = resumed ? void 0 : response.status;
			if (response.status === 406 || response.status === 416) {
				const sizePeer = this.request.heldBytes.peerForExcessBytes;
				if (response.status === 416 && sizePeer !== void 0) throw this.rejectPeer(sizePeer, "p2p-segment-size-mismatch", "more bytes than HTTP has");
				this.request.clearLoadedBytes();
				throw new RequestError("http-bytes-mismatch", response.statusText, void 0, playerStatus);
			} else {
				const { status } = response;
				if (resumed && status < 500 && status !== 408 && status !== 429) this.request.clearLoadedBytes();
				throw new RequestError("http-error", response.statusText, void 0, playerStatus);
			}
		}
		const { requestByteRange } = this;
		if (requestByteRange) {
			if (response.status === 200) {
				if (this.request.segment.byteRange) throw new RequestError("http-unexpected-status-code");
				else this.request.clearLoadedBytes();
			} else {
				if (response.status !== 206) throw new RequestError("http-unexpected-status-code", response.statusText);
				const contentLengthHeader = response.headers.get("Content-Length");
				const isLengthChecked = !!contentLengthHeader && this.expectedBytesLength !== void 0;
				if (isLengthChecked && this.expectedBytesLength !== Number(contentLengthHeader)) throw this.sizeMismatch(response);
				let isSizeChecked = isLengthChecked;
				const contentRangeHeader = response.headers.get("Content-Range");
				const contentRange = contentRangeHeader ? parseContentRangeHeader(contentRangeHeader) : void 0;
				if (contentRange) {
					const { from, to, total } = contentRange;
					const responseExpectedBytesLength = to !== void 0 && from !== void 0 ? to - from + 1 : void 0;
					const isTotalChecked = !this.request.segment.byteRange && total !== void 0 && this.request.totalBytes !== void 0;
					const isRangeLengthChecked = responseExpectedBytesLength !== void 0 && this.expectedBytesLength !== void 0;
					if (isRangeLengthChecked && this.expectedBytesLength !== responseExpectedBytesLength || isTotalChecked && total !== this.request.totalBytes || from !== void 0 && requestByteRange.start !== from || to !== void 0 && requestByteRange.end !== void 0 && requestByteRange.end !== to) throw this.sizeMismatch(response);
					isSizeChecked ||= isRangeLengthChecked || isTotalChecked;
					if (total !== void 0 && this.request.totalBytes === void 0) this.request.setTotalBytes(total);
				}
				if (isSizeChecked) this.request.confirmTotalBytes();
			}
		}
		if (response.status === 200) {
			if (this.request.heldBytes.sizePeer !== void 0) this.request.clearLoadedBytes();
			const contentLengthHeader = response.headers.get("Content-Length");
			const encoding = response.headers.get("Content-Encoding")?.trim();
			const isEncoded = !!encoding && encoding.toLowerCase() !== "identity";
			if (contentLengthHeader && !isEncoded && this.request.totalBytes === void 0) this.request.setTotalBytes(+contentLengthHeader);
		}
	}
	/**
	* Whether this download is a peer's: a peer sent some of the bytes held,
	* and `validateP2PSegment` is set. It is validated as the peer's, whichever
	* source finishes it.
	*/
	isPeersDownload() {
		return this.httpConfig.validateP2PSegment !== void 0 && this.request.heldBytes.hasPeerBytes;
	}
	/**
	* Clears the bytes held and tells the caller of the peer at fault. The
	* attempt fails as that peer's fault: it does not spend one of the
	* request's HTTP attempts.
	*/
	rejectPeer(peerId, type, reason) {
		this.request.clearLoadedBytes();
		if (peerId !== void 0) this.onPeerBytesRejected(peerId, type === "p2p-segment-validation-failed" ? "validation-failed" : "bytes-length-mismatch");
		this.faultPeerId = peerId;
		return new RequestError(type, `peer ${peerId ?? "?"}: ${reason}`);
	}
	/**
	* HTTP gives another size than expected. HTTP is the truth: where a peer
	* gave the size, that peer was wrong, with or without a validator. Where
	* the size came from HTTP itself or from the byte range, it is HTTP's
	* failure.
	*/
	sizeMismatch(response) {
		const { sizePeer } = this.request.heldBytes;
		if (sizePeer !== void 0) return this.rejectPeer(sizePeer, "p2p-segment-size-mismatch", "HTTP has another size");
		this.request.clearLoadedBytes();
		return new RequestError("http-bytes-mismatch", response.statusText);
	}
	handleError(error, requestControls) {
		if (this.isAborted()) return;
		if (error instanceof Error) {
			const httpLoaderError = error instanceof RequestError ? error : new RequestError("http-error", error.message);
			requestControls.failWithError(httpLoaderError, this.faultPeerId);
		}
	}
};
var rangeHeaderRegex = /^bytes (?:(?:(\d+)|)-(?:(\d+)|)|\*)\/(?:(\d+)|\*)$/;
function parseContentRangeHeader(headerValue) {
	const match = rangeHeaderRegex.exec(headerValue.trim());
	if (!match) return;
	const [, from, to, total] = match;
	return {
		from: from ? parseInt(from) : void 0,
		to: to ? parseInt(to) : void 0,
		total: total ? parseInt(total) : void 0
	};
}
// src/run-all.ts
/**
* Runs each step whatever the ones before it made of themselves, and reports
* what failed.
*
* Teardown is where this matters: an integrator's own segment storage is
* destroyed as part of it and is free to throw, and a teardown that stopped
* at the first failure leaves an adapter's loaders and listeners attached to
* a player it reports as released. The caller raises what came back once
* there is nothing left to let go of.
*
* Shared by the engine packages and exported for them alone: not part of
* the public API, and free to change in any release.
*
* @internal
*/
function runAll(steps) {
	const failures = [];
	for (const step of steps) try {
		step();
	} catch (failure) {
		failures.push(failure);
	}
	return failures;
}
// src/p2p/commands/types.ts
var PeerCommandType$1 = /* @__PURE__ */ function(PeerCommandType) {
	PeerCommandType[PeerCommandType["SegmentsAnnouncement"] = 0] = "SegmentsAnnouncement";
	PeerCommandType[PeerCommandType["SegmentRequest"] = 1] = "SegmentRequest";
	PeerCommandType[PeerCommandType["SegmentData"] = 2] = "SegmentData";
	PeerCommandType[PeerCommandType["SegmentDataSendingCompleted"] = 3] = "SegmentDataSendingCompleted";
	PeerCommandType[PeerCommandType["SegmentAbsent"] = 4] = "SegmentAbsent";
	PeerCommandType[PeerCommandType["CancelSegmentRequest"] = 5] = "CancelSegmentRequest";
	return PeerCommandType;
}({});
// src/utils/utils.ts
function getPromiseWithResolvers() {
	let resolve;
	let reject;
	return {
		promise: new Promise((res, rej) => {
			resolve = res;
			reject = rej;
		}),
		resolve,
		reject
	};
}
function queueMicrotask(fn) {
	Promise.resolve().then(fn);
}
function joinChunks(chunks, totalBytes) {
	totalBytes ??= chunks.reduce((sum, chunk) => sum + chunk.byteLength, 0);
	const buffer = new Uint8Array(totalBytes);
	let offset = 0;
	for (const chunk of chunks) {
		buffer.set(chunk, offset);
		offset += chunk.byteLength;
	}
	return buffer;
}
function getRandomItem(items) {
	return items[Math.floor(Math.random() * items.length)];
}
function getWeightedRandomItem(items, weightAccessor) {
	if (items.length === 0) throw new Error("Cannot get item from empty array");
	if (items.length === 1) return items[0];
	let totalWeight = 0;
	const weights = items.map((item) => {
		const weight = weightAccessor(item);
		totalWeight += weight;
		return weight;
	});
	let randomWeight = Math.random() * totalWeight;
	for (let i = 0; i < items.length; i++) {
		randomWeight -= weights[i];
		if (randomWeight <= 0) return items[i];
	}
	return items[items.length - 1];
}
function utf8ToUintArray(utf8String) {
	return new TextEncoder().encode(utf8String);
}
function isObject(item) {
	return !!item && typeof item === "object" && !Array.isArray(item);
}
function isArray(item) {
	return Array.isArray(item);
}
function filterUndefinedProps(obj) {
	function filter(obj) {
		if (isObject(obj)) {
			const result = {};
			Object.keys(obj).forEach((key) => {
				if (obj[key] !== void 0) {
					const value = filter(obj[key]);
					if (value !== void 0) result[key] = value;
				}
			});
			return result;
		} else return obj;
	}
	return filter(obj);
}
function deepCopy(item) {
	if (isArray(item)) return item.map((element) => deepCopy(element));
	else if (isObject(item)) {
		const copy = {};
		for (const key of Object.keys(item)) copy[key] = deepCopy(item[key]);
		return copy;
	} else return item;
}
function overrideConfig(target, updates, defaults = {}) {
	if (typeof target !== "object" || target === null || typeof updates !== "object" || updates === null) return target;
	Object.keys(updates).forEach((key) => {
		const keyStr = typeof key === "symbol" ? key.toString() : String(key);
		if (key === "__proto__" || key === "constructor" || key === "prototype") throw new Error(`Attempt to modify restricted property '${keyStr}'`);
		const updateValue = updates[key];
		const defaultValue = defaults[key];
		if (key in target) {
			if (updateValue === void 0) target[key] = defaultValue === void 0 ? void 0 : defaultValue;
			else target[key] = updateValue;
		}
	});
	return target;
}
function mergeAndFilterConfig(options) {
	const { defaultConfig, baseConfig = {}, specificStreamConfig = {} } = options;
	const mergedConfig = deepCopy({
		...defaultConfig,
		...baseConfig,
		...specificStreamConfig
	});
	const keysOfT = Object.keys(defaultConfig);
	const filteredConfig = {};
	keysOfT.forEach((key) => {
		if (key in mergedConfig) filteredConfig[key] = mergedConfig[key];
	});
	return filteredConfig;
}
// src/p2p/commands/binary-serialization.ts
var textEncoder = new TextEncoder();
var textDecoder = new TextDecoder("utf8");
var SerializedItem = {
	Min: -1,
	Int: 0,
	SimilarIntArray: 1,
	String: 2,
	Max: 3
};
function getRequiredBytesForInt(num) {
	if (num === 0) return 1;
	const necessaryBits = Math.floor(Math.log2(Math.abs(num))) + 2;
	return Math.ceil(necessaryBits / 8);
}
function intToBytes(num) {
	const isNegative = num < 0;
	const bytesAmountNumber = getRequiredBytesForInt(num);
	const bytes = new Uint8Array(bytesAmountNumber);
	num = Math.abs(num);
	for (let i = 0; i < bytesAmountNumber; i++) {
		const shift = 8 * (bytesAmountNumber - 1 - i);
		const byte = Math.floor(num / Math.pow(2, shift)) & 255;
		bytes[i] = byte;
	}
	if (isNegative) bytes[0] = bytes[0] | 128;
	return bytes;
}
function bytesToInt(bytes) {
	const byteLength = bytes.length;
	const getNumberPart = (byte, i) => {
		const shift = 8 * (byteLength - 1 - i);
		return byte * Math.pow(2, shift);
	};
	let number = getNumberPart(bytes[0] & 127, 0);
	for (let i = 1; i < byteLength; i++) number += getNumberPart(bytes[i], i);
	if ((bytes[0] & 128) >> 7 !== 0) number = -number;
	return number;
}
function serializeInt(num) {
	const numBytes = intToBytes(num);
	const numberMetadata = SerializedItem.Int << 4 | numBytes.length;
	return new Uint8Array([numberMetadata, ...numBytes]);
}
function deserializeInt(bytes) {
	if (bytes.length === 0) throw new Error("Buffer is too short");
	const metadata = bytes[0];
	if (metadata >> 4 !== SerializedItem.Int) throw new Error("Trying to deserialize integer with invalid serialized item code");
	const numberBytesLength = metadata & 15;
	if (numberBytesLength === 0) throw new Error("Invalid integer: zero byte length");
	if (numberBytesLength > 7) throw new Error("Invalid integer: byte length exceeds safe integer limit");
	const start = 1;
	const end = start + numberBytesLength;
	if (bytes.length < end) throw new Error("Buffer is too short");
	return {
		number: bytesToInt(bytes.subarray(start, end)),
		byteLength: numberBytesLength + 1
	};
}
function serializeUniqueSimilarIntArray(numbers) {
	const commonPartNumbersMap = /* @__PURE__ */ new Map();
	for (const number of numbers) {
		const diffByte = number & 255;
		const common = number - diffByte;
		const bytes = commonPartNumbersMap.get(common) ?? new ResizableUint8Array();
		if (!bytes.length) commonPartNumbersMap.set(common, bytes);
		bytes.push(diffByte);
	}
	const result = new ResizableUint8Array();
	result.push([SerializedItem.SimilarIntArray << 4, commonPartNumbersMap.size]);
	for (const [commonPart, binaryArray] of commonPartNumbersMap) {
		const { length } = binaryArray;
		const commonPartWithLength = commonPart + (length & 255);
		binaryArray.unshift(serializeInt(commonPartWithLength));
		result.push(binaryArray.getBuffer());
	}
	return result.getBuffer();
}
function deserializeUniqueSimilarIntArray(bytes) {
	if (bytes.length < 2) throw new Error("Buffer is too short");
	const [codeByte, commonPartArraysAmount] = bytes;
	if (codeByte >> 4 !== SerializedItem.SimilarIntArray) throw new Error("Trying to deserialize similar int array with invalid serialized item code");
	let offset = 2;
	const originalIntArr = [];
	for (let i = 0; i < commonPartArraysAmount; i++) {
		const { number: commonPartWithLength, byteLength } = deserializeInt(bytes.subarray(offset));
		offset += byteLength;
		const arrayLength = commonPartWithLength & 255;
		const actualLength = arrayLength === 0 ? 256 : arrayLength;
		const commonPart = commonPartWithLength - arrayLength;
		if (offset + actualLength > bytes.length) throw new Error("Malformed similar int array: buffer too short");
		for (let j = 0; j < actualLength; j++) {
			const diffPart = bytes[offset];
			originalIntArr.push(commonPart + diffPart);
			offset++;
		}
	}
	return {
		numbers: originalIntArr,
		byteLength: offset
	};
}
function serializeString(string) {
	const encoded = textEncoder.encode(string);
	const { length } = encoded;
	if (length > 4095) throw new Error("String exceeds maximum length of 4095 bytes");
	const bytes = new ResizableUint8Array();
	bytes.push([SerializedItem.String << 4 | length >> 8 & 15, length & 255]);
	bytes.push(encoded);
	return bytes.getBuffer();
}
function deserializeString(bytes) {
	if (bytes.length < 2) throw new Error("Buffer is too short");
	const [codeByte, lengthByte] = bytes;
	if (codeByte >> 4 !== SerializedItem.String) throw new Error("Trying to deserialize bytes (sting) with invalid serialized item code.");
	const length = (codeByte & 15) << 8 | lengthByte;
	if (bytes.length < length + 2) throw new Error("Malformed string: buffer too short");
	const stringBytes = bytes.subarray(2, length + 2);
	return {
		string: textDecoder.decode(stringBytes),
		byteLength: length + 2
	};
}
var ResizableUint8Array = class {
	#bytes = [];
	#length = 0;
	push(bytes) {
		this.#addBytes(bytes, "end");
	}
	unshift(bytes) {
		this.#addBytes(bytes, "start");
	}
	#addBytes(bytes, position) {
		let bytesToAdd;
		if (bytes instanceof Uint8Array) bytesToAdd = bytes;
		else if (Array.isArray(bytes)) bytesToAdd = new Uint8Array(bytes);
		else bytesToAdd = new Uint8Array([bytes]);
		this.#length += bytesToAdd.length;
		this.#bytes[position === "start" ? "unshift" : "push"](bytesToAdd);
	}
	getBytesChunks() {
		return this.#bytes;
	}
	getBuffer() {
		return joinChunks(this.#bytes, this.#length);
	}
	get length() {
		return this.#length;
	}
};
// src/p2p/commands/binary-command-creator.ts
var FRAME_PART_LENGTH = 4;
var commandFrameStart = stringToUtf8CodesBuffer("cstr", FRAME_PART_LENGTH);
var commandFrameEnd = stringToUtf8CodesBuffer("cend", FRAME_PART_LENGTH);
var commandDivFrameStart = stringToUtf8CodesBuffer("dstr", FRAME_PART_LENGTH);
var commandDivFrameEnd = stringToUtf8CodesBuffer("dend", FRAME_PART_LENGTH);
var startFrames = [commandFrameStart, commandDivFrameStart];
var endFrames = [commandFrameEnd, commandDivFrameEnd];
var commandFramesLength = commandFrameStart.length + commandFrameEnd.length;
function isCommandChunk(buffer) {
	if (buffer.length < commandFramesLength) return false;
	const { length } = commandFrameStart;
	const bufferEndingToCompare = buffer.subarray(-length);
	return startFrames.some((frame) => areBuffersEqual(buffer, frame, FRAME_PART_LENGTH)) && endFrames.some((frame) => areBuffersEqual(bufferEndingToCompare, frame, FRAME_PART_LENGTH));
}
function isFirstCommandChunk(buffer) {
	if (buffer.length < commandFramesLength) return false;
	return areBuffersEqual(buffer, commandFrameStart, FRAME_PART_LENGTH);
}
function isLastCommandChunk(buffer) {
	if (buffer.length < commandFramesLength) return false;
	return areBuffersEqual(buffer.subarray(-4), commandFrameEnd, FRAME_PART_LENGTH);
}
var BinaryCommandJoiningError = class extends Error {
	type;
	constructor(type) {
		super();
		this.type = type;
	}
};
var BinaryCommandChunksJoiner = class {
	#chunks = new ResizableUint8Array();
	#status = "joining";
	#onComplete;
	constructor(onComplete) {
		this.#onComplete = onComplete;
	}
	addCommandChunk(chunk) {
		if (this.#status === "completed") return;
		const isFirstChunk = isFirstCommandChunk(chunk);
		if (!this.#chunks.length && !isFirstChunk) throw new BinaryCommandJoiningError("no-first-chunk");
		if (this.#chunks.length && isFirstChunk) throw new BinaryCommandJoiningError("incomplete-joining");
		this.#chunks.push(this.#unframeCommandChunk(chunk));
		if (!isLastCommandChunk(chunk)) return;
		this.#status = "completed";
		this.#onComplete(this.#chunks.getBuffer());
	}
	#unframeCommandChunk(chunk) {
		if (chunk.length < commandFramesLength) throw new Error("Command chunk is too short to unframe");
		return chunk.subarray(FRAME_PART_LENGTH, chunk.length - FRAME_PART_LENGTH);
	}
};
var BinaryCommandCreator = class {
	#bytes = new ResizableUint8Array();
	#resultBuffers = [];
	#status = "creating";
	#maxChunkLength;
	constructor(commandType, maxChunkLength) {
		this.#maxChunkLength = maxChunkLength;
		this.#bytes.push(commandType);
	}
	addInteger(name, value) {
		this.#bytes.push(name.charCodeAt(0));
		const bytes = serializeInt(value);
		this.#bytes.push(bytes);
	}
	addUniqueSimilarIntArr(name, arr) {
		this.#bytes.push(name.charCodeAt(0));
		const bytes = serializeUniqueSimilarIntArray(arr);
		this.#bytes.push(bytes);
	}
	addString(name, string) {
		this.#bytes.push(name.charCodeAt(0));
		const bytes = serializeString(string);
		this.#bytes.push(bytes);
	}
	complete() {
		if (!this.#bytes.length) throw new Error("Buffer is empty");
		if (this.#status === "completed") return;
		this.#status = "completed";
		const unframedBuffer = this.#bytes.getBuffer();
		if (unframedBuffer.length + commandFramesLength <= this.#maxChunkLength) {
			this.#resultBuffers.push(frameBuffer(unframedBuffer, commandFrameStart, commandFrameEnd));
			return;
		}
		let chunksCount = Math.ceil(unframedBuffer.length / this.#maxChunkLength);
		if (Math.ceil(unframedBuffer.length / chunksCount) + commandFramesLength > this.#maxChunkLength) chunksCount++;
		for (const [i, chunk] of splitBufferToEqualChunks(unframedBuffer, chunksCount)) if (i === 0) this.#resultBuffers.push(frameBuffer(chunk, commandFrameStart, commandDivFrameEnd));
		else if (i === chunksCount - 1) this.#resultBuffers.push(frameBuffer(chunk, commandDivFrameStart, commandFrameEnd));
		else this.#resultBuffers.push(frameBuffer(chunk, commandDivFrameStart, commandDivFrameEnd));
	}
	getResultBuffers() {
		if (this.#status === "creating" || !this.#resultBuffers.length) throw new Error("Command is not complete.");
		return this.#resultBuffers;
	}
};
function deserializeCommand(bytes) {
	const [commandCode] = bytes;
	const deserializedCommand = { c: commandCode };
	let offset = 1;
	while (offset < bytes.length) {
		if (offset + 1 >= bytes.length) throw new Error("Malformed command buffer: truncated name/type header");
		const name = String.fromCharCode(bytes[offset]);
		offset++;
		switch (getDataTypeFromByte(bytes[offset])) {
			case SerializedItem.Int:
				{
					const { number, byteLength } = deserializeInt(bytes.subarray(offset));
					deserializedCommand[name] = number;
					offset += byteLength;
				}
				break;
			case SerializedItem.SimilarIntArray:
				{
					const { numbers, byteLength } = deserializeUniqueSimilarIntArray(bytes.subarray(offset));
					deserializedCommand[name] = numbers;
					offset += byteLength;
				}
				break;
			case SerializedItem.String: {
				const { string, byteLength } = deserializeString(bytes.subarray(offset));
				deserializedCommand[name] = string;
				offset += byteLength;
			}
		}
	}
	return validateCommand(deserializedCommand);
}
function getDataTypeFromByte(byte) {
	const typeCode = byte >> 4;
	if (!isSerializedItem(typeCode)) throw new Error("Not existing type");
	return typeCode;
}
function isSerializedItem(code) {
	return code > SerializedItem.Min && code < SerializedItem.Max;
}
function stringToUtf8CodesBuffer(string, length) {
	if (length && string.length !== length) throw new Error("Wrong string length");
	const buffer = new Uint8Array(length ?? string.length);
	for (let i = 0; i < string.length; i++) buffer[i] = string.charCodeAt(i);
	return buffer;
}
function* splitBufferToEqualChunks(buffer, chunksCount) {
	const chunkLength = Math.ceil(buffer.length / chunksCount);
	for (let i = 0; i < chunksCount; i++) yield [i, buffer.subarray(i * chunkLength, (i + 1) * chunkLength)];
}
function frameBuffer(buffer, frameStart, frameEnd) {
	const result = new Uint8Array(buffer.length + frameStart.length + frameEnd.length);
	result.set(frameStart);
	result.set(buffer, frameStart.length);
	result.set(frameEnd, frameStart.length + buffer.length);
	return result;
}
function areBuffersEqual(buffer1, buffer2, length) {
	for (let i = 0; i < length; i++) if (buffer1[i] !== buffer2[i]) return false;
	return true;
}
function validateCommand(command) {
	switch (command.c) {
		case PeerCommandType$1.SegmentsAnnouncement: return command;
		case PeerCommandType$1.SegmentRequest:
			assertNumberFields(command, "i", "r");
			return command;
		case PeerCommandType$1.SegmentData:
			assertNumberFields(command, "i", "r", "s");
			return command;
		case PeerCommandType$1.SegmentAbsent:
		case PeerCommandType$1.CancelSegmentRequest:
		case PeerCommandType$1.SegmentDataSendingCompleted:
			assertNumberFields(command, "i", "r");
			return command;
		default: throw new Error(`Unknown peer command type: ${String(command.c)}`);
	}
}
function assertNumberFields(obj, ...fields) {
	for (const field of fields) if (typeof obj[field] !== "number") throw new Error(`Expected number field "${field}", got ${typeof obj[field]}`);
}
// src/p2p/commands/commands.ts
function serializeSegmentAnnouncementCommand(command, maxChunkSize) {
	const { c: commandCode, p: loadingByHttp, l: loaded } = command;
	const creator = new BinaryCommandCreator(commandCode, maxChunkSize);
	if (loaded?.length) creator.addUniqueSimilarIntArr("l", loaded);
	if (loadingByHttp?.length) creator.addUniqueSimilarIntArr("p", loadingByHttp);
	creator.complete();
	return creator.getResultBuffers();
}
function serializePeerSegmentCommand(command, maxChunkSize) {
	const creator = new BinaryCommandCreator(command.c, maxChunkSize);
	creator.addInteger("i", command.i);
	creator.addInteger("r", command.r);
	creator.complete();
	return creator.getResultBuffers();
}
function serializePeerSendSegmentCommand(command, maxChunkSize) {
	const creator = new BinaryCommandCreator(command.c, maxChunkSize);
	creator.addInteger("i", command.i);
	creator.addInteger("s", command.s);
	creator.addInteger("r", command.r);
	creator.complete();
	return creator.getResultBuffers();
}
function serializePeerSegmentRequestCommand(command, maxChunkSize) {
	const creator = new BinaryCommandCreator(command.c, maxChunkSize);
	creator.addInteger("i", command.i);
	creator.addInteger("r", command.r);
	if (command.b) creator.addInteger("b", command.b);
	creator.complete();
	return creator.getResultBuffers();
}
function serializePeerCommand(command, maxChunkSize) {
	switch (command.c) {
		case PeerCommandType$1.CancelSegmentRequest:
		case PeerCommandType$1.SegmentAbsent:
		case PeerCommandType$1.SegmentDataSendingCompleted: return serializePeerSegmentCommand(command, maxChunkSize);
		case PeerCommandType$1.SegmentRequest: return serializePeerSegmentRequestCommand(command, maxChunkSize);
		case PeerCommandType$1.SegmentsAnnouncement: return serializeSegmentAnnouncementCommand(command, maxChunkSize);
		case PeerCommandType$1.SegmentData: return serializePeerSendSegmentCommand(command, maxChunkSize);
	}
}
// src/p2p/commands/index.ts
var commands_exports = /* @__PURE__ */ __exportAll({
	BinaryCommandChunksJoiner: () => BinaryCommandChunksJoiner,
	PeerCommandType: () => PeerCommandType$1,
	deserializeCommand: () => deserializeCommand,
	isCommandChunk: () => isCommandChunk,
	serializePeerCommand: () => serializePeerCommand
});
// src/webtorrent/utils.ts
function getRTCError(event, fallbackMessage = "RTC error") {
	const errorEvent = event;
	if (errorEvent.error instanceof Error) return errorEvent.error;
	const msg = errorEvent.error?.message ?? fallbackMessage;
	return new Error(msg);
}
function getRTCErrorMessage(event, fallbackMessage = "RTC error") {
	return getRTCError(event, fallbackMessage).message;
}
function isTerminalConnectionState(state) {
	return state === "failed" || state === "closed" || state === "disconnected";
}
// src/webtorrent/data-channel-sender.ts
var MAX_BUFFERED_AMOUNT = 65536;
/**
* How long the send may sit on a full buffer without any of it draining. A
* peer that stops reading while holding the connection open would otherwise
* leave the send unsettled for good: SCTP keeps the channel healthy, no
* `bufferedamountlow` ever arrives, and the peer reads as uploading forever,
* which exempts it from churn cleanup and blocks its next upload. Ten
* seconds without a single byte leaving a 64 KB buffer is well below any
* throughput worth keeping the slot for.
*/
var STALL_TIMEOUT_MS = 1e4;
var DataChannelSender = class {
	channel;
	maxMessageSize;
	#currentSendContext;
	constructor(channel, maxMessageSize) {
		this.channel = channel;
		this.maxMessageSize = maxMessageSize;
	}
	async sendData(data, onChunkSent) {
		if (this.#currentSendContext) throw new Error("Already sending data");
		if (this.channel.readyState !== "open") throw new Error("Data channel is not open");
		this.channel.bufferedAmountLowThreshold = MAX_BUFFERED_AMOUNT;
		const { promise, resolve, reject } = getPromiseWithResolvers();
		let offset = 0;
		let isSettled = false;
		let stallTimeoutId;
		let stalledAtOffset = -1;
		const clearStallTimeout = () => {
			if (stallTimeoutId === void 0) return;
			clearTimeout(stallTimeoutId);
			stallTimeoutId = void 0;
		};
		const cleanup = () => {
			if (isSettled) return false;
			isSettled = true;
			clearStallTimeout();
			this.#currentSendContext = void 0;
			this.channel.removeEventListener("bufferedamountlow", sendChunks);
			this.channel.removeEventListener("closing", onClose);
			this.channel.removeEventListener("close", onClose);
			this.channel.removeEventListener("error", onError);
			return true;
		};
		this.#currentSendContext = { cancel: () => {
			if (cleanup()) reject(/* @__PURE__ */ new Error("Send cancelled"));
		} };
		const onClose = () => {
			if (cleanup()) reject(/* @__PURE__ */ new Error("Data channel closed"));
		};
		const onError = (event) => {
			if (!cleanup()) return;
			const message = getRTCErrorMessage(event, "Unknown error");
			reject(/* @__PURE__ */ new Error(`Data channel error: ${message}`));
		};
		const buffer = ArrayBuffer.isView(data) ? data.buffer : data;
		const byteOffset = ArrayBuffer.isView(data) ? data.byteOffset : 0;
		const onStall = () => {
			stallTimeoutId = void 0;
			if (cleanup()) reject(/* @__PURE__ */ new Error(`Send stalled: nothing sent for ${STALL_TIMEOUT_MS} ms (${offset} of ${data.byteLength} bytes sent)`));
		};
		const sendChunks = () => {
			if (isSettled) return;
			if (this.channel.readyState !== "open") {
				if (cleanup()) reject(/* @__PURE__ */ new Error(`Data channel not open (state: ${this.channel.readyState})`));
				return;
			}
			try {
				while (offset < data.byteLength) {
					if (this.channel.bufferedAmount > MAX_BUFFERED_AMOUNT) {
						if (stallTimeoutId === void 0 || offset !== stalledAtOffset) {
							clearStallTimeout();
							stalledAtOffset = offset;
							stallTimeoutId = setTimeout(onStall, STALL_TIMEOUT_MS);
						}
						return;
					}
					const bytesToSend = Math.min(this.maxMessageSize, data.byteLength - offset);
					const chunk = new Uint8Array(buffer, byteOffset + offset, bytesToSend);
					this.channel.send(chunk);
					offset += bytesToSend;
					onChunkSent?.(bytesToSend);
					if (!this.#currentSendContext) return;
				}
			} catch (error) {
				if (cleanup()) reject(error instanceof Error ? error : new Error(String(error)));
				return;
			}
			if (cleanup()) resolve();
		};
		this.channel.addEventListener("bufferedamountlow", sendChunks);
		this.channel.addEventListener("closing", onClose);
		this.channel.addEventListener("close", onClose);
		this.channel.addEventListener("error", onError);
		sendChunks();
		return promise;
	}
	cancel() {
		this.#currentSendContext?.cancel();
	}
};
// src/p2p/peer-protocol.ts
var logger = (0, import_browser.default)("p2pml-core:peer-protocol");
var PeerProtocol = class {
	#commandChunks;
	#dataChannelSender;
	#uploadingRequestId;
	#onChunkDownloaded;
	#onChunkUploaded;
	#channel;
	#peerConfig;
	#eventHandlers;
	#peerId;
	constructor(channel, peerConfig, eventHandlers, eventTarget, peerId) {
		this.#channel = channel;
		this.#peerConfig = peerConfig;
		this.#eventHandlers = eventHandlers;
		this.#peerId = peerId;
		this.#dataChannelSender = new DataChannelSender(channel, peerConfig.webRtcMaxMessageSize);
		this.#onChunkDownloaded = eventTarget.getEventDispatcher("onChunkDownloaded");
		this.#onChunkUploaded = eventTarget.getEventDispatcher("onChunkUploaded");
		channel.binaryType = "arraybuffer";
		channel.addEventListener("message", this.#onMessageReceived);
	}
	#onMessageReceived = (event) => {
		try {
			const data = new Uint8Array(event.data);
			if (isCommandChunk(data)) this.#receivingCommandBytes(data);
			else {
				if (!this.#eventHandlers.onSegmentChunkReceived(data)) return;
				this.#onChunkDownloaded(data.byteLength, "p2p", this.#peerId, this.#peerConfig.streamType, this.#peerConfig.infoHash);
			}
		} catch (err) {
			logger("error handling data channel message: %O", err);
			this.#eventHandlers.onProtocolError(err);
		}
	};
	sendCommand(command) {
		if (this.#channel.readyState !== "open") throw new Error(`cannot send command ${command.c} (channel state: ${this.#channel.readyState})`);
		const binaryCommandBuffers = serializePeerCommand(command, this.#peerConfig.webRtcMaxMessageSize);
		for (const buffer of binaryCommandBuffers) this.#channel.send(buffer);
	}
	stopUploadingSegmentData() {
		this.#dataChannelSender.cancel();
		this.#uploadingRequestId = void 0;
	}
	getUploadingRequestId() {
		return this.#uploadingRequestId;
	}
	async splitSegmentDataToChunksAndUploadAsync(data, requestId) {
		if (this.#uploadingRequestId !== void 0) throw new Error(`Some segment data is already uploading.`);
		this.#uploadingRequestId = requestId;
		try {
			await this.#dataChannelSender.sendData(data, (chunkSize) => {
				this.#onChunkUploaded(chunkSize, this.#peerId, this.#peerConfig.streamType, this.#peerConfig.infoHash);
			});
		} finally {
			if (this.#uploadingRequestId === requestId) this.#uploadingRequestId = void 0;
		}
	}
	#receivingCommandBytes(buffer) {
		this.#commandChunks ??= new BinaryCommandChunksJoiner((commandBuffer) => {
			this.#commandChunks = void 0;
			let command;
			try {
				command = deserializeCommand(commandBuffer);
			} catch (err) {
				logger("error deserializing command: %O", err);
				this.#eventHandlers.onProtocolError(err);
				return;
			}
			this.#eventHandlers.onCommandReceived(command);
		});
		try {
			this.#commandChunks.addCommandChunk(buffer);
		} catch (err) {
			logger("error receiving command chunks: %O", err);
			this.#commandChunks = void 0;
			this.#eventHandlers.onProtocolError(err);
		}
	}
	destroy() {
		this.#channel.removeEventListener("message", this.#onMessageReceived);
		this.#dataChannelSender.cancel();
		this.#commandChunks = void 0;
		this.#uploadingRequestId = void 0;
	}
};
// src/bandwidth-calculator.ts
var MIN_TIME_DIFF_MS = 1;
/**
* One download as the calculator measures it: from its start — the request,
* so the wait for the response is part of it — to its last byte, on the wall
* clock and on the loading-only clock. Returned by `startLoading`, and handed
* back to `addBytes` and `stopLoading`.
*/
var Download = class {
	startedAt;
	startedAtLoading;
	bytes = 0;
	stoppedAt;
	stoppedAtLoading;
	/** Removed by `clear()`: what its owner still reports is not out of order. */
	cleared = false;
	constructor(startedAt, startedAtLoading) {
		this.startedAt = startedAt;
		this.startedAtLoading = startedAtLoading;
	}
};
/**
* Measures bandwidth over a time window from the downloads that overlap it.
*
* The unit is the download, not the chunk. A chunk is stamped when it
* arrives, which says nothing about how long its bytes took: the wait for a
* response ends with one burst, and downloads that run side by side deliver
* their chunks interleaved. So each download spreads its bytes evenly over its
* own time, from its start to its last byte — or to now, while it runs — and a
* window takes the share that falls inside it. The window's time runs from its
* start, or from the earliest download in it if that is later, to its end.
*
* Two clocks: the wall clock, and a loading-only clock that stands still while
* nothing is downloading, so that idle time does not dilute the rate.
*/
var BandwidthCalculator = class {
	clearThresholdMs;
	downloads = [];
	loading = /* @__PURE__ */ new Set();
	/** Wall-clock time during which nothing was downloading. */
	idleTime = 0;
	/** When the last download stopped, while nothing is downloading. */
	idleSince;
	constructor(clearThresholdMs = 2e4) {
		this.clearThresholdMs = clearThresholdMs;
	}
	/** How many downloads are under way. */
	get loadingCount() {
		return this.loading.size;
	}
	startLoading(now = performance.now()) {
		if (this.loading.size === 0 && this.idleSince !== void 0) {
			this.idleTime += now - this.idleSince;
			this.idleSince = void 0;
		}
		this.clearStale(now);
		const download = new Download(now, this.loadingClock(now));
		this.loading.add(download);
		this.downloads.push(download);
		return download;
	}
	/** A download stopped, or cleared since, takes no more bytes. */
	addBytes(download, bytesLength) {
		if (!this.loading.has(download)) {
			reportOutOfOrder(download, "bytes");
			return;
		}
		download.bytes += bytesLength;
	}
	/** Does nothing for a download stopped already, or cleared since. */
	stopLoading(download, now = performance.now()) {
		if (!this.loading.delete(download)) {
			reportOutOfOrder(download, "stop");
			return;
		}
		download.stoppedAt = now;
		download.stoppedAtLoading = this.loadingClock(now);
		if (this.loading.size === 0) this.idleSince = now;
	}
	/** Bits per second over the last `seconds` during which something loaded. */
	getBandwidthLoadingOnly(seconds, now = performance.now()) {
		const end = this.loadingClock(now);
		return this.rate(end - seconds * 1e3, end, (download) => [download.startedAtLoading, download.stoppedAtLoading ?? end]);
	}
	/**
	* Bits per second over the last `seconds` of wall-clock time, idle time
	* included, and none of it before `ignoreThresholdTimestamp`.
	*/
	getBandwidth(seconds, ignoreThresholdTimestamp = Number.NEGATIVE_INFINITY, now = performance.now()) {
		const start = Math.max(now - seconds * 1e3, ignoreThresholdTimestamp);
		return this.rate(start, now, (download) => [download.startedAt, download.stoppedAt ?? now]);
	}
	clear() {
		for (const download of this.downloads) download.cleared = true;
		this.downloads = [];
		this.loading.clear();
		this.idleTime = 0;
		this.idleSince = void 0;
	}
	/** Stands still while nothing is downloading. */
	loadingClock(now) {
		return (this.idleSince ?? now) - this.idleTime;
	}
	rate(from, to, span) {
		let bytes = 0;
		let earliest = Number.POSITIVE_INFINITY;
		for (const download of this.downloads) {
			const [start, end] = span(download);
			if (end < from || start > to) continue;
			earliest = Math.min(earliest, start);
			const duration = end - start;
			if (duration <= 0) {
				bytes += download.bytes;
				continue;
			}
			const overlap = Math.min(end, to) - Math.max(start, from);
			bytes += download.bytes * overlap / duration;
		}
		if (bytes === 0) return 0;
		const time = Math.max(to - Math.max(from, earliest), MIN_TIME_DIFF_MS);
		return bytes * 8e3 / time;
	}
	/** Drops downloads that ended longer ago than any window reaches back. */
	clearStale(now) {
		const threshold = this.loadingClock(now) - this.clearThresholdMs;
		this.downloads = this.downloads.filter((download) => download.stoppedAtLoading === void 0 || download.stoppedAtLoading > threshold);
	}
};
/**
* Bytes or a stop for a download that is not loading. Its owner lost track
* of it: bytes go uncounted, and a download it went on to treat as stopped
* may still be loading here — which runs the loading-only clock for ever.
*/
function reportOutOfOrder(download, call) {
	if (download.cleared) return;
}
// src/p2p/peer.ts
var { PeerCommandType } = commands_exports;
var Peer = class {
	id;
	channel;
	eventTarget;
	#peerProtocol;
	#downloadingContext;
	#loadedSegments = /* @__PURE__ */ new Set();
	#httpLoadingSegments = /* @__PURE__ */ new Set();
	#consecutiveTimeouts = 0;
	#bandwidthCalculator = new BandwidthCalculator();
	/** The segment download under way, as the calculator measures it. */
	#bandwidthDownload;
	#cachedDownloadBandwidth = {
		value: 0,
		timestamp: 0
	};
	#logger = (0, import_browser.default)("p2pml-core:peer");
	#nextRequestId = 0;
	#latestRequestedUploadRequestId;
	#isDestroyed = false;
	connectedAt = performance.now();
	#closeConnection;
	#diagnosticsToken;
	#eventHandlers;
	#peerConfig;
	get isDestroyed() {
		return this.#isDestroyed;
	}
	constructor(id, channel, closeConnection, eventHandlers, peerConfig, eventTarget) {
		this.id = id;
		this.channel = channel;
		this.eventTarget = eventTarget;
		this.#closeConnection = closeConnection;
		this.#diagnosticsToken = void 0;
		this.#eventHandlers = eventHandlers;
		this.#peerConfig = peerConfig;
		this.#peerProtocol = new PeerProtocol(channel, peerConfig, {
			onSegmentChunkReceived: this.#onSegmentChunkReceived,
			onCommandReceived: (command) => void this.#onCommandReceived(command).catch((error) => {
				this.#logger("error processing command %O: %O", command, error);
				this.destroy(false, new PeerError("protocol-violation", error instanceof Error ? error.message : "Error processing command", error));
			}),
			onProtocolError: (error) => {
				this.destroy(false, new PeerError("protocol-violation", error instanceof Error ? error.message : "Protocol error", error));
			}
		}, eventTarget, id);
	}
	get downloadingSegment() {
		return this.#downloadingContext?.request.segment;
	}
	get isUploadingSegment() {
		return this.#peerProtocol.getUploadingRequestId() !== void 0;
	}
	getDownloadBandwidth() {
		const now = performance.now();
		if (now - this.#cachedDownloadBandwidth.timestamp > 1e3) {
			this.#cachedDownloadBandwidth.value = this.#bandwidthCalculator.getBandwidthLoadingOnly(15);
			this.#cachedDownloadBandwidth.timestamp = now;
		}
		return this.#cachedDownloadBandwidth.value;
	}
	getSegmentStatus(segment) {
		const { externalId } = segment;
		if (this.#loadedSegments.has(externalId)) return "loaded";
		if (this.#httpLoadingSegments.has(externalId)) return "http-loading";
	}
	#onCommandReceived = async (command) => {
		switch (command.c) {
			case PeerCommandType.SegmentsAnnouncement:
				this.#loadedSegments = new Set(command.l);
				this.#httpLoadingSegments = new Set(command.p);
				this.#eventHandlers.onSegmentsAnnouncement();
				break;
			case PeerCommandType.SegmentRequest:
				this.#latestRequestedUploadRequestId = command.r;
				this.#peerProtocol.stopUploadingSegmentData();
				this.#eventHandlers.onSegmentRequested(this, command.i, command.r, command.b);
				break;
			case PeerCommandType.SegmentData:
				{
					if (!this.#downloadingContext) break;
					if (this.#downloadingContext.isSegmentDataCommandReceived) break;
					const { request, requestId } = this.#downloadingContext;
					if (request.segment.externalId !== command.i || requestId !== command.r) break;
					if (command.s === 0 && request.loadedBytes === 0) {
						this.#destroyOnPeerError("bytes-length-mismatch", "Peer sent a segment of zero length");
						break;
					}
					this.#downloadingContext.isSegmentDataCommandReceived = true;
					if (request.totalBytes === void 0) request.setTotalBytes(request.loadedBytes + command.s);
					else if (request.totalBytes - request.loadedBytes !== command.s) {
						const sizeFrom = request.heldBytes.sizePeer;
						if (sizeFrom !== void 0 && sizeFrom !== this.id) {
							this.#sendCancelSegmentRequestCommand(request.segment, requestId);
							request.clearLoadedBytes();
							this.#cancelSegmentDownloading("p2p-segment-size-conflict");
						} else this.#destroyOnPeerError("bytes-length-mismatch", "Peer response bytes length mismatch", request.heldBytes.hasBytesFrom(this.id));
					}
				}
				break;
			case PeerCommandType.SegmentDataSendingCompleted: {
				const downloadingContext = this.#downloadingContext;
				if (!downloadingContext?.isSegmentDataCommandReceived) return;
				const { request, controls, requestId } = downloadingContext;
				if (request.segment.externalId !== command.i || requestId !== command.r) {
					this.#destroyOnPeerError("protocol-violation", "Peer protocol violation");
					return;
				}
				if (!request.heldBytes.isComplete) {
					this.#destroyOnPeerError("bytes-length-mismatch", "Peer response bytes length mismatch");
					return;
				}
				const isValid = await request.validateData(this.#peerConfig.validateP2PSegment);
				if (this.#isDestroyed) return;
				if (this.#downloadingContext !== downloadingContext) return;
				if (!isValid) {
					this.#destroyOnPeerError("validation-failed", "P2P segment validation failed");
					return;
				}
				this.#consecutiveTimeouts = 0;
				controls.completeOnSuccess();
				this.#stopBandwidthDownload();
				this.#downloadingContext = void 0;
				break;
			}
			case PeerCommandType.SegmentAbsent:
				this.#loadedSegments.delete(command.i);
				if (this.#downloadingContext?.request.segment.externalId === command.i && this.#downloadingContext.requestId === command.r) this.#cancelSegmentDownloading("peer-segment-absent");
				break;
			case PeerCommandType.CancelSegmentRequest:
				if (this.#latestRequestedUploadRequestId === command.r) this.#latestRequestedUploadRequestId = void 0;
				if (this.#peerProtocol.getUploadingRequestId() !== command.r) break;
				this.#peerProtocol.stopUploadingSegmentData();
		}
	};
	#stopBandwidthDownload() {
		if (!this.#bandwidthDownload) return;
		this.#bandwidthCalculator.stopLoading(this.#bandwidthDownload);
		this.#bandwidthDownload = void 0;
	}
	#onSegmentChunkReceived = (chunk) => {
		if (!this.#downloadingContext?.isSegmentDataCommandReceived) return false;
		const { request, controls } = this.#downloadingContext;
		if (request.heldBytes.wouldOverflowWith(chunk.byteLength)) {
			this.#destroyOnPeerError("bytes-length-mismatch", "Peer response bytes length mismatch");
			return false;
		}
		if (this.#bandwidthDownload) this.#bandwidthCalculator.addBytes(this.#bandwidthDownload, chunk.byteLength);
		this.#cachedDownloadBandwidth.timestamp = 0;
		controls.addLoadedChunk(chunk);
		return true;
	};
	/**
	* Starts downloading the request's segment from this peer. `tag` says why
	* the attempt was started; it is set as the attempt starts, so it stays
	* with an attempt that settles at once.
	*
	* @returns Whether the attempt started. A destroyed peer starts none.
	*/
	downloadSegment(segmentRequest, tag) {
		if (this.#isDestroyed) return false;
		if (this.#downloadingContext) throw new Error("Some segment already is downloading");
		if (this.#peerConfig.validateP2PSegment) segmentRequest.dropBytesFromOtherPeers(this.id);
		if (segmentRequest.tryCompleteByLoadedBytes(tag, {
			notReceivingBytesTimeoutMs: this.#peerConfig.p2pNotReceivingBytesTimeoutMs,
			onAbort: () => void 0
		}, this.#peerConfig.validateP2PSegment, (peerId, cause) => {
			if (peerId === this.id) this.#destroyOnPeerError(cause, "P2P segment validation failed");
		})) return true;
		this.#bandwidthDownload = this.#bandwidthCalculator.startLoading();
		this.#nextRequestId = (this.#nextRequestId + 1) % 1e9;
		this.#downloadingContext = {
			request: segmentRequest,
			requestId: this.#nextRequestId,
			isSegmentDataCommandReceived: false,
			controls: segmentRequest.start({
				downloadSource: "p2p",
				peerId: this.id,
				tag
			}, {
				notReceivingBytesTimeoutMs: this.#peerConfig.p2pNotReceivingBytesTimeoutMs,
				onAbort: (error) => {
					if (!this.#downloadingContext || this.#downloadingContext.request !== segmentRequest) return;
					const { request, requestId } = this.#downloadingContext;
					this.#sendCancelSegmentRequestCommand(request.segment, requestId);
					this.#stopBandwidthDownload();
					if (error.type !== "abort") {
						this.#bandwidthCalculator.clear();
						this.#cachedDownloadBandwidth.timestamp = 0;
						this.#logger(`cleared bandwidth history due to ${error.type}`);
					}
					this.#downloadingContext = void 0;
					if (error.type !== "bytes-receiving-timeout") return;
					this.#consecutiveTimeouts++;
					if (this.#consecutiveTimeouts >= this.#peerConfig.p2pErrorRetries) this.destroy(false, new PeerError("timeout", "Too many timeout errors"));
					else this.#eventHandlers.onWarning(new PeerWarning("timeout-strike", `Timeout strike ${this.#consecutiveTimeouts}/${this.#peerConfig.p2pErrorRetries}`));
				}
			})
		};
		const command = {
			c: PeerCommandType.SegmentRequest,
			r: this.#downloadingContext.requestId,
			i: segmentRequest.segment.externalId
		};
		if (segmentRequest.loadedBytes) command.b = segmentRequest.loadedBytes;
		if (!this.#sendCommand(command)) this.#cancelSegmentDownloading("peer-closed");
		return true;
	}
	/** Resolves with the bytes sent: all of `data` when the upload completed, 0 otherwise. */
	async uploadSegmentData(segment, requestId, data) {
		if (this.#isDestroyed) return 0;
		if (requestId !== this.#latestRequestedUploadRequestId) {
			this.#logger(`discarding obsolete upload request ${requestId} for segment ${segment.externalId}`);
			return 0;
		}
		const { externalId } = segment;
		this.#logger(`send segment ${segment.externalId} to ${this.id} (byteLength: ${data.byteLength})`);
		const command = {
			c: PeerCommandType.SegmentData,
			i: externalId,
			r: requestId,
			s: data.byteLength
		};
		if (!this.#sendCommand(command)) return 0;
		try {
			await this.#peerProtocol.splitSegmentDataToChunksAndUploadAsync(data, requestId);
			if (this.isDestroyed || requestId !== this.#latestRequestedUploadRequestId) return 0;
			this.#sendSegmentDataSendingCompletedCommand(segment, requestId);
			this.#logger(`segment ${externalId} has been sent to ${this.id}`);
			return data.byteLength;
		} catch (error) {
			this.#logger(`cancel segment uploading ${externalId}: %O`, error);
			return 0;
		}
	}
	/**
	* @param clearBytes - Whether the bytes held go with this peer: they do
	* unless none of them came from it, as when its first message is wrong.
	*/
	#destroyOnPeerError(type, message, clearBytes = true) {
		if (clearBytes) this.#downloadingContext?.request.clearLoadedBytes();
		const error = new PeerError(type, message);
		this.#cancelSegmentDownloading("peer-closed", error);
		this.destroy(false, error);
	}
	#cancelSegmentDownloading(type, cause) {
		if (!this.#downloadingContext) return;
		const { request, controls } = this.#downloadingContext;
		const { segment } = request;
		this.#logger(`cancel segment request ${segment.externalId} (${type})`);
		const error = new RequestError(type, void 0, cause);
		controls.failWithError(error);
		this.#stopBandwidthDownload();
		if (type !== "peer-segment-absent" && type !== "p2p-segment-size-conflict") {
			this.#bandwidthCalculator.clear();
			this.#cachedDownloadBandwidth.timestamp = 0;
			this.#logger(`cleared bandwidth history due to ${error.type}`);
		}
		this.#downloadingContext = void 0;
	}
	sendSegmentsAnnouncementCommand(loadedSegmentsIds, httpLoadingSegmentsIds) {
		const command = {
			c: PeerCommandType.SegmentsAnnouncement,
			p: httpLoadingSegmentsIds,
			l: loadedSegmentsIds
		};
		this.#sendCommand(command);
	}
	sendSegmentAbsentCommand(segmentExternalId, requestId) {
		this.#sendCommand({
			c: PeerCommandType.SegmentAbsent,
			i: segmentExternalId,
			r: requestId
		});
	}
	#sendCancelSegmentRequestCommand(segment, requestId) {
		this.#sendCommand({
			c: PeerCommandType.CancelSegmentRequest,
			i: segment.externalId,
			r: requestId
		});
	}
	#sendSegmentDataSendingCompletedCommand(segment, requestId) {
		this.#sendCommand({
			c: PeerCommandType.SegmentDataSendingCompleted,
			r: requestId,
			i: segment.externalId
		});
	}
	destroy(isConnectionClosed = false, error) {
		if (this.#isDestroyed) return;
		this.#isDestroyed = true;
		this.#cancelSegmentDownloading("peer-closed", error);
		this.#peerProtocol.destroy();
		if (!isConnectionClosed) this.#closeConnection(error);
		this.#logger(`peer closed ${this.id}`);
	}
	#sendCommand(command) {
		if (this.#isDestroyed) return false;
		try {
			this.#peerProtocol.sendCommand(command);
			return true;
		} catch (error) {
			this.#logger("error sending command %d: %O", command.c, error);
			return false;
		}
	}
};
// src/utils/event-target.ts
/**
* A listener that throws is swallowed below, so its failure leaves no trace in
* the state it was meant to build — a peer the manager holds but no loader
* ever wrapped, for one. The throw itself is logged here. Enable with
* localStorage.debug = "p2pml-core:listener-error".
*/
var listenerErrorLogger = (0, import_browser.default)("p2pml-core:listener-error");
var EventTarget = class {
	events = /* @__PURE__ */ new Map();
	dispatchEvent(eventName, a1, a2, a3, a4, a5) {
		const listeners = this.events.get(eventName);
		if (!listeners) return;
		for (const listener of listeners) try {
			listener(a1, a2, a3, a4, a5);
		} catch (error) {
			listenerErrorLogger("a listener of %s threw: %O", String(eventName), error);
		}
	}
	getEventDispatcher(eventName) {
		return (a1, a2, a3, a4, a5) => {
			const listeners = this.events.get(eventName);
			if (!listeners) return;
			for (const listener of listeners) try {
				listener(a1, a2, a3, a4, a5);
			} catch {}
		};
	}
	addEventListener(eventName, listener) {
		const listeners = this.events.get(eventName);
		if (!listeners) this.events.set(eventName, [listener]);
		else this.events.set(eventName, [...listeners, listener]);
	}
	removeEventListener(eventName, listener) {
		const listeners = this.events.get(eventName);
		if (!listeners) return;
		const index = listeners.indexOf(listener);
		if (index === -1) return;
		if (listeners.length === 1) {
			this.events.delete(eventName);
			return;
		}
		const newListeners = listeners.slice();
		newListeners.splice(index, 1);
		this.events.set(eventName, newListeners);
	}
	clear() {
		this.events.clear();
	}
};
// src/webtorrent/webtorrent-client/index.ts
function throwIfAborted(signal) {
	if (signal.aborted) throw new Error("Handshake abandoned");
}
var WEBTORRENT_DEFAULT_OFFER_TIMEOUT = 5e4;
var WEBTORRENT_DEFAULT_CONNECTION_TIMEOUT = 15e3;
var WEBTORRENT_DEFAULT_OFFERS_COUNT = 5;
/**
* How long the first announce, which carries no offers, waits for a reply that
* counts the swarm before the full number of offers goes out anyway.
*/
var FIRST_COUNT_WAIT_MS = 2e3;
var WEBTORRENT_DEFAULT_ICE_GATHERING_TIMEOUT = 5e3;
/**
* Added to the answerer's wait for the data channel. The answerer starts to
* wait when it sends its answer, and the tracker must then deliver that answer
* to the offerer. The offerer starts to wait when the answer arrives. Without
* this allowance, a slow tracker makes the answerer give up first, while the
* connection is still forming.
*/
var ANSWER_RELAY_ALLOWANCE_MS = 5e3;
var NOTHING_TRANSFERRED = {
	uploaded: 0,
	downloaded: 0
};
function generateOfferId() {
	let id = "";
	const chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
	for (let i = 0; i < 20; i++) id += chars.charAt(Math.floor(Math.random() * 62));
	return id;
}
var VALID_SDP_TYPES = /* @__PURE__ */ new Set([
	"offer",
	"answer",
	"pranswer",
	"rollback"
]);
/**
* A swarm count from a tracker reply. A negative or fractional value is a
* tracker fault, and could make a peer with others look alone.
*/
function isPeerCount(value) {
	return typeof value === "number" && Number.isInteger(value) && value >= 0;
}
function isSessionDescriptionInit(value) {
	if (typeof value !== "object" || value === null) return false;
	const obj = value;
	return typeof obj.type === "string" && VALID_SDP_TYPES.has(obj.type) && typeof obj.sdp === "string";
}
var WebTorrentClient = class WebTorrentClient {
	static #DEFAULT_ANNOUNCE_INTERVAL_SECONDS = 120;
	static #MIN_ANNOUNCE_INTERVAL_SECONDS = 20;
	#config;
	#wsClient;
	#eventTarget = new EventTarget();
	#pendingOffers = /* @__PURE__ */ new Map();
	#negotiatingConnections = /* @__PURE__ */ new Set();
	#destroyAbortController = new SafeAbortController();
	#announceTimeoutId = null;
	#announceIntervalSeconds = null;
	#scheduleAnnounceRunId = 0;
	/**
	* Kept across connections on purpose: the id belongs to the tracker, not to
	* one socket, and a client sends the last one until the tracker sends a new
	* one.
	*/
	#trackerId = null;
	/** The tracker connection, from "connected" to "disconnected". */
	#connection = null;
	#started = false;
	/**
	* Signaling is where a peer that dropped either finds its way back into the
	* swarm or silently fails to: an announce that carried no offers, an offer
	* the manager refused, an answer for an offer that had already expired. None
	* of it shows anywhere else, so each step logs. Enable with
	* localStorage.debug = "p2pml-core:tracker".
	*/
	#logger = (0, import_browser.default)("p2pml-core:tracker");
	/** The swarm and peer this client speaks for, short enough to read. */
	get #who() {
		return `${this.#config.infoHash.slice(0, 8)}/${this.#config.peerId.slice(-6)}`;
	}
	#isDestroyed() {
		return this.#destroyAbortController.signal.aborted;
	}
	#throwIfDestroyed() {
		if (this.#destroyAbortController.signal.aborted) throw new Error("Client destroyed");
	}
	constructor(config) {
		this.#config = {
			infoHash: config.infoHash,
			peerId: config.peerId,
			rtcConfig: config.rtcConfig,
			channelConfig: config.channelConfig,
			offerTimeout: config.offerTimeout ?? (() => WEBTORRENT_DEFAULT_OFFER_TIMEOUT),
			offersCount: config.offersCount ?? (() => WEBTORRENT_DEFAULT_OFFERS_COUNT),
			iceGatheringTimeout: config.iceGatheringTimeout ?? (() => WEBTORRENT_DEFAULT_ICE_GATHERING_TIMEOUT),
			connectionTimeout: config.connectionTimeout ?? (() => WEBTORRENT_DEFAULT_CONNECTION_TIMEOUT),
			claimPeer: config.claimPeer ?? (() => true),
			shouldGenerateOffers: config.shouldGenerateOffers ?? (() => true),
			transferredBytes: config.transferredBytes ?? (() => NOTHING_TRANSFERRED)
		};
		this.#wsClient = config.wsClient;
	}
	addEventListener(eventName, listener) {
		this.#eventTarget.addEventListener(eventName, listener);
	}
	removeEventListener(eventName, listener) {
		this.#eventTarget.removeEventListener(eventName, listener);
	}
	#diagnosticsToken;
	start() {
		if (this.#isDestroyed() || this.#started) return;
		this.#started = true;
		this.#diagnosticsToken = void 0;
		this.#wsClient.addEventListener("connected", this.#onWsConnected);
		this.#wsClient.addEventListener("disconnected", this.#onWsDisconnected);
		this.#wsClient.addEventListener("message", this.#onWsMessage);
		if (this.#wsClient.state === "connected") this.#onWsConnected();
	}
	destroy() {
		if (this.#isDestroyed()) return;
		if (this.#diagnosticsToken);
		this.#destroyAbortController.abort();
		this.#clearAnnounceTimeout();
		this.#endConnection();
		this.#sendStopped();
		this.#cleanupPendingOffers();
		this.#cleanupNegotiatingConnections();
		if (this.#started) {
			this.#wsClient.removeEventListener("connected", this.#onWsConnected);
			this.#wsClient.removeEventListener("disconnected", this.#onWsDisconnected);
			this.#wsClient.removeEventListener("message", this.#onWsMessage);
		}
		this.#eventTarget.clear();
	}
	#onWsConnected = () => {
		this.#logger(`${this.#who} tracker socket connected`);
		this.#scheduleAnnounce(WebTorrentClient.#DEFAULT_ANNOUNCE_INTERVAL_SECONDS);
		this.#endConnection();
		const connection = {
			swarmSize: null,
			firstCountTimeoutId: null,
			aloneByFirstCount: false,
			activeAnnounce: null
		};
		connection.firstCountTimeoutId = setTimeout(() => {
			if (this.#isDestroyed());
			if (connection === this.#connection) this.#sendFirstOffers();
		}, FIRST_COUNT_WAIT_MS);
		this.#connection = connection;
		this.#sendStarted();
	};
	/**
	* Sends the offers of a new connection, once the swarm is counted or the
	* wait for a count is over (`swarmSize` still null), unless the peer is
	* alone or at its peer limit. `#announce` sizes them from `swarmSize`.
	*/
	#sendFirstOffers() {
		this.#clearFirstCountTimeout();
		const connection = this.#connection;
		if (this.#isDestroyed() || !connection) return;
		if (this.#wsClient.state !== "connected") return;
		if (!this.#config.shouldGenerateOffers()) {
			this.#logger(`${this.#who} at the peer limit; no offers`);
			return;
		}
		const counted = connection.swarmSize;
		if (counted !== null && counted <= 1) {
			this.#logger(`${this.#who} alone in the swarm; no offers`);
			connection.aloneByFirstCount = true;
			return;
		}
		if (counted === null) this.#logger(`${this.#who} no swarm count from the tracker; offering in full`);
		this.#announceOrReport();
	}
	#announceOrReport() {
		this.#announce().catch((err) => {
			this.#reportAnnounceFailure("Announce failed", err);
		});
	}
	#reportAnnounceFailure(failure, err) {
		if (this.#isDestroyed()) return;
		this.#eventTarget.dispatchEvent("error", new TrackerError("announce-failed", `${failure}: ${err instanceof Error ? err.message : String(err)}`, err));
	}
	#clearFirstCountTimeout() {
		const connection = this.#connection;
		if (connection?.firstCountTimeoutId == null) return;
		clearTimeout(connection.firstCountTimeoutId);
		connection.firstCountTimeoutId = null;
	}
	/**
	* Forgets the connection. A new socket may reach a tracker that no longer
	* counts this peer, so it starts from nothing. An announce still gathering
	* its offers sees that its connection is gone and drops them: on the next
	* socket they would go out before its count, with offers sized for the old
	* one, and the next socket's announces would join it.
	*/
	#endConnection() {
		this.#clearFirstCountTimeout();
		this.#connection = null;
	}
	#onWsDisconnected = () => {
		this.#logger(`${this.#who} tracker socket lost; announces stop until it is back`);
		this.#clearAnnounceTimeout();
		this.#announceIntervalSeconds = null;
		this.#endConnection();
	};
	#onWsMessage = (data) => {
		if (this.#isDestroyed()) return;
		let msg;
		try {
			const text = typeof data === "string" ? data : new TextDecoder().decode(data);
			msg = JSON.parse(text);
		} catch (err) {
			this.#eventTarget.dispatchEvent("error", new TrackerError("parse-error", `Failed to parse tracker message: ${err instanceof Error ? err.message : String(err)}`, err));
			return;
		}
		if (typeof msg !== "object" || msg === null || Array.isArray(msg)) return;
		const dataObject = msg;
		const infoHash = dataObject.info_hash;
		if (typeof infoHash === "string" && infoHash !== this.#config.infoHash) return;
		const warningMessage = dataObject["warning message"];
		if (typeof warningMessage === "string") this.#eventTarget.dispatchEvent("warning", new TrackerWarning("tracker-response", warningMessage));
		const failureReason = dataObject["failure reason"];
		if (typeof failureReason === "string") {
			this.#eventTarget.dispatchEvent("error", new TrackerError("tracker-response", failureReason));
			if (infoHash === this.#config.infoHash && this.#connection?.firstCountTimeoutId != null) {
				this.#clearFirstCountTimeout();
				this.#logger(`${this.#who} the tracker refused the announce (${failureReason}); no offers`);
			}
			return;
		}
		const { interval } = dataObject;
		if (typeof interval === "number" && interval > 0) {
			const safeInterval = Math.max(WebTorrentClient.#MIN_ANNOUNCE_INTERVAL_SECONDS, interval);
			if (this.#announceIntervalSeconds !== safeInterval) {
				this.#logger(`${this.#who} tracker asks for an announce every ${safeInterval}s; nothing re-announces sooner, so a lost peer waits up to that long`);
				this.#scheduleAnnounce(safeInterval);
			}
		}
		const trackerId = dataObject["tracker id"];
		if (typeof trackerId === "string") this.#trackerId = trackerId;
		const connection = this.#connection;
		if (infoHash === this.#config.infoHash && connection) {
			const { complete, incomplete } = dataObject;
			if (isPeerCount(complete) && isPeerCount(incomplete)) {
				connection.swarmSize = complete + incomplete;
				if (connection.firstCountTimeoutId !== null) this.#sendFirstOffers();
				else if (connection.aloneByFirstCount && connection.swarmSize > 1) {
					connection.aloneByFirstCount = false;
					if (this.#config.shouldGenerateOffers()) {
						this.#logger(`${this.#who} a later count finds other peers; offering after all`);
						this.#announceOrReport();
					} else this.#logger(`${this.#who} a later count finds other peers; no offers at the peer limit`);
				}
			} else if (connection.firstCountTimeoutId !== null && dataObject.action === "announce" && dataObject.offer === void 0 && dataObject.answer === void 0) this.#sendFirstOffers();
		}
		const peerId = dataObject.peer_id;
		if (typeof peerId === "string" && peerId === this.#config.peerId) return;
		const offerId = dataObject.offer_id;
		if (typeof peerId !== "string" || typeof offerId !== "string") return;
		if (isSessionDescriptionInit(dataObject.offer)) this.#handleIncomingOffer({
			sdp: dataObject.offer,
			peerId,
			offerId
		}).catch((err) => {
			if (this.#isDestroyed()) return;
			this.#eventTarget.dispatchEvent("error", new TrackerError("signaling-failed", `Failed to handle offer: ${err instanceof Error ? err.message : String(err)}`, err));
		});
		else if (isSessionDescriptionInit(dataObject.answer)) this.#handleIncomingAnswer({
			sdp: dataObject.answer,
			peerId,
			offerId
		}).catch((err) => {
			if (this.#isDestroyed()) return;
			this.#eventTarget.dispatchEvent("error", new TrackerError("signaling-failed", `Failed to handle answer: ${err instanceof Error ? err.message : String(err)}`, err));
		});
	};
	#scheduleAnnounce(intervalSeconds) {
		this.#clearAnnounceTimeout();
		this.#announceIntervalSeconds = intervalSeconds;
		const runId = ++this.#scheduleAnnounceRunId;
		const run = async () => {
			if (this.#isDestroyed());
			try {
				await this.#announce();
			} catch (err) {
				this.#reportAnnounceFailure("Announce failed", err);
			}
			if (!this.#isDestroyed() && this.#announceIntervalSeconds !== null && this.#scheduleAnnounceRunId === runId) this.#announceTimeoutId = setTimeout(run, this.#announceIntervalSeconds * 1e3);
		};
		this.#announceTimeoutId = setTimeout(run, intervalSeconds * 1e3);
	}
	#clearAnnounceTimeout() {
		if (this.#announceTimeoutId !== null) {
			clearTimeout(this.#announceTimeoutId);
			this.#announceTimeoutId = null;
		}
	}
	async #announce() {
		const connection = this.#connection;
		if (this.#isDestroyed() || !connection || this.#wsClient.state !== "connected") return;
		connection.aloneByFirstCount = false;
		if (connection.activeAnnounce) return connection.activeAnnounce;
		const promise = (async () => {
			const shouldGenerateOffers = this.#config.shouldGenerateOffers();
			const configuredCount = shouldGenerateOffers ? this.#config.offersCount() : 0;
			const { swarmSize } = connection;
			const offersCount = swarmSize === null ? configuredCount : Math.min(configuredCount, Math.max(swarmSize - 1, 1));
			if (!shouldGenerateOffers) this.#logger(`${this.#who} announce with no offers: the peer limit is reached, so this peer can only accept`);
			const results = await Promise.all(Array.from({ length: offersCount }, () => this.#createOffer()));
			const socketLost = connection !== this.#connection;
			if (this.#isDestroyed() || socketLost || this.#wsClient.state !== "connected") {
				for (const result of results) if (result) this.#cleanupPendingOffer(result.offer_id);
				if (socketLost && !this.#isDestroyed()) this.#logger(`${this.#who} announce dropped: the socket was lost while it gathered ${offersCount} offers`);
				return;
			}
			const offers = [];
			for (const result of results) if (result) offers.push(result);
			const payload = this.#buildAnnouncePayload({
				numwant: offers.length,
				offers
			});
			this.#logger(`${this.#who} announce with ${offers.length} of ${offersCount} offers`);
			try {
				this.#wsClient.send(JSON.stringify(payload));
			} catch (err) {
				for (const offer of offers) this.#cleanupPendingOffer(offer.offer_id);
				throw err;
			}
			if (offersCount < configuredCount);
		})();
		connection.activeAnnounce = promise;
		try {
			await promise;
		} finally {
			if (connection.activeAnnounce === promise) connection.activeAnnounce = null;
		}
	}
	async #createOffer() {
		if (this.#isDestroyed()) return void 0;
		let pc;
		try {
			pc = new PeerConnection(this.#config.rtcConfig?.());
			this.#negotiatingConnections.add(pc);
			const channel = pc.createDataChannel("webtorrent", this.#config.channelConfig);
			const offer = await safeCreateOffer(pc);
			this.#throwIfDestroyed();
			await safeSetLocalDescription(pc, offer);
			this.#throwIfDestroyed();
			await this.#waitForIceGathering(pc);
			this.#throwIfDestroyed();
			const sdp = pc.localDescription;
			if (!sdp?.sdp) {
				pc.close();
				return;
			}
			const offerId = generateOfferId();
			this.#pendingOffers.set(offerId, {
				connection: pc,
				channel,
				timeoutId: setTimeout(() => {
					this.#cleanupPendingOffer(offerId);
				}, this.#config.offerTimeout())
			});
			return {
				offer: {
					type: sdp.type,
					sdp: sdp.sdp
				},
				offer_id: offerId
			};
		} catch (err) {
			pc?.close();
			if (!this.#isDestroyed()) this.#eventTarget.dispatchEvent("warning", new TrackerWarning("offer-failed", `Failed to create offer: ${err instanceof Error ? err.message : String(err)}`, err));
		} finally {
			if (pc) this.#negotiatingConnections.delete(pc);
		}
	}
	/**
	* The first announce of a connection. It carries no offers: the count in
	* its reply sizes the next one (#sendFirstOffers).
	*/
	#sendStarted() {
		if (this.#isDestroyed() || this.#wsClient.state !== "connected") return;
		const payload = this.#buildAnnouncePayload({
			numwant: 0,
			offers: [],
			event: "started"
		});
		this.#logger(`${this.#who} announce "started" with no offers`);
		try {
			this.#wsClient.send(JSON.stringify(payload));
		} catch (err) {
			this.#reportAnnounceFailure("Initial announce failed", err);
		}
	}
	#sendStopped() {
		if (this.#wsClient.state !== "connected") return;
		const payload = this.#buildAnnouncePayload({
			numwant: 0,
			offers: [],
			event: "stopped"
		});
		try {
			this.#wsClient.send(JSON.stringify(payload));
		} catch {}
	}
	#buildAnnouncePayload({ numwant, offers, event }) {
		const { uploaded, downloaded } = this.#config.transferredBytes();
		const payload = {
			action: "announce",
			info_hash: this.#config.infoHash,
			peer_id: this.#config.peerId,
			numwant,
			uploaded,
			downloaded,
			offers
		};
		if (event) payload.event = event;
		if (this.#trackerId) payload.trackerid = this.#trackerId;
		return payload;
	}
	async #handleIncomingOffer({ sdp: offerSdp, peerId: remotePeerId, offerId: remoteOfferId }) {
		if (this.#isDestroyed()) return;
		if (this.#connection) this.#connection.aloneByFirstCount = false;
		const { handshake, signal, end } = this.#startHandshake("answerer");
		if (!this.#config.claimPeer(remotePeerId, handshake)) {
			end();
			this.#logger(`${this.#who} refused an offer from ${remotePeerId.slice(-6)}: the manager already holds that peer id`);
			return;
		}
		this.#logger(`${this.#who} answering an offer from ${remotePeerId.slice(-6)}`);
		let pc;
		try {
			pc = new PeerConnection(this.#config.rtcConfig?.());
			this.#negotiatingConnections.add(pc);
			await safeSetRemoteDescription(pc, new SessionDescription(offerSdp));
			throwIfAborted(signal);
			const answer = await safeCreateAnswer(pc);
			throwIfAborted(signal);
			await safeSetLocalDescription(pc, answer);
			throwIfAborted(signal);
			await this.#waitForIceGathering(pc, signal);
			throwIfAborted(signal);
			const sdp = pc.localDescription;
			if (!sdp) throw new Error("Failed to get local description after ICE gathering");
			const payload = {
				action: "announce",
				info_hash: this.#config.infoHash,
				peer_id: this.#config.peerId,
				to_peer_id: remotePeerId,
				offer_id: remoteOfferId,
				answer: {
					type: sdp.type,
					sdp: sdp.sdp
				}
			};
			this.#wsClient.send(JSON.stringify(payload));
			const channel = await this.#waitForConnection(pc, void 0, signal, this.#config.connectionTimeout() + ANSWER_RELAY_ALLOWANCE_MS);
			throwIfAborted(signal);
			this.#logger(`${this.#who} connected to ${remotePeerId.slice(-6)}`);
			this.#eventTarget.dispatchEvent("peerConnected", {
				peerId: remotePeerId,
				connection: pc,
				channel,
				handshake
			});
		} catch (err) {
			pc?.close();
			this.#onHandshakeFailed(remotePeerId, handshake, signal, err);
		} finally {
			end();
			if (pc) this.#negotiatingConnections.delete(pc);
		}
	}
	async #handleIncomingAnswer({ sdp: answerSdp, peerId: remotePeerId, offerId: ourOfferId }) {
		if (this.#isDestroyed()) return;
		const pending = this.#pendingOffers.get(ourOfferId);
		if (!pending) {
			this.#logger(`${this.#who} dropped an answer from ${remotePeerId.slice(-6)}: offer ${ourOfferId.slice(-6)} had already expired or was never ours`);
			return;
		}
		this.#pendingOffers.delete(ourOfferId);
		clearTimeout(pending.timeoutId);
		const { handshake, signal, end } = this.#startHandshake("offerer");
		if (!this.#config.claimPeer(remotePeerId, handshake)) {
			end();
			this.#logger(`${this.#who} refused an answer from ${remotePeerId.slice(-6)}: the manager already holds that peer id`);
			pending.connection.close();
			return;
		}
		this.#negotiatingConnections.add(pending.connection);
		try {
			await safeSetRemoteDescription(pending.connection, new SessionDescription(answerSdp));
			throwIfAborted(signal);
			const channel = await this.#waitForConnection(pending.connection, pending.channel, signal, this.#config.connectionTimeout());
			throwIfAborted(signal);
			this.#logger(`${this.#who} connected to ${remotePeerId.slice(-6)}`);
			this.#eventTarget.dispatchEvent("peerConnected", {
				peerId: remotePeerId,
				connection: pending.connection,
				channel,
				handshake
			});
		} catch (err) {
			pending.connection.close();
			this.#onHandshakeFailed(remotePeerId, handshake, signal, err);
		} finally {
			end();
			this.#negotiatingConnections.delete(pending.connection);
		}
	}
	/**
	* A handshake with a remote peer, as `claimPeer` is told of it, and the
	* signal that ends it: when its claimant cancels it, or when this client is
	* destroyed. `end` detaches it from the client once it is over.
	*/
	#startHandshake(role) {
		const controller = new SafeAbortController();
		const destroySignal = this.#destroyAbortController.signal;
		const abort = () => controller.abort();
		if (destroySignal.aborted) abort();
		else destroySignal.addEventListener("abort", abort);
		return {
			handshake: {
				role,
				cancel: abort
			},
			signal: controller.signal,
			end: () => destroySignal.removeEventListener("abort", abort)
		};
	}
	#onHandshakeFailed(remotePeerId, handshake, signal, err) {
		const message = err instanceof Error ? err.message : String(err);
		this.#logger(signal.aborted && !this.#isDestroyed() ? `${this.#who} gave up the handshake with ${remotePeerId.slice(-6)} as ${handshake.role}: the manager kept another` : `${this.#who} failed to connect to ${remotePeerId.slice(-6)}: ${message}`);
		this.#eventTarget.dispatchEvent("peerConnectFailed", {
			peerId: remotePeerId,
			error: new PeerConnectError("connection-failed", message, err),
			handshake
		});
	}
	#waitForIceGathering(pc, signal = this.#destroyAbortController.signal) {
		return new Promise((resolve, reject) => {
			if (pc.iceGatheringState === "complete") {
				resolve();
				return;
			}
			if (pc.signalingState === "closed") {
				reject(/* @__PURE__ */ new Error("RTCPeerConnection closed"));
				return;
			}
			let timeoutId = void 0;
			const cleanup = () => {
				clearTimeout(timeoutId);
				pc.removeEventListener("icegatheringstatechange", onGatheringChange);
				pc.removeEventListener("icecandidate", onIceCandidate);
				pc.removeEventListener("signalingstatechange", onSignalingChange);
				signal.removeEventListener("abort", onAbort);
			};
			const onGatheringChange = () => {
				if (pc.iceGatheringState === "complete") {
					cleanup();
					resolve();
				}
			};
			const onIceCandidate = (event) => {
				if (event.candidate === null) {
					cleanup();
					resolve();
				}
			};
			const onSignalingChange = () => {
				if (pc.signalingState === "closed") {
					cleanup();
					reject(/* @__PURE__ */ new Error("RTCPeerConnection closed"));
				}
			};
			const onAbort = () => {
				cleanup();
				reject(/* @__PURE__ */ new Error("ICE gathering aborted"));
			};
			if (signal.aborted) {
				onAbort();
				return;
			}
			timeoutId = setTimeout(() => {
				cleanup();
				resolve();
			}, this.#config.iceGatheringTimeout());
			pc.addEventListener("icegatheringstatechange", onGatheringChange);
			pc.addEventListener("icecandidate", onIceCandidate);
			pc.addEventListener("signalingstatechange", onSignalingChange);
			signal.addEventListener("abort", onAbort);
		});
	}
	#waitForConnection(pc, channel, signal, timeoutMs) {
		const { promise, resolve, reject } = getPromiseWithResolvers();
		let timeoutId = void 0;
		let boundChannel = channel;
		const rejectIfTerminalState = () => {
			if (isTerminalConnectionState(pc.iceConnectionState)) {
				cleanup();
				reject(/* @__PURE__ */ new Error(`ICE connection ${pc.iceConnectionState}`));
				return true;
			}
			return false;
		};
		const onChannelOpen = () => {
			cleanup();
			if (boundChannel) resolve(boundChannel);
			else reject(/* @__PURE__ */ new Error("Data channel missing on open"));
		};
		const onChannelError = () => {
			cleanup();
			reject(/* @__PURE__ */ new Error("Data channel error"));
		};
		const onChannelClose = () => {
			cleanup();
			reject(/* @__PURE__ */ new Error("Data channel closed prematurely"));
		};
		const bindDataChannel = (dc) => {
			boundChannel = dc;
			if (dc.readyState === "open") onChannelOpen();
			else if (dc.readyState === "closed" || dc.readyState === "closing") onChannelClose();
			else {
				dc.addEventListener("open", onChannelOpen);
				dc.addEventListener("error", onChannelError);
				dc.addEventListener("close", onChannelClose);
				dc.addEventListener("closing", onChannelClose);
			}
		};
		const onDataChannel = (event) => {
			if (!boundChannel) bindDataChannel(event.channel);
		};
		const onAbort = () => {
			cleanup();
			reject(/* @__PURE__ */ new Error("Connection aborted"));
		};
		const cleanup = () => {
			clearTimeout(timeoutId);
			pc.removeEventListener("iceconnectionstatechange", rejectIfTerminalState);
			pc.removeEventListener("datachannel", onDataChannel);
			if (boundChannel) {
				boundChannel.removeEventListener("open", onChannelOpen);
				boundChannel.removeEventListener("error", onChannelError);
				boundChannel.removeEventListener("close", onChannelClose);
				boundChannel.removeEventListener("closing", onChannelClose);
			}
			signal.removeEventListener("abort", onAbort);
		};
		if (signal.aborted) {
			onAbort();
			return promise;
		}
		if (rejectIfTerminalState()) return promise;
		timeoutId = setTimeout(() => {
			cleanup();
			reject(/* @__PURE__ */ new Error("Data channel open timeout"));
		}, timeoutMs);
		pc.addEventListener("iceconnectionstatechange", rejectIfTerminalState);
		signal.addEventListener("abort", onAbort);
		if (boundChannel) bindDataChannel(boundChannel);
		else pc.addEventListener("datachannel", onDataChannel);
		return promise;
	}
	#cleanupPendingOffer(offerId, pending) {
		const entry = pending ?? this.#pendingOffers.get(offerId);
		if (entry) {
			clearTimeout(entry.timeoutId);
			entry.connection.close();
			this.#pendingOffers.delete(offerId);
		}
	}
	#cleanupPendingOffers() {
		for (const [offerId, pending] of this.#pendingOffers) this.#cleanupPendingOffer(offerId, pending);
	}
	#cleanupNegotiatingConnections() {
		for (const pc of this.#negotiatingConnections) pc.close();
		this.#negotiatingConnections.clear();
	}
};
// src/webtorrent/webtorrent-manager/index.ts
var WEBTORRENT_DEFAULT_MAX_PEERS = 50;
var WEBTORRENT_DEFAULT_MAX_PEERS_MULTIPLIER = 1.5;
var WebTorrentManager = class {
	#config;
	#eventTarget = new EventTarget();
	/** Peers a handshake is under way with, by the handshake that claimed each. */
	#connectingPeers = /* @__PURE__ */ new Map();
	#connectedPeers = /* @__PURE__ */ new Map();
	/**
	* Which peer ids this manager holds, and why it turns one away. A peer id
	* kept here after its connection is gone can never be admitted again, so
	* every admission and every close is logged with the sizes behind the
	* decision. Enable with localStorage.debug = "p2pml-core:tracker".
	*/
	#logger = (0, import_browser.default)("p2pml-core:tracker");
	#held() {
		return `held ${this.#connectedPeers.size} connected, ${this.#connectingPeers.size} connecting`;
	}
	#clients = /* @__PURE__ */ new Set();
	#destroyed = false;
	#started = false;
	#claimPeer = (remotePeerId, handshake) => {
		if (this.#destroyed) return false;
		const current = this.#connectingPeers.get(remotePeerId);
		if (current && this.#settlesGlare(current, handshake, remotePeerId)) {
			this.#connectingPeers.set(remotePeerId, handshake);
			current.cancel();
			this.#logger(`glare with ${remotePeerId.slice(-6)}: took the answer to our offer and gave up answering theirs (${this.#held()})`);
			return true;
		}
		if (current || this.#connectedPeers.has(remotePeerId)) {
			this.#logger(`turned away ${remotePeerId.slice(-6)}: already %s (${this.#held()})`, current ? "connecting" : "connected");
			return false;
		}
		const hardLimit = Math.floor(this.#config.maxPeers() * Math.max(1, this.#config.maxPeersMultiplier()));
		if (this.#connectingPeers.size + this.#connectedPeers.size >= hardLimit) {
			this.#logger(`turned away ${remotePeerId.slice(-6)}: at the hard limit of ${hardLimit} (${this.#held()})`);
			return false;
		}
		this.#connectingPeers.set(remotePeerId, handshake);
		return true;
	};
	/**
	* Whether a second handshake with a peer replaces the one under way.
	*
	* Two peers that offer to each other at once — over different trackers, or
	* the same one — can each answer the other's offer, and each then holds the
	* other as answerer when the answer to its own offer arrives. Were both to
	* refuse that answer, each would wait on the handshake the other refused,
	* and neither would connect until a later announce. Both keep the handshake
	* whose offerer has the lower peer id instead: the lower peer takes the
	* answer to its offer and gives up answering, the higher refuses that
	* answer and goes on answering — the same handshake on both sides.
	*
	* Every other duplicate is turned away. A refused offer costs nothing: its
	* sender only waits on an answer that never comes, and the offer expires.
	*/
	#settlesGlare(current, next, remotePeerId) {
		return current.role === "answerer" && next.role === "offerer" && this.#config.peerId < remotePeerId;
	}
	/**
	* Must equal the P2P loader's PeersWrapped: a peer held here and not
	* wrapped there is connected and never used.
	*/
	#unprobe;
	constructor(config) {
		this.#unprobe = void 0;
		this.#config = {
			...config,
			maxPeers: config.maxPeers ?? (() => WEBTORRENT_DEFAULT_MAX_PEERS),
			maxPeersMultiplier: config.maxPeersMultiplier ?? (() => WEBTORRENT_DEFAULT_MAX_PEERS_MULTIPLIER)
		};
	}
	addEventListener(eventName, listener) {
		this.#eventTarget.addEventListener(eventName, listener);
	}
	removeEventListener(eventName, listener) {
		this.#eventTarget.removeEventListener(eventName, listener);
	}
	start() {
		if (this.#destroyed || this.#started) return;
		this.#started = true;
		try {
			for (const url of this.#config.trackerUrls) {
				const { client: wsClient, release } = this.#config.socketPool.acquire(url);
				let addedToClients = false;
				try {
					const client = new WebTorrentClient({
						infoHash: this.#config.infoHash,
						peerId: this.#config.peerId,
						wsClient,
						rtcConfig: this.#config.rtcConfig,
						channelConfig: this.#config.channelConfig,
						claimPeer: this.#claimPeer,
						offersCount: this.#config.offersCount,
						offerTimeout: this.#config.offerTimeout,
						iceGatheringTimeout: this.#config.iceGatheringTimeout,
						connectionTimeout: this.#config.connectionTimeout,
						transferredBytes: this.#config.transferredBytes,
						shouldGenerateOffers: () => this.#connectingPeers.size + this.#connectedPeers.size < this.#config.maxPeers()
					});
					const onPeerConnected = (event) => {
						if (this.#connectingPeers.get(event.peerId) !== event.handshake) {
							event.connection.close();
							return;
						}
						this.#connectingPeers.delete(event.peerId);
						this.#addConnectedPeer(event.peerId, event.connection, event.channel, url);
					};
					const onPeerConnectFailed = (event) => {
						if (this.#connectingPeers.get(event.peerId) === event.handshake) {
							this.#connectingPeers.delete(event.peerId);
							this.#eventTarget.dispatchEvent("peerConnectFailed", {
								peerId: event.peerId,
								trackerUrl: url,
								error: event.error
							});
						}
					};
					const onWarning = (warning) => {
						this.#eventTarget.dispatchEvent("warning", {
							trackerUrl: url,
							warning
						});
					};
					const onError = (error) => {
						this.#eventTarget.dispatchEvent("error", {
							trackerUrl: url,
							error
						});
					};
					client.addEventListener("peerConnected", onPeerConnected);
					client.addEventListener("peerConnectFailed", onPeerConnectFailed);
					client.addEventListener("warning", onWarning);
					client.addEventListener("error", onError);
					const cleanupListeners = () => {
						client.removeEventListener("peerConnected", onPeerConnected);
						client.removeEventListener("peerConnectFailed", onPeerConnectFailed);
						client.removeEventListener("warning", onWarning);
						client.removeEventListener("error", onError);
					};
					this.#clients.add({
						client,
						releaseSocket: release,
						cleanupListeners
					});
					addedToClients = true;
					client.start();
				} catch (error) {
					if (!addedToClients) release();
					throw error;
				}
			}
		} catch (error) {
			this.destroy();
			throw error;
		}
	}
	destroy() {
		if (this.#destroyed) return;
		this.#destroyed = true;
		this.#unprobe?.();
		for (const { client, releaseSocket, cleanupListeners } of this.#clients) {
			cleanupListeners();
			client.destroy();
			releaseSocket();
		}
		this.#clients.clear();
		this.#connectingPeers.clear();
		const connectedSnapshot = [...this.#connectedPeers.entries()];
		this.#connectedPeers.clear();
		for (const [peerId, peer] of connectedSnapshot) {
			peer.cleanup();
			try {
				peer.channel.close();
			} catch {}
			try {
				peer.connection.close();
			} catch {}
			this.#eventTarget.dispatchEvent("peerDisconnected", {
				peerId,
				trackerUrl: peer.trackerUrl,
				disconnectReason: "Manager destroyed"
			});
		}
		this.#eventTarget.clear();
	}
	#closePeer(peerId, cause) {
		if (this.#destroyed) return;
		const connected = this.#connectedPeers.get(peerId);
		if (!connected) return;
		this.#connectedPeers.delete(peerId);
		this.#logger(`released ${peerId.slice(-6)}: ${cause.error?.message ?? cause.disconnectReason} (${this.#held()})`);
		connected.cleanup();
		try {
			connected.channel.close();
		} catch {}
		try {
			connected.connection.close();
		} catch {}
		this.#eventTarget.dispatchEvent("peerDisconnected", {
			peerId,
			trackerUrl: connected.trackerUrl,
			...cause
		});
	}
	#addConnectedPeer(peerId, connection, channel, trackerUrl) {
		if (isTerminalConnectionState(connection.iceConnectionState)) {
			this.#logger(`${peerId.slice(-6)} was already ${connection.iceConnectionState} when it reached the manager`);
			try {
				connection.close();
			} catch {}
			this.#eventTarget.dispatchEvent("peerConnectFailed", {
				peerId,
				trackerUrl,
				error: new PeerConnectError("connection-failed", "Connection failed during promotion")
			});
			return;
		}
		const onDisconnect = (cause) => this.#closePeer(peerId, cause);
		const onIceConnectionStateChange = () => {
			if (isTerminalConnectionState(connection.iceConnectionState)) onDisconnect({ error: new PeerError("connection-lost", `ICE connection state became ${connection.iceConnectionState}`) });
		};
		const onChannelClose = () => onDisconnect({ disconnectReason: "Data channel closed" });
		const onChannelClosing = () => onDisconnect({ disconnectReason: "Data channel closing" });
		const onChannelError = (event) => {
			const msg = getRTCErrorMessage(event, "Data channel error");
			onDisconnect({ error: new PeerError("transport-error", `Data channel error: ${msg}`) });
		};
		let closeRef = (error) => this.#closePeer(peerId, error ? { error } : { disconnectReason: "Closed by consumer" });
		const cleanup = () => {
			closeRef = null;
			connection.removeEventListener("iceconnectionstatechange", onIceConnectionStateChange);
			channel.removeEventListener("close", onChannelClose);
			channel.removeEventListener("closing", onChannelClosing);
			channel.removeEventListener("error", onChannelError);
		};
		this.#connectedPeers.set(peerId, {
			connection,
			channel,
			trackerUrl,
			cleanup
		});
		this.#logger(`holding ${peerId.slice(-6)} (${this.#held()})`);
		connection.addEventListener("iceconnectionstatechange", onIceConnectionStateChange);
		channel.addEventListener("close", onChannelClose);
		channel.addEventListener("closing", onChannelClosing);
		channel.addEventListener("error", onChannelError);
		this.#eventTarget.dispatchEvent("peerConnected", {
			peerId,
			connection,
			channel,
			trackerUrl,
			close: (error) => closeRef?.(error)
		});
	}
};
// src/utils/stream.ts
function getSegmentFromStreamsMap(streams, segmentRuntimeId) {
	for (const stream of streams.values()) {
		const segment = stream.segments.get(segmentRuntimeId);
		if (segment) return segment;
	}
}
function getSegmentFromStreamByExternalId(stream, segmentExternalId) {
	for (const segment of stream.segments.values()) if (segment.externalId === segmentExternalId) return segment;
}
function calculateTimeWindows(timeWindowsConfig, availableMemoryInPercent) {
	const { httpDownloadTimeWindow, p2pDownloadTimeWindow } = timeWindowsConfig;
	const result = {
		httpDownloadTimeWindow,
		p2pDownloadTimeWindow
	};
	if (availableMemoryInPercent <= 5) {
		result.httpDownloadTimeWindow = 0;
		result.p2pDownloadTimeWindow = 0;
	} else if (availableMemoryInPercent <= 10) result.p2pDownloadTimeWindow = result.httpDownloadTimeWindow;
	return result;
}
function getSegmentPlaybackStatuses(segment, playback, timeWindowsConfig, currentP2PLoader, availableMemoryPercent) {
	const { httpDownloadTimeWindow, p2pDownloadTimeWindow } = calculateTimeWindows(timeWindowsConfig, availableMemoryPercent);
	return {
		isHttpDownloadable: isSegmentInTimeWindow(segment, playback, httpDownloadTimeWindow),
		isP2PDownloadable: isSegmentInTimeWindow(segment, playback, p2pDownloadTimeWindow) && currentP2PLoader.isSegmentLoadingOrLoadedBySomeone(segment)
	};
}
/**
* Whether a segment lies in a window that starts at the position — the start
* of the segment the player requested last — and reaches `timeWindowLength`
* seconds of media ahead at the playback rate. Both sides are manifest time.
* See specs/playback-contract.md, "The time windows".
*/
function isSegmentInTimeWindow(segment, playback, timeWindowLength) {
	const start = segment.startTime - playback.position;
	const end = segment.endTime - playback.position;
	return !(timeWindowLength * playback.rate < start || 0 > end);
}
// src/p2p/loader.ts
var MIN_CHURN_CLEANUP_INTERVAL_MS = 1e3;
var P2PLoader = class {
	#webtorrentManager;
	#peersMap = /* @__PURE__ */ new Map();
	#isAnnounceMicrotaskCreated = false;
	/**
	* Bytes moved in this swarm since this loader joined it, reported to the
	* trackers. Complete transfers only: a segment when it is delivered, an
	* upload when its last byte is sent.
	*/
	#downloadedBytes = 0;
	#uploadedBytes = 0;
	#webtorrentManagerLogger = (0, import_browser.default)("p2pml-core:webtorrent-manager");
	#churnLogger = (0, import_browser.default)("p2pml-core:churn-cleanup");
	#stream;
	#requests;
	#segmentStorage;
	#config;
	#webTorrentSocketPool;
	#eventTarget;
	#onSegmentAnnouncement;
	#diagnosticsToken;
	#unprobePeers;
	#churnCleanupTimeoutId;
	#onPeerConnect;
	#onPeerConnectError;
	#onPeerClose;
	#onPeerError;
	#onPeerWarning;
	#onTrackerWarning;
	#onTrackerError;
	constructor(stream, requests, segmentStorage, config, webTorrentSocketPool, eventTarget, peerId, onSegmentAnnouncement) {
		this.#stream = stream;
		this.#requests = requests;
		this.#segmentStorage = segmentStorage;
		this.#config = config;
		this.#webTorrentSocketPool = webTorrentSocketPool;
		this.#eventTarget = eventTarget;
		this.#onSegmentAnnouncement = onSegmentAnnouncement;
		this.#onPeerConnect = eventTarget.getEventDispatcher("onPeerConnect");
		this.#onPeerConnectError = eventTarget.getEventDispatcher("onPeerConnectError");
		this.#onPeerClose = eventTarget.getEventDispatcher("onPeerClose");
		this.#onPeerError = eventTarget.getEventDispatcher("onPeerError");
		this.#onPeerWarning = eventTarget.getEventDispatcher("onPeerWarning");
		this.#onTrackerWarning = eventTarget.getEventDispatcher("onTrackerWarning");
		this.#onTrackerError = eventTarget.getEventDispatcher("onTrackerError");
		this.#webtorrentManager = new WebTorrentManager({
			infoHash: this.#stream.infoHash,
			peerId,
			trackerUrls: this.#config.announceTrackers,
			rtcConfig: () => this.#config.rtcConfig,
			socketPool: this.#webTorrentSocketPool,
			maxPeers: () => this.#config.p2pMaxPeers,
			maxPeersMultiplier: () => this.#config.p2pChurnMaxPeersMultiplier,
			offersCount: () => this.#config.webRtcOffersCount,
			offerTimeout: () => this.#config.webRtcOfferTimeoutMs,
			iceGatheringTimeout: () => this.#config.webRtcIceGatheringTimeoutMs,
			connectionTimeout: () => this.#config.webRtcConnectionTimeoutMs,
			transferredBytes: () => ({
				uploaded: this.#uploadedBytes,
				downloaded: this.#downloadedBytes
			})
		});
		this.#webtorrentManager.addEventListener("peerConnected", this.#onPeerConnectedWebTorrent);
		this.#webtorrentManager.addEventListener("peerDisconnected", this.#onPeerDisconnectedWebTorrent);
		this.#webtorrentManager.addEventListener("peerConnectFailed", (event) => {
			this.#webtorrentManagerLogger(`Peer connection failed (${event.peerId}) from tracker ${event.trackerUrl}:`, event.error);
			this.#onPeerConnectError({
				peerId: event.peerId,
				infoHash: this.#stream.infoHash,
				streamType: this.#stream.type,
				trackerUrl: event.trackerUrl,
				error: event.error
			});
		});
		this.#webtorrentManager.addEventListener("warning", (event) => {
			this.#webtorrentManagerLogger(`Tracker warning (${event.trackerUrl}):`, event.warning);
			this.#onTrackerWarning({
				trackerUrl: event.trackerUrl,
				infoHash: this.#stream.infoHash,
				streamType: this.#stream.type,
				warning: event.warning
			});
		});
		this.#webtorrentManager.addEventListener("error", (event) => {
			this.#webtorrentManagerLogger(`Tracker error (${event.trackerUrl}):`, event.error);
			this.#onTrackerError({
				trackerUrl: event.trackerUrl,
				infoHash: this.#stream.infoHash,
				streamType: this.#stream.type,
				error: event.error
			});
		});
		this.#eventTarget.addEventListener(`onStorageUpdated-${this.#stream.streamSwarmId}`, this.broadcastAnnouncement);
		this.#webtorrentManager.start();
		this.#unprobePeers = void 0;
		this.#diagnosticsToken = void 0;
		this.#churnCleanupTimeoutId = setTimeout(this.#churnCleanup, Math.max(MIN_CHURN_CLEANUP_INTERVAL_MS, this.#config.p2pChurnCleanupIntervalMs));
	}
	#churnCleanup = () => {
		this.#churnCleanupTimeoutId = setTimeout(this.#churnCleanup, Math.max(MIN_CHURN_CLEANUP_INTERVAL_MS, this.#config.p2pChurnCleanupIntervalMs));
		const excessPeersCount = this.#peersMap.size - this.#config.p2pMaxPeers;
		if (excessPeersCount <= 0) return;
		const eligiblePeers = [];
		const now = performance.now();
		for (const peer of this.#peersMap.values()) {
			if (peer.downloadingSegment || peer.isUploadingSegment) continue;
			if (now - peer.connectedAt < this.#config.p2pChurnGracePeriodMs) continue;
			eligiblePeers.push(peer);
		}
		if (eligiblePeers.length === 0) return;
		eligiblePeers.sort((a, b) => {
			return a.getDownloadBandwidth() - b.getDownloadBandwidth() || a.connectedAt - b.connectedAt;
		});
		const peersToDrop = eligiblePeers.slice(0, excessPeersCount);
		this.#churnLogger(`Background churn cleanup: dropping ${peersToDrop.length} excess peers (total: ${this.#peersMap.size}, target: ${this.#config.p2pMaxPeers}, eligible: ${eligiblePeers.length})`);
		for (const peer of peersToDrop) {
			this.#churnLogger(`dropping excess peer ${peer.id} with bandwidth ${peer.getDownloadBandwidth()}`);
			peer.destroy();
		}
	};
	/**
	* Starts downloading `segment` from a peer that has all of it and sends
	* nothing else. `tag` says why the attempt was started.
	*
	* @returns Whether an attempt started. One that started can already have
	* settled — failed, as on a channel that is closing, or succeeded from
	* bytes held — which the request's status shows.
	*/
	downloadSegment(segment, tag) {
		const peersWithSegment = [];
		for (const peer of this.#peersMap.values()) if (!peer.downloadingSegment && peer.getSegmentStatus(segment) === "loaded") peersWithSegment.push(peer);
		if (peersWithSegment.length === 0) return false;
		const selectedPeer = selectPeerForDownload(peersWithSegment);
		const request = this.#requests.getOrCreateRequest(segment);
		return selectedPeer.downloadSegment(request, tag);
	}
	/**
	* Makes a peer that has all of `segment` free to send it: where every such
	* peer downloads something else, the download of one of them stops. A peer
	* downloads one segment at a time, and in a small swarm the one peer that
	* has the segment is often busy with prefetch.
	*
	* @returns Whether a download was stopped.
	*/
	freePeerFor(segment) {
		const toStop = segmentToStopFor(this.#peersMap.values(), segment);
		if (!toStop) return false;
		const request = this.#requests.get(toStop);
		if (request?.status !== "loading") return false;
		request.cancel();
		return true;
	}
	isSegmentLoadingOrLoadedBySomeone(segment) {
		for (const peer of this.#peersMap.values()) if (peer.getSegmentStatus(segment)) return true;
		return false;
	}
	isSegmentLoadedBySomeone(segment) {
		for (const peer of this.#peersMap.values()) if (peer.getSegmentStatus(segment) === "loaded") return true;
		return false;
	}
	get connectedPeerIds() {
		return this.#peersMap.keys();
	}
	get connectedPeerCount() {
		return this.#peersMap.size;
	}
	*peers() {
		for (const peer of this.#peersMap.values()) yield peer;
	}
	#getSegmentsAnnouncement() {
		const loaded = this.#segmentStorage.getStoredSegmentIds(this.#stream.swarmId, this.#stream.streamSwarmId);
		const httpLoading = [];
		for (const request of this.#requests.loadingHttpRequests()) {
			const segment = this.#stream.segments.get(request.segment.runtimeId);
			if (!segment) continue;
			httpLoading.push(segment.externalId);
		}
		return {
			loaded,
			httpLoading
		};
	}
	#onPeerConnectedWebTorrent = (event) => {
		this.#webtorrentManagerLogger(`peerConnected: peerId=${event.peerId}`);
		if (this.#peersMap.has(event.peerId)) {
			event.close();
			return;
		}
		const peer = new Peer(event.peerId, event.channel, event.close, {
			onSegmentRequested: (peer, segmentExternalId, requestId, byteFrom) => {
				this.#onSegmentRequested(peer, segmentExternalId, requestId, byteFrom).catch((error) => {
					this.#webtorrentManagerLogger(`Error in onSegmentRequested ${segmentExternalId} for peer ${peer.id}:`, error);
				});
			},
			onSegmentsAnnouncement: this.#onSegmentAnnouncement,
			onWarning: (warning) => {
				this.#onPeerWarning({
					peerId: peer.id,
					infoHash: this.#stream.infoHash,
					streamType: this.#stream.type,
					trackerUrl: event.trackerUrl,
					warning
				});
			}
		}, {
			p2pNotReceivingBytesTimeoutMs: this.#config.p2pNotReceivingBytesTimeoutMs,
			webRtcMaxMessageSize: this.#config.webRtcMaxMessageSize,
			p2pErrorRetries: this.#config.p2pErrorRetries,
			validateP2PSegment: this.#config.validateP2PSegment,
			streamType: this.#stream.type,
			infoHash: this.#stream.infoHash
		}, this.#eventTarget);
		this.#peersMap.set(event.peerId, peer);
		this.#onPeerConnect({
			peerId: event.peerId,
			infoHash: this.#stream.infoHash,
			streamType: this.#stream.type,
			trackerUrl: event.trackerUrl
		});
		if (this.#config.isP2PUploadDisabled) return;
		const { httpLoading, loaded } = this.#getSegmentsAnnouncement();
		peer.sendSegmentsAnnouncementCommand(loaded, httpLoading);
	};
	#onPeerDisconnectedWebTorrent = (event) => {
		this.#webtorrentManagerLogger("peerDisconnected: peerId=%s error=%s reason=%s", event.peerId, event.error?.message, event.disconnectReason);
		const peer = this.#peersMap.get(event.peerId);
		if (!peer) return;
		this.#peersMap.delete(event.peerId);
		peer.destroy(true, event.error);
		if (event.error) this.#onPeerError({
			peerId: event.peerId,
			infoHash: this.#stream.infoHash,
			streamType: this.#stream.type,
			trackerUrl: event.trackerUrl,
			error: event.error
		});
		this.#onPeerClose({
			peerId: peer.id,
			infoHash: this.#stream.infoHash,
			streamType: this.#stream.type,
			trackerUrl: event.trackerUrl
		});
	};
	broadcastAnnouncement = (sendEmptyAnnouncement = false) => {
		if (sendEmptyAnnouncement) {
			this.#sendSegmentsAnnouncement(sendEmptyAnnouncement);
			return;
		}
		if (this.#isAnnounceMicrotaskCreated || this.#config.isP2PUploadDisabled) return;
		this.#sendSegmentsAnnouncement();
	};
	#sendSegmentsAnnouncement = (sendEmptyAnnouncement = false) => {
		this.#isAnnounceMicrotaskCreated = true;
		queueMicrotask(() => {
			const { loaded = [], httpLoading = [] } = sendEmptyAnnouncement ? {} : this.#getSegmentsAnnouncement();
			for (const peer of this.#peersMap.values()) peer.sendSegmentsAnnouncementCommand(loaded, httpLoading);
			this.#isAnnounceMicrotaskCreated = false;
		});
	};
	#onSegmentRequested = async (peer, segmentExternalId, requestId, byteFrom) => {
		const segment = getSegmentFromStreamByExternalId(this.#stream, segmentExternalId);
		if (!segment || this.#config.isP2PUploadDisabled) {
			if (!segment);
			peer.sendSegmentAbsentCommand(segmentExternalId, requestId);
			return;
		}
		let segmentData;
		try {
			segmentData = await this.#segmentStorage.getSegmentData(this.#stream.swarmId, this.#stream.streamSwarmId, segment.externalId);
		} catch (error) {
			this.#webtorrentManagerLogger(`Storage error for segment ${segmentExternalId} requested by peer ${peer.id}:`, error);
		}
		if (!this.#peersMap.has(peer.id)) return;
		if (!segmentData || segmentData.byteLength === 0) {
			if (segmentData) this.#webtorrentManagerLogger(`refusing to upload empty segment ${segmentExternalId} to peer ${peer.id}: segment storage returned no bytes`);
			peer.sendSegmentAbsentCommand(segmentExternalId, requestId);
			return;
		}
		this.#uploadedBytes += await peer.uploadSegmentData(segment, requestId, byteFrom !== void 0 ? new Uint8Array(segmentData).subarray(byteFrom) : segmentData);
	};
	/**
	* Closes the connection to a peer whose data an HTTP download found wrong,
	* with the same error type as when its own download finds it: its bytes
	* failed validation, or HTTP contradicted the size it gave.
	*/
	closePeerWithBadData(peerId, cause) {
		this.#peersMap.get(peerId)?.destroy(false, new PeerError(cause, cause === "validation-failed" ? "Its bytes failed validation in a download HTTP finished" : "HTTP contradicted the size it gave"));
	}
	/** A segment of this swarm was delivered, over HTTP or P2P. */
	noteDownloadedBytes(bytes) {
		this.#downloadedBytes += bytes;
	}
	destroy() {
		this.#unprobePeers?.();
		clearTimeout(this.#churnCleanupTimeoutId);
		this.#churnCleanupTimeoutId = void 0;
		this.#eventTarget.removeEventListener(`onStorageUpdated-${this.#stream.streamSwarmId}`, this.broadcastAnnouncement);
		this.#webtorrentManager.destroy();
		for (const peer of this.#peersMap.values()) peer.destroy();
		this.#peersMap.clear();
	}
};
/**
* The segment whose download must stop so that a peer holding all of
* `segment` can send it: none where such a peer is free, or where no peer
* holds it; otherwise, all of them busy, the download furthest ahead, as
* `abortFurthestDownloadFor` chooses. A nearer one is likely the next segment
* the player asks for, and stopped, its request could become urgent in turn.
*/
function segmentToStopFor(peers, segment) {
	let busySegment;
	for (const peer of peers) {
		if (peer.getSegmentStatus(segment) !== "loaded") continue;
		const downloading = peer.downloadingSegment;
		if (!downloading) return void 0;
		if (!busySegment || downloading.startTime > busySegment.startTime) busySegment = downloading;
	}
	return busySegment;
}
function selectPeerForDownload(peersWithSegment) {
	if (peersWithSegment.length === 1) return peersWithSegment[0];
	let maxSpeed = 0;
	for (const peer of peersWithSegment) {
		const speed = peer.getDownloadBandwidth();
		if (speed > maxSpeed) maxSpeed = speed;
	}
	if (maxSpeed > 0) {
		const baseSpeed = Math.max(1, maxSpeed * .1);
		let unprovenPeersCount = 0;
		let provenPeersWeight = 0;
		for (const peer of peersWithSegment) if (peer.getDownloadBandwidth() <= baseSpeed) unprovenPeersCount++;
		else provenPeersWeight += peer.getDownloadBandwidth();
		let adjustedBaseSpeed = baseSpeed;
		if (unprovenPeersCount > 0 && provenPeersWeight > 0 && unprovenPeersCount * baseSpeed > provenPeersWeight) adjustedBaseSpeed = provenPeersWeight / unprovenPeersCount;
		return getWeightedRandomItem(peersWithSegment, (peer) => Math.max(peer.getDownloadBandwidth(), adjustedBaseSpeed));
	} else return getRandomItem(peersWithSegment);
}
// src/utils/logger.ts
function getStreamString(stream) {
	return stream.streamId;
}
function getSegmentString(segment) {
	const { externalId } = segment;
	return `(${getStreamString(segment.stream)} | ${externalId})`;
}
// src/p2p/loaders-container.ts
var P2PLoadersContainer = class {
	#loaders = /* @__PURE__ */ new Map();
	#currentLoaderItem;
	#logger = (0, import_browser.default)("p2pml-core:p2p-loaders-container");
	#requests;
	#segmentStorage;
	#config;
	#webTorrentSocketPool;
	#eventTarget;
	#peerId;
	#onSegmentAnnouncement;
	constructor(stream, requests, segmentStorage, config, webTorrentSocketPool, eventTarget, peerId, onSegmentAnnouncement) {
		this.#requests = requests;
		this.#segmentStorage = segmentStorage;
		this.#config = config;
		this.#webTorrentSocketPool = webTorrentSocketPool;
		this.#eventTarget = eventTarget;
		this.#peerId = peerId;
		this.#onSegmentAnnouncement = onSegmentAnnouncement;
		this.#currentLoaderItem = this.#findOrCreateLoaderForStream(stream);
		this.#logger(`set current p2p loader: ${getStreamString(stream)}`);
	}
	#createLoader(stream) {
		if (this.#loaders.has(stream.runtimeId)) throw new Error("Loader for this stream already exists");
		const loader = new P2PLoader(stream, this.#requests, this.#segmentStorage, this.#config, this.#webTorrentSocketPool, this.#eventTarget, this.#peerId, () => {
			if (this.#currentLoaderItem.loader === loader) this.#onSegmentAnnouncement();
		});
		const loggerInfo = getStreamString(stream);
		this.#logger(`created new loader: ${loggerInfo}`);
		return {
			loader,
			stream,
			loggerInfo
		};
	}
	#findOrCreateLoaderForStream(stream) {
		const loaderItem = this.#loaders.get(stream.runtimeId);
		if (loaderItem) {
			clearTimeout(loaderItem.destroyTimeoutId);
			loaderItem.destroyTimeoutId = void 0;
			return loaderItem;
		} else {
			const loader = this.#createLoader(stream);
			this.#loaders.set(stream.runtimeId, loader);
			return loader;
		}
	}
	/**
	* Makes `stream`'s loader the current one, and lets the previous one go: at
	* once when nothing of its stream is stored, after a grace period otherwise.
	*
	* The next loader is in place before the previous one is let go. Loaders
	* share tracker sockets through the pool, which closes a socket the moment
	* its last holder releases it, so letting go first would close and reopen
	* the connection — a TLS handshake per tracker, and no announce for the new
	* swarm until it completes — on every switch made before anything was
	* stored, which is a player settling on a rendition at startup. And a
	* loader that fails to build leaves the previous one current and intact,
	* rather than current and destroyed.
	*/
	changeCurrentLoader(stream) {
		const previous = this.#currentLoaderItem;
		const next = this.#findOrCreateLoaderForStream(stream);
		if (next === previous) return;
		this.#currentLoaderItem = next;
		if (!this.#segmentStorage.getStoredSegmentIds(previous.stream.swarmId, previous.stream.streamSwarmId).length) this.#destroyAndRemoveLoader(previous);
		else this.#setLoaderDestroyTimeout(previous);
		this.#logger(`change current p2p loader: ${getStreamString(stream)}`);
	}
	#setLoaderDestroyTimeout(item) {
		item.destroyTimeoutId = window.setTimeout(() => this.#destroyAndRemoveLoader(item), this.#config.p2pInactiveLoaderDestroyTimeoutMs);
	}
	#destroyAndRemoveLoader(item) {
		item.loader.destroy();
		this.#loaders.delete(item.stream.runtimeId);
		this.#logger(`destroy p2p loader: `, item.loggerInfo);
	}
	get currentLoader() {
		return this.#currentLoaderItem.loader;
	}
	/**
	* Counts a delivered segment in its own stream's swarm, which is not always
	* the current one: a request of the previous rendition can settle after a
	* switch. A segment whose loader is already gone is not counted; that swarm
	* has sent its final totals.
	*/
	noteDownloadedBytes(stream, bytes) {
		this.#loaders.get(stream.runtimeId)?.loader.noteDownloadedBytes(bytes);
	}
	/**
	* Closes the connection to a peer of `stream`'s swarm whose data an HTTP
	* download found wrong, with that cause. Nothing where the peer or the
	* loader is gone.
	*/
	closePeer(stream, peerId, cause) {
		this.#loaders.get(stream.runtimeId)?.loader.closePeerWithBadData(peerId, cause);
	}
	destroy() {
		for (const { loader, destroyTimeoutId } of this.#loaders.values()) {
			loader.destroy();
			clearTimeout(destroyTimeoutId);
		}
		this.#loaders.clear();
	}
};
// src/requests/held-bytes.ts
/**
* The bytes a request holds, in order, with who sent them, and the
* segment's total size, with who gave it.
*
* A download belongs to the peer whose bytes it holds, however many HTTP
* bytes follow them; HTTP is trusted and the source of truth. Every field
* changes only through the operations here, so that a clear, a new chunk or
* a new size leaves no field behind.
*/
var HeldBytes = class {
	rangeSize;
	chunks = [];
	joined;
	_length = 0;
	/** The peers that sent some of the bytes. HTTP bytes add none. */
	peers = /* @__PURE__ */ new Set();
	/**
	* The latest peer that sent some of the bytes. HTTP bytes do not change
	* it, on purpose: the download stays that peer's.
	*/
	latestPeer;
	_size;
	/** The peer whose message gave the size; none for HTTP or a byte range. */
	_sizePeer;
	/** @param rangeSize - The size a segment's byte range gives, if it has one. */
	constructor(rangeSize) {
		this.rangeSize = rangeSize;
		this._size = rangeSize;
	}
	get length() {
		return this._length;
	}
	/** The segment's total size, where known. */
	get size() {
		return this._size;
	}
	/** The peer that gave the size, if a peer did and HTTP has not agreed. */
	get sizePeer() {
		return this._sizePeer;
	}
	get data() {
		if (!this.joined) {
			const joined = joinChunks(this.chunks, this._length);
			this.chunks = [joined];
			this.joined = joined.buffer;
		}
		return this.joined;
	}
	/**
	* The peer the download belongs to: the one whose bytes it holds. None for
	* HTTP bytes only, and none where several peers sent bytes, which happens
	* only when nothing validates peers' bytes.
	*/
	get owner() {
		if (this.peers.size !== 1) return void 0;
		return this.peers.values().next().value;
	}
	/** Whether a peer sent some of the bytes. */
	get hasPeerBytes() {
		return this.peers.size > 0;
	}
	/** Whether `peerId` sent some of the bytes. */
	hasBytesFrom(peerId) {
		return this.peers.has(peerId);
	}
	/** Whether every byte of a segment of known size is held. */
	get isComplete() {
		return !!this._size && this._length === this._size;
	}
	/** Whether more bytes are held than the size: a state to clear. */
	get isOverflow() {
		return this._size !== void 0 && this._length > this._size;
	}
	/** Whether fewer bytes are held than the size. */
	get isShort() {
		return this._size !== void 0 && this._length < this._size;
	}
	/** Whether `byteLength` more bytes would be more than the size. */
	wouldOverflowWith(byteLength) {
		return this._size !== void 0 && this._length + byteLength > this._size;
	}
	/**
	* The source a download that holds every byte completes as: HTTP for HTTP
	* bytes only; otherwise the latest peer that sent bytes, so the download
	* is validated as that peer's.
	*/
	get completionSource() {
		return this.latestPeer === void 0 ? { downloadSource: "http" } : {
			downloadSource: "p2p",
			peerId: this.latestPeer
		};
	}
	/**
	* A peer other than `peerId` that sent some of the bytes, if any. Where
	* peers' bytes are validated, `peerId` must not go on from them: the
	* validation of the whole segment would blame it for that peer's bytes.
	*/
	otherPeerThan(peerId) {
		for (const peer of this.peers) if (peer !== peerId) return peer;
	}
	/**
	* The peer at fault when the bytes go past the end of the segment HTTP
	* has: the one that gave the size, or else the one that sent them.
	*/
	get peerForExcessBytes() {
		return this._sizePeer ?? this.owner;
	}
	/** Adds a chunk. An empty chunk adds nothing, and records no peer. */
	add(chunk, source) {
		if (chunk.byteLength === 0) return;
		this.chunks.push(chunk);
		this._length += chunk.byteLength;
		this.joined = void 0;
		if (source.downloadSource === "p2p") {
			this.peers.add(source.peerId);
			this.latestPeer = source.peerId;
		}
	}
	/**
	* Drops every byte, and a size a source gave. A byte range's size stays:
	* without it, every later HTTP attempt would fail its Content-Range check.
	*/
	clear() {
		this.chunks = [];
		this.joined = void 0;
		this._length = 0;
		this.peers.clear();
		this.latestPeer = void 0;
		this._size = this.rangeSize;
		this._sizePeer = void 0;
	}
	/** Sets the size that `source` gave; a peer's can be wrong. */
	setSize(value, source) {
		if (this._size !== void 0) throw new Error("Request total bytes value is already set");
		this._size = value;
		this._sizePeer = source.downloadSource === "p2p" ? source.peerId : void 0;
	}
	/** HTTP agreed with the size: it is HTTP's now. */
	confirmSize() {
		this._sizePeer = void 0;
	}
	/** The download completed: its size is the bytes held, which no peer gave. */
	settleSize() {
		this._size = this._length;
		this._sizePeer = void 0;
	}
};
// src/requests/request.ts
/**
* Whether an HTTP attempt failed because of a peer's bytes or size that it
* went on from, not because of the origin.
*/
function failedOnPeerData(attempt) {
	return attempt.error.type === "p2p-segment-validation-failed" || attempt.error.type === "p2p-segment-size-mismatch";
}
/**
* The size of a segment with a byte range. Without one the size is unknown
* until a response gives it.
*/
function sizeFromByteRange(segment) {
	const { byteRange } = segment;
	return byteRange ? byteRange.end - byteRange.start + 1 : void 0;
}
function mapSegmentWithStreamToSegment(segment) {
	return {
		runtimeId: segment.runtimeId,
		externalId: segment.externalId,
		url: segment.url,
		byteRange: segment.byteRange && { ...segment.byteRange },
		startTime: segment.startTime,
		endTime: segment.endTime
	};
}
var Request$1 = class {
	segment;
	requestProcessQueueCallback;
	bandwidthCalculators;
	infoHash;
	currentAttempt;
	_failedAttempts = new FailedRequestAttempts();
	/** The bytes held, with who sent them, and the size, with who gave it. */
	held;
	_status = "not-started";
	progress;
	/** The attempt under way, as the shared bandwidth calculators measure it. */
	bandwidthDownloads;
	notReceivingBytesTimeout;
	_onAbortCallback;
	notReceivingBytesTimeoutMs;
	firstByteTimeoutMs;
	_logger;
	_isHandledByProcessQueue = false;
	onSegmentError;
	onSegmentAbort;
	onSegmentStart;
	onSegmentLoaded;
	constructor(segment, requestProcessQueueCallback, bandwidthCalculators, eventTarget, infoHash) {
		this.segment = segment;
		this.requestProcessQueueCallback = requestProcessQueueCallback;
		this.bandwidthCalculators = bandwidthCalculators;
		this.infoHash = infoHash;
		this.onSegmentError = eventTarget.getEventDispatcher("onSegmentError");
		this.onSegmentAbort = eventTarget.getEventDispatcher("onSegmentAbort");
		this.onSegmentStart = eventTarget.getEventDispatcher("onSegmentStart");
		this.onSegmentLoaded = eventTarget.getEventDispatcher("onSegmentLoaded");
		this.held = new HeldBytes(sizeFromByteRange(this.segment));
		this.notReceivingBytesTimeout = new Timeout(this.abortOnTimeout);
		const { type } = this.segment.stream;
		this._logger = (0, import_browser.default)(`p2pml-core:request-${type}`);
	}
	clearLoadedBytes() {
		this.endKept("cleared");
		this.held.clear();
	}
	/** The bytes held and the size, for the rules that read them. */
	get heldBytes() {
		return this.held;
	}
	/**
	* Clears the bytes held if any of them came from a peer other than
	* `peerId`, which is about to go on with the download and validate it
	* (`HeldBytes.otherPeerThan`). Bytes from HTTP are trusted and kept.
	*/
	dropBytesFromOtherPeers(peerId) {
		const other = this.held.otherPeerThan(peerId);
		if (other === void 0) return;
		this.logger(`${this.segment.externalId}: ${this.held.length} bytes dropped, some from peer ${other}; peer ${peerId} validates the whole segment`);
		this.clearLoadedBytes();
	}
	get status() {
		return this._status;
	}
	/** The download attempt under way: open from `loading` until it settles. */
	downloadToken;
	/**
	* Stopped with bytes in hand and kept to go on from them: its bytes are
	* held outside the segment storage until it is resumed, its bytes are
	* cleared, or it is let go.
	*/
	kept = false;
	keptToken;
	/**
	* Keeps this stopped request to go on from its bytes.
	*
	* @returns Whether it was not kept before.
	*/
	keep() {
		if (this.kept) return false;
		this.kept = true;
		this.keptToken = void 0;
		return true;
	}
	/**
	* Ends what `keep` started, and says how: resumed by a new attempt, its
	* bytes cleared, let go as its segment left the queue or as more were kept
	* than there are slots, or destroyed with its loader.
	*/
	endKept(cause) {
		if (!this.kept) return;
		this.kept = false;
		this.keptToken = void 0;
		if (cause !== "destroyed");
	}
	/**
	* Whether the attempt under way completes from the bytes held: it uses no
	* link and no peer, and only waits for `validateP2PSegment`. Stopping it
	* would only start the same validation again.
	*/
	get isCompletingFromHeldBytes() {
		return this._status === "loading" && this.currentAttempt?.fromHeldBytes === true;
	}
	/** The tag of the attempt under way, if it has one. */
	get attemptTag() {
		return this._status === "loading" ? this.currentAttempt?.tag : void 0;
	}
	/** The tag of the last attempt, under way or ended, if it has one. */
	get lastAttemptTag() {
		return this.currentAttempt?.tag;
	}
	setStatus(status) {
		if (this._status === "loading" && status !== "loading" && this.downloadToken) this.downloadToken = void 0;
		this._status = status;
		this._isHandledByProcessQueue = false;
	}
	get downloadSource() {
		return this.currentAttempt?.downloadSource;
	}
	get loadedBytes() {
		return this.held.length;
	}
	get totalBytes() {
		return this.held.size;
	}
	/**
	* Seconds the attempt under way needs to finish at the speed it has had so
	* far, from its response's start. Unknown — `undefined` — for a request not
	* loading, of unknown size, with no bytes yet, or younger than a tenth of a
	* second: its first chunks arrive in a burst, and say little of its speed.
	*/
	get secondsToComplete() {
		const { progress } = this;
		if (this._status !== "loading" || !progress) return void 0;
		const total = this.held.size;
		if (total === void 0 || progress.loadedBytes === 0) return;
		const since = progress.responseTimestamp ?? progress.startTimestamp;
		const elapsed = (performance.now() - since) / 1e3;
		if (elapsed < .1) return void 0;
		return Math.max(0, total - this.held.length) / (progress.loadedBytes / elapsed);
	}
	get data() {
		return this.held.data;
	}
	get failedAttempts() {
		return this._failedAttempts;
	}
	get isHandledByProcessQueue() {
		return this._isHandledByProcessQueue;
	}
	markHandledByProcessQueue() {
		this._isHandledByProcessQueue = true;
	}
	/**
	* Sets the total size, as the attempt under way learned it: from a peer's
	* message, or from HTTP's headers. Which one is recorded, since a size a
	* peer gave can be wrong (`heldBytes.sizePeer`).
	*/
	setTotalBytes(value) {
		this.held.setSize(value, this.attemptSource());
	}
	/**
	* HTTP's answer agreed with the total size: the size is HTTP's now, and a
	* peer that gives another one later is the one at fault.
	*/
	confirmTotalBytes() {
		this.held.confirmSize();
	}
	/** The source of the attempt under way, or HTTP with none. */
	attemptSource() {
		return this.currentAttempt?.downloadSource === "p2p" ? {
			downloadSource: "p2p",
			peerId: this.currentAttempt.peerId
		} : { downloadSource: "http" };
	}
	/**
	* Checks if all bytes are already loaded and, if so, starts, validates,
	* and completes the request without making a network request.
	*
	* The attempt is the bytes' own, whichever loader calls this: HTTP's for
	* HTTP bytes only, which are trusted and not validated; otherwise the
	* owning peer's (the latest peer that sent bytes, where several did with
	* nothing to validate them), validated with `validateP2PSegment`. A failure blames
	* that peer through `onPeerBytesRejected`.
	*
	* Handles three cases:
	* - loadedBytes === totalBytes: start → validate → complete (returns true)
	* - loadedBytes > totalBytes: corrupted state → clearLoadedBytes (returns false)
	* - otherwise: no-op (returns false)
	*
	* The request is started synchronously so that processQueue sees
	* it as "loading" immediately. Validation runs as fire-and-forget.
	*
	* @returns true if the request was started and is being handled,
	* false if caller should proceed with a normal download.
	*/
	tryCompleteByLoadedBytes(tag, controls, validateP2PSegment, onPeerBytesRejected) {
		const { held } = this;
		if (held.isOverflow) {
			this.logger(`${this.segment.externalId} loaded bytes overflow: ${held.length} > ${held.size}, clearing`);
			this.clearLoadedBytes();
			return false;
		}
		if (!held.isComplete) return false;
		const source = held.completionSource;
		const requestData = {
			...source,
			tag,
			fromHeldBytes: true
		};
		const { owner } = held;
		const validate = source.downloadSource === "http" || validateP2PSegment === void 0 ? void 0 : async (...args) => {
			let isValid;
			try {
				isValid = await validateP2PSegment(...args);
			} catch {
				isValid = false;
			}
			if (!isValid && owner !== void 0) onPeerBytesRejected(owner, "validation-failed");
			return isValid;
		};
		const requestControls = this.start(requestData, controls);
		if (validate) this.validateAndComplete(requestData.downloadSource, requestControls, validate, "p2p-segment-validation-failed");
		else requestControls.completeOnSuccess();
		return true;
	}
	async validateData(validate) {
		if (!validate) return true;
		if (this._status === "loading") this.notReceivingBytesTimeout.clear();
		try {
			return await validate(this.segment.url, this.segment.byteRange, this.data);
		} catch (err) {
			this.logger(`validation threw an error: ${String(err)}`);
			return false;
		}
	}
	async validateAndComplete(downloadSource, requestControls, validate, validationErrorType) {
		const isValid = await this.validateData(validate);
		if (this._status !== "loading") return;
		if (!isValid) {
			this.logger(`${downloadSource} ${this.segment.externalId} validation failed for already-loaded bytes, clearing`);
			this.clearLoadedBytes();
			requestControls.failWithError(new RequestError(validationErrorType));
			return;
		}
		this.logger(`${downloadSource} ${this.segment.externalId} validation passed for already-loaded bytes`);
		requestControls.completeOnSuccess();
	}
	start(requestData, controls) {
		if (this._status === "succeed") throw new Error(`Request ${this.segment.externalId} has been already succeed.`);
		if (this._status === "loading") throw new Error(`Request ${this.segment.externalId} has been already started.`);
		this.endKept("resumed");
		this.setStatus("loading");
		this.currentAttempt = { ...requestData };
		this.downloadToken = void 0;
		this.progress = {
			startFromByte: this.held.length,
			loadedBytes: 0,
			startTimestamp: performance.now()
		};
		this.manageBandwidthCalculatorsState("start");
		const { notReceivingBytesTimeoutMs, firstByteTimeoutMs } = controls;
		this._onAbortCallback = controls.onAbort;
		this.notReceivingBytesTimeoutMs = notReceivingBytesTimeoutMs;
		this.firstByteTimeoutMs = firstByteTimeoutMs;
		const timeoutMs = firstByteTimeoutMs ?? notReceivingBytesTimeoutMs;
		if (timeoutMs !== void 0) this.notReceivingBytesTimeout.start(timeoutMs);
		this.logger(`${requestData.downloadSource} ${this.segment.externalId} started`);
		this.onSegmentStart({
			segment: mapSegmentWithStreamToSegment(this.segment),
			downloadSource: requestData.downloadSource,
			peerId: requestData.downloadSource === "p2p" ? requestData.peerId : void 0,
			infoHash: this.infoHash,
			streamType: this.segment.stream.type
		});
		return {
			addLoadedChunk: this.addLoadedChunk,
			startResponse: this.startResponse,
			completeOnSuccess: this.completeOnSuccess,
			failWithError: this.failWithError
		};
	}
	/**
	* The response has started: its headers arrived. From here on the wait is
	* for bytes, under `notReceivingBytesTimeoutMs`, counted from now.
	*/
	startResponse = () => {
		this.throwErrorIfNotLoadingStatus();
		if (!this.progress) return;
		this.progress.responseTimestamp = performance.now();
		if (this.notReceivingBytesTimeoutMs === void 0) this.notReceivingBytesTimeout.clear();
		else this.notReceivingBytesTimeout.restart(this.notReceivingBytesTimeoutMs);
	};
	cancel() {
		this.throwErrorIfNotLoadingStatus();
		this.setStatus("aborted");
		this.logger(`${this.currentAttempt?.downloadSource} ${this.segment.externalId} aborted`);
		this._onAbortCallback?.(new RequestError("abort"));
		this.onSegmentAbort({
			segment: mapSegmentWithStreamToSegment(this.segment),
			downloadSource: this.currentAttempt?.downloadSource,
			peerId: this.currentAttempt?.downloadSource === "p2p" ? this.currentAttempt.peerId : void 0,
			infoHash: this.infoHash,
			streamType: this.segment.stream.type
		});
		this._onAbortCallback = void 0;
		this.manageBandwidthCalculatorsState("stop");
		this.notReceivingBytesTimeout.clear();
	}
	abortOnTimeout = () => {
		this.throwErrorIfNotLoadingStatus();
		if (!this.currentAttempt || !this.progress) return;
		const { responseTimestamp, lastLoadedChunkTimestamp, startTimestamp } = this.progress;
		const limitMs = this.firstByteTimeoutMs !== void 0 && responseTimestamp === void 0 && lastLoadedChunkTimestamp === void 0 ? this.firstByteTimeoutMs : this.notReceivingBytesTimeoutMs;
		if (limitMs === void 0) return;
		const msSinceLastActive = performance.now() - (lastLoadedChunkTimestamp ?? responseTimestamp ?? startTimestamp);
		if (msSinceLastActive < limitMs) {
			this.notReceivingBytesTimeout.restart(limitMs - msSinceLastActive);
			return;
		}
		const error = new RequestError("bytes-receiving-timeout");
		this._onAbortCallback?.(error);
		this.handleFailure(error);
	};
	/**
	* @param faultPeerId - For an HTTP attempt that failed on a peer's bytes or
	* size it went on from: that peer, which `onSegmentError` names.
	*/
	failWithError = (error, faultPeerId) => {
		this.throwErrorIfNotLoadingStatus();
		if (!this.currentAttempt) return;
		this.handleFailure(error, faultPeerId);
	};
	handleFailure = (error, faultPeerId) => {
		if (!this.currentAttempt) return;
		this.setStatus("failed");
		this.logger(`${this.downloadSource} ${this.segment.externalId} failed ${error.type}`);
		this._failedAttempts.add({
			...this.currentAttempt,
			error
		});
		this.onSegmentError({
			segment: mapSegmentWithStreamToSegment(this.segment),
			error,
			downloadSource: this.currentAttempt.downloadSource,
			peerId: this.currentAttempt.downloadSource === "p2p" ? this.currentAttempt.peerId : faultPeerId,
			infoHash: this.infoHash,
			streamType: this.segment.stream.type
		});
		this.notReceivingBytesTimeout.clear();
		this.manageBandwidthCalculatorsState("stop");
		this.requestProcessQueueCallback();
	};
	completeOnSuccess = () => {
		this.throwErrorIfNotLoadingStatus();
		if (!this.currentAttempt) return;
		this.manageBandwidthCalculatorsState("stop");
		this.notReceivingBytesTimeout.clear();
		this.setStatus("succeed");
		this.held.settleSize();
		this.onSegmentLoaded({
			segment: mapSegmentWithStreamToSegment(this.segment),
			bytesLength: this.data.byteLength,
			downloadSource: this.currentAttempt.downloadSource,
			peerId: this.currentAttempt.downloadSource === "p2p" ? this.currentAttempt.peerId : void 0,
			infoHash: this.infoHash,
			streamType: this.segment.stream.type
		});
		this.logger(`${this.currentAttempt.downloadSource} ${this.segment.externalId} succeed`);
		this.requestProcessQueueCallback();
	};
	addLoadedChunk = (chunk) => {
		this.throwErrorIfNotLoadingStatus();
		if (!this.currentAttempt || !this.progress) return;
		const { byteLength } = chunk;
		const downloads = this.bandwidthDownloads;
		if (downloads) {
			const { all: allBC, http: httpBC } = this.bandwidthCalculators;
			allBC.addBytes(downloads.all, byteLength);
			if (downloads.http) httpBC.addBytes(downloads.http, byteLength);
		}
		this.held.add(chunk, this.attemptSource());
		this.progress.lastLoadedChunkTimestamp = performance.now();
		this.progress.loadedBytes += byteLength;
	};
	throwErrorIfNotLoadingStatus() {
		if (this._status !== "loading") throw new Error(`Request has been already ${this.status}.`);
	}
	logger(message) {
		this._logger.color = this.currentAttempt?.downloadSource === "http" ? "green" : "red";
		this._logger(message);
		this._logger.color = "";
	}
	manageBandwidthCalculatorsState(state) {
		const { all, http } = this.bandwidthCalculators;
		if (state === "start") {
			this.bandwidthDownloads = {
				all: all.startLoading(),
				http: this.currentAttempt?.downloadSource === "http" ? http.startLoading() : void 0
			};
			return;
		}
		const downloads = this.bandwidthDownloads;
		this.bandwidthDownloads = void 0;
		if (!downloads) return;
		all.stopLoading(downloads.all);
		if (downloads.http) http.stopLoading(downloads.http);
	}
};
/** The wait before the first HTTP retry; each further one waits twice as long. */
var HTTP_RETRY_WAIT_MS = 1e3;
/**
* How long after its last failure a request's failed attempts are cleared
* (`clearIfStale`), which gives a prefetch that spent its HTTP attempts new
* ones. This value and the cap below are stated in the `httpErrorRetries`
* doc (types.ts), specs/playback-contract.md ("Urgency") and the CHANGELOG:
* a change here changes them too.
*/
var FAILED_ATTEMPTS_CLEAR_INTERVAL = 6e4;
/**
* The longest wait: half the clear interval. A wait as long as the interval
* would end after the attempts it counts are cleared, and `httpErrorRetries`
* would never be reached; the other half leaves room for the timer that
* starts the retry.
*/
var HTTP_RETRY_MAX_WAIT_MS = FAILED_ATTEMPTS_CLEAR_INTERVAL / 2;
var FailedRequestAttempts = class {
	attempts = [];
	add(attempt) {
		this.attempts.push(attempt);
	}
	/**
	* The HTTP attempts that failed at the origin, oldest first. One that
	* failed on a peer's bytes or size it went on from is not among them: the
	* fault was the peer's, and HTTP's attempts are the request's last resort.
	* The limit of attempts and the wait between them both count these.
	*/
	originHttpFailures() {
		return this.attempts.filter((attempt) => attempt.downloadSource === "http" && !failedOnPeerData(attempt));
	}
	/** The HTTP attempts that failed at the origin. */
	get httpAttemptsCount() {
		return this.originHttpFailures().length;
	}
	/** The error of the last HTTP attempt that failed at the origin. */
	get lastHttpFailure() {
		const failures = this.originHttpFailures();
		return failures[failures.length - 1]?.error;
	}
	/**
	* When the next HTTP attempt may start: the last origin failure, plus a
	* wait of 1 s that doubles with each such failure, up to 30 s.
	* `undefined` with none.
	* An origin that just failed is often still failing; attempts spread out
	* reach it after a short outage, and leave a peer time to send the segment.
	*/
	get httpRetryAt() {
		const failures = this.originHttpFailures();
		if (failures.length === 0) return void 0;
		const wait = Math.min(HTTP_RETRY_WAIT_MS * 2 ** (failures.length - 1), HTTP_RETRY_MAX_WAIT_MS);
		return failures[failures.length - 1].error.timestamp + wait;
	}
	get p2pAttemptsCount() {
		return this.attempts.reduce((sum, attempt) => attempt.downloadSource === "p2p" ? sum + 1 : sum, 0);
	}
	/** Whether a failed attempt has the tag. */
	hasTag(tag) {
		return this.attempts.some((attempt) => attempt.tag === tag);
	}
	get lastAttempt() {
		return this.attempts[this.attempts.length - 1];
	}
	clear() {
		this.attempts = [];
	}
	/**
	* Clears the failed attempts once `FAILED_ATTEMPTS_CLEAR_INTERVAL` has
	* passed since the last one, of any kind. That is never before the last
	* origin failure that `httpRetryAt` counts from, so a capped wait always
	* ends first.
	*
	* @returns Whether it cleared them.
	*/
	clearIfStale(now) {
		const last = this.lastAttempt;
		if (!last || now - last.error.timestamp <= FAILED_ATTEMPTS_CLEAR_INTERVAL) return false;
		this.clear();
		return true;
	}
};
var Timeout = class {
	action;
	timeoutId;
	ms;
	constructor(action) {
		this.action = action;
	}
	start(ms) {
		if (this.timeoutId) throw new Error("Timeout is already started.");
		this.ms = ms;
		this.timeoutId = window.setTimeout(this.action, this.ms);
	}
	restart(ms) {
		this.clear();
		if (ms !== void 0) this.ms = ms;
		if (this.ms === void 0) return;
		this.timeoutId = window.setTimeout(this.action, this.ms);
	}
	clear() {
		clearTimeout(this.timeoutId);
		this.timeoutId = void 0;
	}
};
// src/requests/request-container.ts
var RequestsContainer = class {
	requestProcessQueueCallback;
	bandwidthCalculators;
	eventTarget;
	requests = /* @__PURE__ */ new Map();
	constructor(requestProcessQueueCallback, bandwidthCalculators, eventTarget) {
		this.requestProcessQueueCallback = requestProcessQueueCallback;
		this.bandwidthCalculators = bandwidthCalculators;
		this.eventTarget = eventTarget;
	}
	get executingHttpCount() {
		let count = 0;
		for (const request of this.requests.values()) if (isHttpDownloadUnderWay(request)) count++;
		return count;
	}
	get executingP2PCount() {
		let count = 0;
		for (const request of this.p2pRequests()) if (request.status === "loading") count++;
		return count;
	}
	get(segment) {
		return this.requests.get(segment);
	}
	getOrCreateRequest(segment) {
		let request = this.requests.get(segment);
		if (!request) {
			request = new Request$1(segment, this.requestProcessQueueCallback, this.bandwidthCalculators, this.eventTarget, segment.stream.infoHash);
			this.requests.set(segment, request);
		}
		return request;
	}
	remove(request) {
		this.requests.delete(request.segment);
	}
	items() {
		return this.requests.values();
	}
	/** The HTTP downloads under way (`isHttpDownloadUnderWay`). */
	*loadingHttpRequests() {
		for (const request of this.requests.values()) if (isHttpDownloadUnderWay(request)) yield request;
	}
	*p2pRequests() {
		for (const request of this.requests.values()) if (request.downloadSource === "p2p") yield request;
	}
	destroy() {
		for (const request of this.requests.values()) {
			request.endKept("destroyed");
			if (request.status !== "loading") continue;
			request.cancel();
		}
		this.requests.clear();
	}
};
/**
* An HTTP download under way: what slots, announcements and the yield count
* as one. A request keeps its source after its attempt ends.
*/
function isHttpDownloadUnderWay(request) {
	return request.downloadSource === "http" && request.status === "loading";
}
// src/requests/engine-request.ts
var EngineRequest = class {
	segment;
	engineCallbacks;
	_status = "pending";
	_shouldBeStartedImmediately = false;
	/**
	* Not urgent when it arrived, and not urgent since: counted once more if it
	* becomes urgent before it is served. The flag is on the request, so the
	* loader holds no reference to a request that has settled.
	*/
	waitingNotUrgent = false;
	/**
	* The request joined an HTTP download that prefetch had started before the
	* player asked. Its failure is the request's one HTTP attempt, but its
	* status is not given to the player: see `CoreRequestError.httpStatus`.
	*/
	joinedHttpDownload = false;
	/** Open until the request settles: one never settled is a player left waiting. */
	diagnosticsToken;
	constructor(segment, engineCallbacks) {
		this.segment = segment;
		this.engineCallbacks = engineCallbacks;
		this.diagnosticsToken = void 0;
	}
	get status() {
		return this._status;
	}
	get shouldBeStartedImmediately() {
		return this._shouldBeStartedImmediately;
	}
	/**
	* Hands the segment to the player as a copy — the one place bytes leave the
	* core, and therefore the one place the copy belongs.
	*
	* What the core keeps in storage is what it seeds to peers, and players
	* transfer the buffer they are given to a transmuxing worker, which detaches
	* it: `byteLength` becomes 0 and the bytes are gone. HLS.js and Video.js's
	* VHS both do it. A detached buffer in storage is uploaded to peers as an
	* empty segment and served to the player itself as one, so the stream keeps
	* playing while the swarm quietly circulates nothing.
	*
	* Copying here rather than in each adapter means no integration can get it
	* wrong, and nothing else copies: a prefetched segment the player never asks
	* for is never copied at all.
	*/
	resolve(data, bandwidth) {
		if (this._status !== "pending") return;
		this._status = "succeed";
		this.engineCallbacks.onSuccess({
			data: data.slice(0),
			bandwidth,
			streamType: this.segment.stream.type
		});
	}
	/**
	* @param cause - The HTTP failure that ends the request, whose status the
	* player retries by.
	*/
	reject(cause) {
		if (this._status !== "pending") return;
		this._status = "failed";
		this.engineCallbacks.onError(new CoreRequestError("failed", cause?.message, cause, this.joinedHttpDownload ? void 0 : cause?.httpStatus));
	}
	abort() {
		if (this._status !== "pending") return;
		this._status = "aborted";
		this.engineCallbacks.onError(new CoreRequestError("aborted"));
	}
	markAsShouldBeStartedImmediately() {
		this._shouldBeStartedImmediately = true;
	}
};
// src/utils/queue.ts
/**
* The segments a queue pass prefetches: from the segment the player requested
* last, forward, while a segment is in the HTTP or the P2P window.
*/
function* generateQueue(lastRequestedSegment, playback, playbackConfig, currentP2PLoader, availablePercentMemory) {
	const { runtimeId, stream } = lastRequestedSegment;
	const requestedSegment = stream.segments.get(runtimeId) ?? reanchor(stream, lastRequestedSegment);
	if (!requestedSegment) return;
	let started = false;
	for (const segment of stream.segments.values()) {
		if (!started) {
			if (segment !== requestedSegment) continue;
			started = true;
		}
		const statuses = getSegmentPlaybackStatuses(segment, playback, playbackConfig, currentP2PLoader, availablePercentMemory);
		if (!statuses.isHttpDownloadable && !statuses.isP2PDownloadable) break;
		yield {
			segment,
			statuses
		};
	}
}
/**
* Where to resume when a live window has rolled past the segment the player
* last asked for: the oldest segment the window still holds that is not behind
* it.
*
* The anchor ages out whenever the player loads without core for a while — a
* request the registry could not resolve went to the player's own loader (see
* specs/manifest-registry.md, "Divergence between core and the player"), or the
* player simply stopped fetching with a full buffer. Losing the anchor must not
* stop the queue: a peer that holds the window is still worth something to the
* swarm, and prefetching keeps the segments the player will want next within
* reach. Where the player actually is stays unknown until it requests again, so
* this resumes from the earliest position it can possibly have, never from the
* live edge.
*/
function reanchor(stream, lastRequestedSegment) {
	for (const segment of stream.segments.values()) if (segment.startTime >= lastRequestedSegment.startTime) return segment;
}
// src/utils/election.ts
/**
* Which peer fetches a segment over HTTP so that the others can take it over
* P2P. See specs/prefetch.md.
*
* Every peer scores itself and each connected neighbour for the segment with
* the same hash; the peer with the lowest score in its own neighbourhood is
* the owner and fetches. Two connected peers can never both be owners, a
* non-owner always has a neighbour with a lower score to take the segment
* from once that neighbour holds it, and because the segment id is part of
* the score, ownership rotates from segment to segment. The same scores rank
* the non-owners as backups, in the order they step in should the owner
* fail to deliver in time.
*/
/**
* 32-bit string hash: FNV-1a with a final avalanche, so that inputs differing
* in a few characters — peer ids share a prefix, segment ids are sequential —
* still spread evenly. Dependency-free and the same on every peer.
*/
function hash32(input) {
	let hash = 0x811c9dc5;
	for (let i = 0; i < input.length; i++) {
		hash ^= input.charCodeAt(i);
		hash = Math.imul(hash, 16777619);
	}
	hash ^= hash >>> 16;
	hash = Math.imul(hash, 0x85ebca6b);
	hash ^= hash >>> 13;
	hash = Math.imul(hash, 0xc2b2ae35);
	hash ^= hash >>> 16;
	return hash >>> 0;
}
function scoreForSegment(peerId, externalId) {
	return hash32(`${peerId}|${externalId}`);
}
/**
* How many of `peerIds` outscore `ownPeerId` for the segment, i.e. this
* peer's place in the line of fetchers: 0 is the owner, 1 the first backup,
* and so on. Ties, which a 32-bit hash makes vanishingly rare, go to the
* lexically smaller peer id so that both sides still agree.
*/
function rankForSegment(ownPeerId, peerIds, externalId) {
	const ownScore = scoreForSegment(ownPeerId, externalId);
	let rank = 0;
	for (const peerId of peerIds) {
		const score = scoreForSegment(peerId, externalId);
		if (score < ownScore || score === ownScore && peerId < ownPeerId) rank++;
	}
	return rank;
}
/**
* Time a backup allows for the owner's announcement to arrive before it
* counts the owner as absent. Covers a playlist refresh's worth of skew
* between peers seeing the segment plus the announcement's own latency.
*/
var ANNOUNCEMENT_ALLOWANCE_SECONDS = .5;
/**
* Wall-clock seconds until a request the player has made becomes urgent: until
* its buffer, in media seconds, drains to the urgency threshold at the
* playback rate. That is what the fetch-time estimate is measured in. See
* specs/playback-contract.md, "Urgency".
*
* @param rate - Greater than 0: `PlaybackTracker.rate()`, the last non-zero
* rate the player reported, or 1. A paused player is judged as if playing,
* and `PlaybackTracker` decides that, not this function.
*/
function secondsToUrgent(bufferAhead, urgentBufferThreshold, rate) {
	return (bufferAhead - urgentBufferThreshold * rate) / rate;
}
/**
* Whether a peer should fetch a segment over HTTP now.
*
* The owner always should. A backup should only for a segment its player has
* requested, and only when waiting any longer would risk the request becoming
* urgent first: it steps in once the time left until then falls to a
* multiple of the fetch time it expects. The multiple shrinks with rank — the
* first backup at twice the fetch time, the second at one and a half, and so on towards
* once — so backups act in order, each only when the one before it has not.
*/
function shouldFetchNow(params) {
	const { rank, secondsLeft, estimatedFetchSeconds } = params;
	if (rank === 0) return true;
	return secondsLeft <= estimatedFetchSeconds * (1 + 1 / rank) + ANNOUNCEMENT_ALLOWANCE_SECONDS;
}
// src/live-delay.ts
/**
* Where the player sits in a live window, and how much of the window it may
* fetch. Both follow from the window's geometry — its length and the length of
* a segment in it — and the core and every adapter size from the same rules
* here, so the player's forward buffer and the core's urgency threshold stay
* in the order the design needs: the buffer reaching further than the
* threshold, by enough for peers to hand a segment over. See
* specs/playback-contract.md, "The urgency threshold", and
* specs/player-adapters.md.
*
* The playhead goes as deep as the window allows, one segment inside the
* tail, never more than a minute behind the edge. A playhead that a pause or
* a stall carries past `maxLiveLatencyFor` is brought back to the delay.
*
* A delay alone does not leave the window ahead of the buffer free for peers
* to exchange: what the player fetches is a forward buffer ahead of the
* playhead, and a player whose buffering goal is as wide as the window fetches
* at the live edge however far behind it plays. An adapter that applies this
* delay holds that buffer to `playerBufferFor` too.
*/
var MAX_LIVE_LATENCY = 60;
var LIVE_TAIL_MARGIN_SEGMENTS = 1;
/** Segments left between the player's forward buffer and the live edge. */
var LIVE_EDGE_MARGIN_SEGMENTS = 1;
/** Least forward buffer to leave the player, whatever the window works out to. */
var MIN_BUFFER_SEGMENTS = 2;
/** How far past the live delay a player may fall before it is re-synced. */
var LIVE_RESYNC_MARGIN_SEGMENTS = 2;
/**
* The urgency threshold when none is configured: what a VOD player gets, and
* the most a live one gets — a live window narrower than twice this derives a
* lower one, so that half of what the player buffers is left to peers.
*
* @category Integration
*/
var DEFAULT_URGENT_BUFFER_THRESHOLD = 15;
/**
* Where a live source starts, before any manifest has said how wide its
* window is: deep enough that a peer has something to fetch ahead of the
* playhead, and shallow enough to sit inside any window worth sharing. The
* adapters that place a player before its first manifest hold it here.
*
* @category Integration
*/
var INITIAL_LIVE_DELAY = 25;
/**
* How far behind the live edge to place a player, given the window it has and
* the length of a segment in it: as deep as the window allows, one segment
* inside the tail, never more than a minute behind, and never less than a
* segment. Adapters that read the window from their player rather than from a
* processed manifest — HLS.js reports it on every level update — size the
* placement with this directly.
*
* @category Integration
*/
function liveDelayFromWindow(window, segment) {
	return Math.max(segment, Math.min(window - LIVE_TAIL_MARGIN_SEGMENTS * segment, MAX_LIVE_LATENCY));
}
/**
* How far ahead of the playhead a live player may fetch: up to a segment
* short of the live edge, so the fetch position stays inside the window the
* registry knows, and never less than two segments, so a player on a narrow
* window can still keep going. The segments between this and the edge are
* the ones peers fetch for each other.
*
* @category Integration
*/
function playerBufferFor(target) {
	return Math.max(MIN_BUFFER_SEGMENTS * target.segment, target.delay - LIVE_EDGE_MARGIN_SEGMENTS * target.segment);
}
/**
* How far behind the live edge a placed player may fall before it is brought
* back to its live delay: two segments past the delay. A pause or a stall
* leaves the playhead where it was while the window moves on, and the forward
* buffer ahead of it then reaches back toward the tail. At this distance the
* buffer still ends inside the window — the delay is a segment inside the
* tail and the buffer at least two segments long — so the player is re-synced
* while its next request is still for a segment the registry lists.
*
* An adapter raises the threshold to the window where the window is wider —
* a DVR window — so that a viewer who rewound into it is not pulled back.
*
* @category Integration
*/
function maxLiveLatencyFor(target) {
	return target.delay + LIVE_RESYNC_MARGIN_SEGMENTS * target.segment;
}
/**
* The buffer below which a player request is urgent: half of what the player
* buffers, so the other half is the time peers have to fill the player's
* requests before they become urgent; see specs/prefetch.md, "Room". Left
* unconfigured it is also never more than the default, and never less than a
* segment. Off live there is no geometry to derive from and the configured
* number, or the default, is the threshold.
*
* **On live a configured number is capped at half the player's buffer.** The
* player's buffer is sized from the window's geometry by every adapter, and
* nothing an integrator configures here widens it; a threshold configured past
* half that buffer would make every request urgent when it is made, so each
* peer would pull the whole stream from the origin and the election would
* never see a segment. That is the failure this rule exists to prevent, so
* past the cap the geometry wins. Up to it the number stands as given — above
* the derived threshold or below a segment alike. Whoever wants the player to
* fetch over HTTP regardless has `isP2PDisabled`.
*
* @param configured - `StreamConfig.urgentBufferThreshold`.
* @param target - The live window's placement, or `undefined` off live.
*
* @category Integration
*/
function urgentBufferThresholdFor(configured, target) {
	if (!target) return configured ?? 15;
	const room = playerBufferFor(target) / 2;
	if (configured !== void 0) return Math.min(configured, room);
	return Math.max(target.segment, Math.min(15, room));
}
/**
* The placement `count` segments spanning `span` seconds call for: the segment
* is their average length, and the window the span — or the window the
* manifest declares, where the span is not a stable measure of it.
*/
function liveDelayOf(span, count, declaredWindow) {
	if (count === 0 || !(span > 0)) return;
	const segment = span / count;
	return {
		delay: liveDelayFromWindow(declaredWindow ?? span, segment),
		segment
	};
}
/**
* The placement a live stream's segments call for, or `undefined` for a stream
* with none: the window is the span from the earliest start to the latest end,
* and the segment its average length.
*
* @param declaredWindow - The window the stream's manifest declares, where the
* span is not a stable measure of it; it is the window then. See
* `ProcessedStream.declaredWindow`.
*
* @category Integration
*/
function liveDelayForSegments(segments, declaredWindow) {
	let start = 1e400;
	let end = -1e400;
	let count = 0;
	for (const segment of segments) {
		start = Math.min(start, segment.startTime);
		end = Math.max(end, segment.endTime);
		count++;
	}
	return liveDelayOf(end - start, count, declaredWindow);
}
/**
* Which of a presentation's live streams places the player: the widest live
* main stream, and the widest live stream of any type where there is no main.
*
* On an MPD every Representation shares one window, and on HLS one media
* playlist arrives at a time. An audio-only presentation is the case the
* fallback exists for: live radio is an MPD of audio Representations, which
* the parsers type as secondary because that is what an audio track is beside
* a video one, and without it that would be the one live presentation nobody
* places.
*/
function pickLiveTarget(streams) {
	let main;
	let widest;
	for (const { type, target } of streams) {
		if (!target) continue;
		if (type === "main" && (!main || target.delay > main.delay)) main = target;
		if (!widest || target.delay > widest.delay) widest = target;
	}
	return main ?? widest;
}
/**
* The presentation delay a processed manifest calls for, or `undefined` when
* it described no live stream with segments. Decided among the streams the
* manifest listed by the rule of `pickLiveTarget`.
*
* @category Integration
*/
function liveDelayFor(manifest) {
	return pickLiveTarget(manifest.streams.map((stream) => ({
		type: stream.type,
		target: stream.isLive ? liveDelayOf(stream.end - stream.start, stream.segmentCount, stream.declaredWindow) : void 0
	})));
}
// src/playback-tracker.ts
/**
* The player's last report, and the two values the core takes from it: the
* buffer ahead of the playhead now, and the rate to size by. See
* specs/playback-contract.md.
*
* Nothing here is estimated. The buffer is the reported one, less what the
* player has consumed since the report at the rate it reported; that is all.
*/
var PlaybackTracker = class {
	now;
	reported;
	sizingRate = 1;
	constructor(now = () => performance.now()) {
		this.now = now;
	}
	/**
	* Takes a report from the integration.
	*
	* @param at - When the report was made, if before now: a loader created
	* after it starts from the report it missed.
	* @returns Whether the rate to size by changed.
	*/
	report(state, at = this.now()) {
		this.reported = {
			state,
			at
		};
		if (state.rate > 0 && state.rate !== this.sizingRate) {
			this.sizingRate = state.rate;
			return true;
		}
		return false;
	}
	/**
	* Seconds buffered ahead of the playhead now: the reported buffer less what
	* the player has consumed since the report, never below 0. A paused report
	* does not age, since a paused player consumes nothing. Before any report,
	* 0: a player that has not reported has nothing buffered, as far as the
	* core can tell. See specs/playback-contract.md, "The age of a report".
	*/
	bufferAhead() {
		const { reported } = this;
		if (!reported) return 0;
		const { bufferAhead, rate } = reported.state;
		const elapsed = (this.now() - reported.at) / 1e3;
		return Math.max(0, bufferAhead - elapsed * Math.max(0, rate));
	}
	/**
	* The rate the windows and the urgency threshold are sized by: the last
	* non-zero rate reported, or 1. A paused player keeps it, so prefetch goes
	* on while paused and a request made while paused is judged as if playing.
	*/
	rate() {
		return this.sizingRate;
	}
};
// src/hybrid-loader.ts
var PEER_UPDATE_LATENCY = 1e3;
/** Weight of the newest sample in the running estimate of a stream's segment size. */
var SEGMENT_BYTES_EWMA_ALPHA = .3;
/**
* An HTTP download the yield to an urgent request leaves to finish: one that
* needs at most this long. Sharing the link with it delays the urgent request
* by about that much, within the core's own cost that release test 4 allows.
*/
var YIELD_KEEP_SECONDS = .25;
var HybridLoader = class {
	lastRequestedSegment;
	streamDetails;
	config;
	bandwidthCalculators;
	segmentStorage;
	webTorrentSocketPool;
	eventTarget;
	peerId;
	requests;
	engineRequest;
	p2pLoaders;
	playbackTracker = new PlaybackTracker();
	logger;
	levelChangedTimestamp;
	lastQueueProcessingTimeStamp;
	prefetchTimerId;
	diagnosticsToken = void 0;
	/** Running estimate of segment size per stream, from segments already loaded. */
	segmentBytesByStream = /* @__PURE__ */ new Map();
	initialHttpDelayTimeoutId;
	isProcessQueueMicrotaskCreated = false;
	/** A pass scheduled by `requestProcessQueueMicrotask` is running. */
	isPassRunning = false;
	/** A request settled during the running pass: one more pass follows. */
	isPassRequestedDuringPass = false;
	/** The urgency threshold last logged, so the log says when it moves. */
	loggedThreshold;
	destroyed = false;
	/**
	* The engine request the storage is answering, while it is: this loader's
	* to abort meanwhile, and not the queue's to start a download for.
	*/
	readingFromStorage;
	createdAt = performance.now();
	/** Downloads a yield left to finish, so that each is counted once. */
	keptForUrgent = /* @__PURE__ */ new WeakSet();
	constructor(lastRequestedSegment, streamDetails, config, bandwidthCalculators, segmentStorage, webTorrentSocketPool, eventTarget, peerId) {
		this.lastRequestedSegment = lastRequestedSegment;
		this.streamDetails = streamDetails;
		this.config = config;
		this.bandwidthCalculators = bandwidthCalculators;
		this.segmentStorage = segmentStorage;
		this.webTorrentSocketPool = webTorrentSocketPool;
		this.eventTarget = eventTarget;
		this.peerId = peerId;
		const activeStream = this.lastRequestedSegment.stream;
		this.requests = new RequestsContainer(this.requestProcessQueueMicrotask, this.bandwidthCalculators, this.eventTarget);
		this.p2pLoaders = new P2PLoadersContainer(this.lastRequestedSegment.stream, this.requests, this.segmentStorage, this.config, this.webTorrentSocketPool, this.eventTarget, this.peerId, this.requestProcessQueueMicrotask);
		this.logger = (0, import_browser.default)(`p2pml-core:hybrid-loader-${activeStream.type}`);
		this.logger.color = "coral";
		this.notifyStoragePosition();
		this.setIntervalLoading();
	}
	/**
	* A backup's deadline, and the moment a waiting request becomes urgent,
	* pass with no queue event behind them — a paused player reports nothing,
	* and a report ages between two others — so both are re-checked on a timer
	* as well. Its period is one to two seconds whatever the swarm's size: the
	* deadlines it judges are sub-second multiples of a fetch time, and a
	* period that grew with the peer count would let a request become urgent
	* unfetched with the timer still tens of seconds off.
	* The jitter spreads the passes of peers that started together.
	*
	* Every tick elects, and while a request waits, every tick runs a whole
	* pass, which judges the request again. The election reads the player's
	* last report, the connected peers, the bandwidth samples behind the
	* fetch-time estimate and the HTTP slots in use, and any of them can move
	* with no pass to show for it; tracking which one did would cost more
	* bookkeeping than the passes it saves.
	* A queue is a walk over the stream's segment map up to the segment last
	* requested — sub-millisecond at any length a stream has — and a reporting
	* player already drives that walk once a second through its reports.
	*/
	setIntervalLoading() {
		const period = PEER_UPDATE_LATENCY * (1 + Math.random());
		this.prefetchTimerId = window.setTimeout(() => {
			if (this.destroyed);
			try {
				if (this.engineRequest?.status === "pending") this.processQueue();
				else this.prefetchThroughHttp();
			} catch (error) {
				this.logger("prefetch tick failed: %O", error);
			} finally {
				if (!this.destroyed) this.setIntervalLoading();
			}
		}, period);
	}
	async loadSegment(segment, callbacks) {
		this.logger(`requests: ${getSegmentString(segment)}`);
		const { stream } = segment;
		const engineRequest = new EngineRequest(segment, callbacks);
		try {
			if (stream !== this.lastRequestedSegment.stream) {
				this.logger(`stream changed to ${getStreamString(stream)}`);
				this.p2pLoaders.changeCurrentLoader(stream);
				this.levelChangedTimestamp = performance.now();
			}
			this.lastRequestedSegment = segment;
			this.notifyStoragePosition();
			this.engineRequest?.abort();
			this.engineRequest = engineRequest;
			const underWay = this.requests.get(segment);
			underWay?.failedAttempts.clear();
			engineRequest.joinedHttpDownload = underWay?.status === "loading" && underWay.downloadSource === "http";
			this.segmentStorage.onSegmentRequested(stream.swarmId, stream.streamSwarmId, segment.externalId, segment.startTime, segment.endTime, stream.type, this.streamDetails.isLive);
			if (this.segmentStorage.hasSegment(stream.swarmId, stream.streamSwarmId, segment.externalId)) {
				this.readingFromStorage = engineRequest;
				let data;
				try {
					data = await this.segmentStorage.getSegmentData(stream.swarmId, stream.streamSwarmId, segment.externalId);
				} finally {
					if (this.readingFromStorage === engineRequest) this.readingFromStorage = void 0;
				}
				if (engineRequest.status !== "pending") return;
				if (data?.byteLength === 0) {
					this.logger(`storage returned an empty segment for ${getSegmentString(segment)}; loading it again`);
					engineRequest.markAsShouldBeStartedImmediately();
				}
				if (data && data.byteLength > 0) {
					const { queueDownloadRatio } = this.generateQueue();
					engineRequest.resolve(data, this.getBandwidth(queueDownloadRatio));
					this.engineRequest = void 0;
					return;
				}
			}
			this.judgeUrgencyOnArrival(engineRequest);
		} catch (error) {
			this.logger(`request failed for ${getSegmentString(segment)} in ${getStreamString(stream)}`, error);
			engineRequest.reject();
			if (this.engineRequest === engineRequest) this.engineRequest = void 0;
		} finally {
			this.requestProcessQueueMicrotask();
		}
	}
	requestProcessQueueMicrotask = (force = true) => {
		if (this.destroyed) return;
		if (this.isPassRunning) {
			if (force) this.isPassRequestedDuringPass = true;
			return;
		}
		const now = performance.now();
		if (!force && this.lastQueueProcessingTimeStamp !== void 0 && now - this.lastQueueProcessingTimeStamp <= 1e3 || this.isProcessQueueMicrotaskCreated) return;
		this.schedulePass(false);
	};
	/**
	* Runs a pass in a microtask. A request that settles during it gets one
	* more pass, but a pass run for that reason gets none: a peer whose channel
	* is closing can fail a download in every pass, and passes that each ask
	* for the next would block the page. A request that succeeded, and that no
	* pass has handled, always gets one: the player may be waiting for it, and
	* successes cannot repeat without end, since a pass stores and removes
	* each one.
	*/
	schedulePass(isAfterPass) {
		this.isProcessQueueMicrotaskCreated = true;
		const now = performance.now();
		queueMicrotask(() => {
			let isPassRequested;
			try {
				if (this.destroyed) return;
				this.isPassRunning = true;
				this.processQueue();
				this.lastQueueProcessingTimeStamp = now;
			} finally {
				this.isPassRunning = false;
				this.isProcessQueueMicrotaskCreated = false;
				isPassRequested = this.isPassRequestedDuringPass;
				this.isPassRequestedDuringPass = false;
			}
			if (!isPassRequested) return;
			if (isAfterPass && !this.hasUnhandledSuccess()) return;
			this.schedulePass(true);
		});
	}
	/** Whether a request succeeded that no pass has handled yet. */
	hasUnhandledSuccess() {
		for (const request of this.requests.items()) if (request.status === "succeed" && !request.isHandledByProcessQueue) return true;
		return false;
	}
	/** @returns Whether a segment was stored, which moves the storage usage. */
	processRequests(queueSegmentIds, queueDownloadRatio) {
		const { stream } = this.lastRequestedSegment;
		const { httpErrorRetries } = this.config;
		const now = performance.now();
		let stored = false;
		const partials = [];
		for (const request of this.requests.items()) {
			const { downloadSource: type, status, segment, isHandledByProcessQueue } = request;
			const engineRequest = this.engineRequest?.segment === segment ? this.engineRequest : void 0;
			switch (status) {
				case "loading":
					if (!queueSegmentIds.has(segment.runtimeId) && !engineRequest) {
						if (request.attemptTag === "peer-after-http-failure");
						request.cancel();
						this.requests.remove(request);
					}
					break;
				case "succeed": {
					if (!type) break;
					const httpFailures = request.failedAttempts.httpAttemptsCount;
					if (request.lastAttemptTag === "peer-after-http-failure");
					else if (type === "p2p" && httpFailures > 0 && httpFailures < httpErrorRetries);
					if (type === "http") this.p2pLoaders.currentLoader.broadcastAnnouncement();
					if (engineRequest) {
						engineRequest.resolve(request.data, this.getBandwidth(queueDownloadRatio));
						this.engineRequest = void 0;
					}
					this.requests.remove(request);
					this.noteSegmentBytes(segment, request.data.byteLength);
					this.p2pLoaders.noteDownloadedBytes(segment.stream, request.data.byteLength);
					this.logger(`succeed: ${getSegmentString(segment)} (byteLength: ${request.data.byteLength})`);
					this.segmentStorage.storeSegment(segment.stream.swarmId, segment.stream.streamSwarmId, segment.externalId, request.data, segment.startTime, segment.endTime, segment.stream.type, this.streamDetails.isLive);
					stored = true;
					break;
				}
				case "failed":
					if (type === "http" && !isHandledByProcessQueue) this.p2pLoaders.currentLoader.broadcastAnnouncement();
					if (!isHandledByProcessQueue && request.lastAttemptTag === "peer-after-http-failure");
					if (!engineRequest && !stream.segments.has(request.segment.runtimeId)) this.requests.remove(request);
					break;
				case "not-started":
					this.requests.remove(request);
					break;
				case "aborted":
					if (!isHandledByProcessQueue && request.lastAttemptTag === "peer-after-http-failure");
					if (request.loadedBytes > 0 && queueSegmentIds.has(segment.runtimeId)) {
						if (request.keep());
						partials.push(request);
						break;
					}
					request.endKept("left-queue");
					this.requests.remove(request);
			}
			request.markHandledByProcessQueue();
			request.failedAttempts.clearIfStale(now);
		}
		this.limitPartialRequests(partials);
		return stored;
	}
	/**
	* Keeps at most as many paused downloads as there are download slots,
	* nearest first. Their bytes are held outside the segment storage and its
	* limit, and a download paused far ahead may wait long for the prefetch to
	* reach it.
	*/
	limitPartialRequests(partials) {
		const { simultaneousHttpDownloads, simultaneousP2PDownloads } = this.config;
		const limit = simultaneousHttpDownloads + simultaneousP2PDownloads;
		if (partials.length <= limit) return;
		partials.sort((a, b) => a.segment.startTime - b.segment.startTime);
		for (const request of partials.slice(limit)) {
			request.endKept("dropped-over-limit");
			this.requests.remove(request);
		}
	}
	processQueue() {
		const { queue, queueSegmentIds, queueDownloadRatio, availableStorageCapacityPercent } = this.generateQueue();
		const stored = this.processRequests(queueSegmentIds, queueDownloadRatio);
		const { simultaneousP2PDownloads } = this.config;
		const initialHttpWaitLeftMs = this.initialHttpWaitLeftMs();
		if (initialHttpWaitLeftMs > 0) this.initialHttpDelayTimeoutId ??= window.setTimeout(() => {
			if (this.destroyed);
			this.initialHttpDelayTimeoutId = void 0;
			this.requestProcessQueueMicrotask();
		}, initialHttpWaitLeftMs);
		this.processEngineRequest();
		for (const { segment, statuses } of queue) {
			if (!statuses.isP2PDownloadable) continue;
			if (this.requests.executingP2PCount >= simultaneousP2PDownloads) break;
			const status = this.requests.get(segment)?.status;
			if (status === "succeed" || status === "loading") continue;
			this.loadThroughP2P(segment);
		}
		this.prefetchThroughHttp(queue, stored ? void 0 : availableStorageCapacityPercent);
	}
	/**
	* The player's request, judged by its urgency. See
	* specs/playback-contract.md, "Urgency".
	*
	* - Urgent: over HTTP at once, with the link to itself: every other HTTP
	*   download of this loader stops, except one about to finish
	*   (`yieldHttpPrefetchTo`), so with kept downloads more than
	*   `simultaneousHttpDownloads` can run. A P2P download of it moves to
	*   HTTP.
	* - Not urgent, with no peer connected, or one the storage answered with
	*   no bytes: over HTTP at once, in a free slot or one taken from the HTTP
	*   download furthest ahead (`freeSlotFor`). Nobody can give the segment,
	*   and no election runs. Nothing else stops.
	* - Not urgent: from a peer that has it. If none has it, the election
	*   decides who fetches it over HTTP (`prefetchThroughHttp`), or it waits;
	*   the buffer drains while it waits, and it becomes urgent in time.
	*
	* The request gets one HTTP attempt, the one it joined included. After it
	* fails at the origin, one attempt goes to a peer that has the segment
	* (`tryPeerAfterHttpFailure`), whatever the urgency, and then the request
	* ends with that failure: retrying is the player's, by its own policy, so
	* each request of the player costs the origin one request, as without P2P.
	*/
	processEngineRequest() {
		const { engineRequest } = this;
		if (engineRequest?.status !== "pending" || engineRequest === this.readingFromStorage) return;
		const { segment } = engineRequest;
		const request = this.requests.get(segment);
		const urgent = this.isUrgent();
		if (urgent && engineRequest.waitingNotUrgent) {
			engineRequest.waitingNotUrgent = false;
			this.logger(`became urgent: ${getSegmentString(segment)} (buffer ${this.playbackTracker.bufferAhead().toFixed(2)}s)`);
		}
		const { simultaneousP2PDownloads } = this.config;
		const p2pLoader = this.p2pLoaders.currentLoader;
		const canLoadThroughHttp = this.canStartHttp(request);
		if (request?.status === "loading") {
			if (!urgent) return;
			if (request.isCompletingFromHeldBytes) return;
			if (request.downloadSource === "http") this.yieldHttpPrefetchTo(segment);
			else if (canLoadThroughHttp && request.attemptTag !== "peer-after-http-failure") {
				request.cancel();
				this.yieldHttpPrefetchTo(segment);
				this.loadThroughHttp(segment, "high");
			}
			return;
		}
		if (request?.status === "succeed") return;
		if (request && this.completeFromHeldBytes(request)) return;
		const httpFailure = request?.failedAttempts.lastHttpFailure;
		if (request && httpFailure) {
			if (this.tryPeerAfterHttpFailure(request)) return;
			this.engineRequest = void 0;
			engineRequest.reject(httpFailure);
			return;
		}
		if (request?.status === "failed" && request.failedAttempts.lastAttempt && this.config.httpErrorRetries === 0) {
			this.engineRequest = void 0;
			engineRequest.reject();
			return;
		}
		if (urgent && canLoadThroughHttp) {
			this.yieldHttpPrefetchTo(segment);
			this.loadThroughHttp(segment, "high");
			return;
		}
		const startNow = urgent || p2pLoader.connectedPeerCount === 0 || engineRequest.shouldBeStartedImmediately;
		if (startNow && canLoadThroughHttp && this.freeSlotFor(segment, "http")) {
			this.loadThroughHttp(segment, "high");
			return;
		}
		if (p2pLoader.isSegmentLoadingOrLoadedBySomeone(segment) && (startNow ? this.freeSlotFor(segment, "p2p") : this.requests.executingP2PCount < simultaneousP2PDownloads)) this.loadThroughP2P(segment);
	}
	/**
	* Gives a player's request whose HTTP attempt failed at the origin its one
	* P2P attempt, before the request ends: a peer that has all of the segment
	* sends it, and the player is not left to its retries while a peer has the
	* segment. One attempt per request: a peer that fails too delays the
	* player by one P2P timeout at most. A peer that is still downloading the
	* segment is not asked; it is the one most likely to fail. See
	* specs/playback-contract.md, "Urgency".
	*
	* The attempt is tagged, so an urgent pass knows it from a P2P prefetch,
	* which it moves to HTTP as any other: a P2P prefetch can follow a failed
	* HTTP prefetch, and the failed attempts alone would not tell them apart.
	* The tag stays in the failed attempts, which the player's next request
	* for the segment clears, so that request has an attempt of its own.
	*
	* @returns Whether the P2P attempt started.
	*/
	tryPeerAfterHttpFailure(request) {
		const { failedAttempts } = request;
		if (request.status !== "failed" || failedAttempts.lastAttempt?.downloadSource !== "http" || failedOnPeerData(failedAttempts.lastAttempt) || failedAttempts.hasTag("peer-after-http-failure")) return false;
		const { segment } = request;
		const p2pLoader = this.p2pLoaders.currentLoader;
		if (!p2pLoader.isSegmentLoadedBySomeone(segment)) return false;
		if (p2pLoader.freePeerFor(segment));
		if (!this.freeSlotFor(segment, "p2p") || !p2pLoader.downloadSegment(segment, "peer-after-http-failure")) return false;
		this.logger(`HTTP failed for the player's ${getSegmentString(segment)}; trying a peer that has it`);
		if (failedAttempts.hasTag("peer-after-http-failure")) return false;
		return true;
	}
	/**
	* Gives the link to an urgent request: stops every HTTP download of this
	* loader that is not for `segment`, except one that will finish within
	* `YIELD_KEEP_SECONDS` at its speed so far. An owner's prefetch keeps its
	* HTTP slots busy, and beside it the player's request downloads slower than
	* it would without P2P. A stopped download keeps its bytes, so the stop is a
	* pause. P2P downloads go on — they are what P2P is for, and a peer's
	* upload rarely fills a viewer's link. See specs/playback-contract.md,
	* "Urgency".
	*/
	yieldHttpPrefetchTo(segment) {
		let stopped = false;
		for (const request of this.requests.loadingHttpRequests()) {
			if (request.segment === segment) continue;
			const secondsLeft = request.secondsToComplete;
			if (secondsLeft !== void 0 && secondsLeft <= YIELD_KEEP_SECONDS) {
				if (!this.keptForUrgent.has(request)) {
					this.keptForUrgent.add(request);
					this.logger(`kept ${getSegmentString(request.segment)} for the urgent ${getSegmentString(segment)}: ${secondsLeft.toFixed(2)}s left`);
				}
				continue;
			}
			request.cancel();
			stopped = true;
			this.logger(`stopped ${getSegmentString(request.segment)} for the urgent ${getSegmentString(segment)}`);
		}
		if (stopped) this.p2pLoaders.currentLoader.broadcastAnnouncement();
	}
	/**
	* Whether the player's urgent request is downloading over HTTP: the HTTP
	* prefetch then starts nothing until it ends.
	*/
	isUrgentRequestOnHttp() {
		const { engineRequest } = this;
		if (engineRequest?.status !== "pending") return false;
		const request = this.requests.get(engineRequest.segment);
		return request?.status === "loading" && request.downloadSource === "http" && this.isUrgent();
	}
	/** Whether a slot of `source` is free for `segment`, freeing one if not. */
	freeSlotFor(segment, source) {
		return (source === "http" ? this.requests.executingHttpCount : this.requests.executingP2PCount) < (source === "http" ? this.config.simultaneousHttpDownloads : this.config.simultaneousP2PDownloads) || this.abortFurthestDownloadFor(segment, source);
	}
	/**
	* Whether a request the player makes now is urgent: its buffer is below the
	* urgency threshold, at the rate it plays. See specs/playback-contract.md,
	* "Urgency".
	*/
	isUrgent() {
		return this.playbackTracker.bufferAhead() < this.urgentBufferThreshold() * this.playbackTracker.rate();
	}
	/**
	* Counts and logs the urgency of a request the storage cannot serve, as it
	* arrives; a request that is not urgent is remembered, to count it again
	* if it becomes urgent while it waits.
	*/
	judgeUrgencyOnArrival(engineRequest) {
		const urgent = this.isUrgent();
		engineRequest.waitingNotUrgent = !urgent;
		this.logger(`${urgent ? "urgent" : "not urgent"}: ${getSegmentString(engineRequest.segment)} (buffer ${this.playbackTracker.bufferAhead().toFixed(2)}s, threshold ${this.urgentBufferThreshold().toFixed(2)}s)`);
	}
	abortSegmentRequest(segmentRuntimeId) {
		if (this.engineRequest?.segment.runtimeId !== segmentRuntimeId) return;
		this.engineRequest.abort();
		this.logger("abort: ", getSegmentString(this.engineRequest.segment));
		this.engineRequest = void 0;
		this.requestProcessQueueMicrotask();
	}
	/**
	* Completes `request` from the bytes it holds, if it holds all of them: as
	* HTTP's, with no validation, for HTTP bytes only; as the owning peer's,
	* validated, for a peer's — a failure closes that peer.
	*
	* @returns Whether the request was complete and is being completed.
	*/
	completeFromHeldBytes(request) {
		return request.tryCompleteByLoadedBytes(void 0, { onAbort: () => void 0 }, this.config.validateP2PSegment, (peerId, cause) => this.p2pLoaders.closePeer(request.segment.stream, peerId, cause));
	}
	/**
	* @param priority - `"high"` for a segment the player has requested, so
	* that the browser serves it before prefetch where it can: on HTTP/2 and
	* HTTP/3 it gets the bandwidth first, and on any protocol it leaves the
	* browser's queue for the host first. `"low"` for prefetch.
	*/
	loadThroughHttp(segment, priority) {
		const request = this.requests.getOrCreateRequest(segment);
		if (this.engineRequest?.segment === segment) this.engineRequest.joinedHttpDownload = false;
		if (request.failedAttempts.httpAttemptsCount > 0);
		new HttpRequestExecutor(request, this.config, this.eventTarget, priority, (peerId, cause) => this.p2pLoaders.closePeer(segment.stream, peerId, cause)).execute();
		this.p2pLoaders.currentLoader.broadcastAnnouncement();
	}
	/**
	* Whether an HTTP attempt may start for the request now, as far as the
	* request goes: not during the start-of-stream wait, not once its HTTP
	* attempts are spent (`httpErrorRetries`), and not while a retry waits.
	* The wait and the limit above 1 are prefetch's: a player's request ends
	* with its first origin failure, and starts with none; a limit of 0 keeps
	* it off HTTP too. Every HTTP start of a request asks this; free slots, the
	* link an urgent request holds and the election are each caller's own.
	*/
	canStartHttp(request) {
		return !this.isInitialHttpWait() && (request?.failedAttempts.httpAttemptsCount ?? 0) < this.config.httpErrorRetries && !this.isHttpRetryWaiting(request);
	}
	/**
	* Whether HTTP is still held back at the start of the stream, for
	* `httpDownloadInitialTimeoutMs`, so that the peers met in that time can
	* serve the first segments.
	*/
	isInitialHttpWait() {
		return this.initialHttpWaitLeftMs() > 0;
	}
	/** How long the start-of-stream wait has left: zero or less once it is over. */
	initialHttpWaitLeftMs() {
		return this.config.httpDownloadInitialTimeoutMs - (performance.now() - this.createdAt);
	}
	/**
	* Whether the request's next HTTP attempt must still wait after an HTTP
	* failure (`httpRetryAt`). A queue pass, or the prefetch timer every one to
	* two seconds, starts it once the wait is over.
	*/
	isHttpRetryWaiting(request) {
		const retryAt = request?.failedAttempts.httpRetryAt;
		return retryAt !== void 0 && performance.now() < retryAt;
	}
	loadThroughP2P(segment) {
		this.p2pLoaders.currentLoader.downloadSegment(segment);
	}
	/**
	* HTTP prefetching of segments nobody has yet: fetches the ones this peer
	* owns before its player asks. Each candidate has one elected owner among
	* the connected peers (see specs/prefetch.md); the owner fetches at once,
	* everyone else waits for its announcement and takes the segment over P2P.
	* The others are ranked as backups by the same scores. A backup acts only
	* on the segment its own player has requested, and steps in only when
	* waiting any longer would risk the request becoming urgent first — judged
	* from the time left until then and the fetch time this peer expects.
	* Before the request there is no deadline to judge: the core keeps no
	* playhead to measure one from.
	*
	* @param queue - The queue of the pass this runs at the end of. Generating
	* one walks the stream's segments from the first to the one last requested,
	* which is the length of the stream on a long VOD, so a pass generates one
	* queue and uses it twice. The prefetch timer has no pass behind it and
	* passes nothing.
	* @param capacityPercent - The storage capacity the pass measured for that
	* queue; measuring walks the whole segment cache, so a pass measures once.
	*/
	prefetchThroughHttp(queue, capacityPercent) {
		if (this.isInitialHttpWait()) return;
		if (this.isUrgentRequestOnHttp()) return;
		const p2pLoader = this.p2pLoaders.currentLoader;
		if (!p2pLoader.connectedPeerCount) return;
		const availableStorageCapacityPercent = capacityPercent ?? this.getAvailableStorageCapacityPercent();
		const requested = this.engineRequest?.status === "pending" ? this.engineRequest.segment.runtimeId : void 0;
		const onlyRequested = availableStorageCapacityPercent <= 10;
		if (onlyRequested && requested === void 0) return;
		const { simultaneousHttpDownloads } = this.config;
		const peerIds = Array.from(p2pLoader.connectedPeerIds);
		const { http } = this.bandwidthCalculators;
		const measuredBandwidth = Math.max(http.getBandwidthLoadingOnly(10), http.getBandwidthLoadingOnly(30));
		const items = queue ?? generateQueue(this.lastRequestedSegment, this.playback(), this.timeWindows(), p2pLoader, availableStorageCapacityPercent);
		for (const { segment, statuses } of items) {
			if (this.requests.executingHttpCount >= simultaneousHttpDownloads) break;
			if (onlyRequested && segment.runtimeId !== requested) continue;
			if (!statuses.isHttpDownloadable || statuses.isP2PDownloadable || this.segmentStorage.hasSegment(segment.stream.swarmId, segment.stream.streamSwarmId, segment.externalId)) continue;
			const request = this.requests.get(segment);
			if (request?.status === "loading" || request?.status === "succeed") continue;
			if (!this.canStartHttp(request)) continue;
			const rank = rankForSegment(this.peerId, peerIds, segment.externalId);
			if (rank > 0) {
				if (segment.runtimeId !== requested) continue;
				if (!shouldFetchNow({
					rank,
					secondsLeft: secondsToUrgent(this.playbackTracker.bufferAhead(), this.urgentBufferThreshold(), this.playbackTracker.rate()),
					estimatedFetchSeconds: this.estimateFetchSeconds(segment, measuredBandwidth)
				})) continue;
			}
			this.logger(`prefetch ${getSegmentString(segment)} as ${rank === 0 ? "owner" : `backup #${rank}`}`);
			this.loadThroughHttp(segment, segment.runtimeId === requested ? "high" : "low");
		}
	}
	/**
	* Expected wall-clock seconds to fetch the segment over HTTP: its size,
	* estimated from segments of the same stream already loaded or else from
	* the stream's bitrate, over the throughput HTTP transfers have achieved.
	* With no transfer measured yet the link is assumed to run at the stream's
	* bitrate, which errs on the side of stepping in early.
	*
	* @param measured - HTTP throughput measured for the pass, the same for
	* every segment it elects.
	*/
	estimateFetchSeconds(segment, measured) {
		const { stream } = segment;
		const duration = Math.max(0, segment.endTime - segment.startTime);
		const bitrate = stream.properties.bitrate ?? 0;
		const bytes = this.segmentBytesByStream.get(stream.runtimeId) ?? bitrate * duration / 8;
		if (bytes <= 0) return duration;
		const bandwidth = measured > 0 ? measured : bitrate;
		if (bandwidth <= 0) return duration;
		return bytes * 8 / bandwidth;
	}
	noteSegmentBytes(segment, bytes) {
		if (bytes <= 0) return;
		const key = segment.stream.runtimeId;
		const previous = this.segmentBytesByStream.get(key);
		this.segmentBytesByStream.set(key, previous === void 0 ? bytes : previous + SEGMENT_BYTES_EWMA_ALPHA * (bytes - previous));
	}
	/**
	* Frees a slot for the player's request that must start now: aborts the
	* loading download of `source` furthest ahead that is not for `segment`.
	*/
	abortFurthestDownloadFor(segment, source) {
		let furthest;
		for (const request of this.requests.items()) {
			if (request.downloadSource !== source || request.status !== "loading" || request.isCompletingFromHeldBytes || request.segment === segment) continue;
			if (!furthest || request.segment.startTime > furthest.segment.startTime) furthest = request;
		}
		if (!furthest) return false;
		furthest.cancel();
		return true;
	}
	getAvailableStorageCapacityPercent() {
		const { totalCapacity, usedCapacity } = this.segmentStorage.getUsage();
		return 100 - usedCapacity / totalCapacity * 100;
	}
	/** The two windows a pass prefetches by. */
	timeWindows() {
		const { httpDownloadTimeWindow, p2pDownloadTimeWindow } = this.config;
		return {
			httpDownloadTimeWindow,
			p2pDownloadTimeWindow
		};
	}
	/** Where the windows are measured from, and the rate that sizes them. */
	playback() {
		return {
			position: this.lastRequestedSegment.startTime,
			rate: this.playbackTracker.rate()
		};
	}
	/**
	* The buffer below which a request is urgent. It is derived from the live
	* placement where none is configured — half of what the player buffers, see
	* `urgentBufferThresholdFor` — and the derivation is logged when it first
	* resolves and whenever it moves, so a stream that shares little can be
	* read against the geometry it was judged on.
	*/
	urgentBufferThreshold() {
		const configured = this.config.urgentBufferThreshold;
		const target = this.streamDetails.isLive ? this.streamDetails.liveTarget : void 0;
		const threshold = urgentBufferThresholdFor(configured, target);
		this.logThreshold(threshold, configured, target);
		return threshold;
	}
	/**
	* Says where the threshold came from, not merely whether a number was
	* configured: on live the geometry caps what an integrator asks for, and
	* this line is the only place that is visible. Reporting a capped threshold
	* as theirs is what would send someone looking for the bug in their own
	* configuration.
	*/
	logThreshold(threshold, configured, target) {
		const seconds = (value) => Number(value.toFixed(2));
		let source;
		if (configured === void 0) source = target ? "derived" : "default";
		else if (threshold === configured) source = "configured";
		else source = `configured ${seconds(configured)}s, capped by the window`;
		const last = this.loggedThreshold;
		const tolerance = target ? target.segment / 2 : 0;
		if (last?.source === source && Math.abs(last.threshold - threshold) <= tolerance) return;
		this.loggedThreshold = {
			threshold,
			source
		};
		if (target) this.logger("urgency threshold %ss (%s): live delay %ss, segment %ss, player buffer %ss", seconds(threshold), source, seconds(target.delay), seconds(target.segment), seconds(playerBufferFor(target)));
		else this.logger("urgency threshold %ss (%s), no live window", seconds(threshold), source);
	}
	generateQueue() {
		const queue = [];
		const queueSegmentIds = /* @__PURE__ */ new Set();
		let maxPossibleLength = 0;
		let alreadyLoadedCount = 0;
		const availableStorageCapacityPercent = this.getAvailableStorageCapacityPercent();
		for (const item of generateQueue(this.lastRequestedSegment, this.playback(), this.timeWindows(), this.p2pLoaders.currentLoader, availableStorageCapacityPercent)) {
			maxPossibleLength++;
			const { segment } = item;
			if (this.segmentStorage.hasSegment(segment.stream.swarmId, segment.stream.streamSwarmId, segment.externalId) || this.requests.get(segment)?.status === "succeed") {
				alreadyLoadedCount++;
				continue;
			}
			queue.push(item);
			queueSegmentIds.add(segment.runtimeId);
		}
		return {
			queue,
			queueSegmentIds,
			maxPossibleLength,
			alreadyLoadedCount,
			queueDownloadRatio: maxPossibleLength !== 0 ? alreadyLoadedCount / maxPossibleLength : 0,
			availableStorageCapacityPercent
		};
	}
	getBandwidth(queueDownloadRatio) {
		const { http, all } = this.bandwidthCalculators;
		const activeLevelBitrate = this.lastRequestedSegment.stream.properties.bitrate ?? 0;
		if (activeLevelBitrate === 0) return all.getBandwidthLoadingOnly(3);
		const bandwidth = Math.max(all.getBandwidth(30, this.levelChangedTimestamp), all.getBandwidth(60, this.levelChangedTimestamp), all.getBandwidth(90, this.levelChangedTimestamp));
		if (queueDownloadRatio >= .8 || bandwidth >= activeLevelBitrate * .9) return Math.max(all.getBandwidthLoadingOnly(1), all.getBandwidthLoadingOnly(3), all.getBandwidthLoadingOnly(5));
		const httpRealBandwidth = Math.max(http.getBandwidthLoadingOnly(1), http.getBandwidthLoadingOnly(3), http.getBandwidthLoadingOnly(5));
		return Math.max(bandwidth, httpRealBandwidth);
	}
	sendBroadcastAnnouncement(sendEmptySegmentsAnnouncement = false) {
		this.p2pLoaders.currentLoader.broadcastAnnouncement(sendEmptySegmentsAnnouncement);
	}
	/**
	* Takes the player's report. A request that waits is judged again at once
	* when the report shows it has become urgent; otherwise a pass follows at
	* most once a second, as reports come several times a second.
	*
	* @param at - When the report was made, for a loader created after it.
	*/
	updatePlayback(state, at) {
		const rateChanged = this.playbackTracker.report(state, at);
		if (rateChanged) this.notifyStoragePosition();
		const request = this.engineRequest;
		const becameUrgent = request?.status === "pending" && request.waitingNotUrgent && this.isUrgent();
		this.requestProcessQueueMicrotask(becameUrgent || rateChanged);
	}
	/**
	* Tells the store the position: the start of the segment requested last,
	* on the manifest timeline, as its segment times are. See
	* specs/playback-contract.md, "What the segment store receives". A custom
	* storage is the integrator's code and free to throw; a throw here would
	* be a request that never settles, or a loader that never exists.
	*/
	notifyStoragePosition() {
		for (const failure of runAll([() => this.segmentStorage.onPlaybackUpdated(this.lastRequestedSegment.startTime, this.playbackTracker.rate(), this.lastRequestedSegment.stream.type)])) this.logger("the storage refused the position: %O", failure);
	}
	updateStream(stream) {
		if (stream !== this.lastRequestedSegment.stream) return;
		this.logger(`update stream: ${getStreamString(stream)}`);
		this.requestProcessQueueMicrotask();
	}
	destroy() {
		this.destroyed = true;
		clearTimeout(this.prefetchTimerId);
		clearTimeout(this.initialHttpDelayTimeoutId);
		this.engineRequest?.abort();
		this.requests.destroy();
		this.p2pLoaders.destroy();
	}
};
// src/manifest/url-key.ts
/**
* Registry keys. A segment is looked up by the URL the player will request
* plus its byte range, so a key must be built identically from a manifest and
* from an intercepted request. See specs/manifest-registry.md.
*/
/**
* Query parameters that vary per request without changing what is fetched.
* Only these are removed from keys: stripping anything else risks collapsing
* two distinct segments onto one key, which would serve wrong bytes.
*/
var PER_REQUEST_QUERY_PARAMS = /* @__PURE__ */ new Set(["CMCD"]);
/** Resolves a manifest URI against the document that declared it. */
function resolveUrl(uri, baseUrl) {
	try {
		return new URL(uri, baseUrl).toString();
	} catch {
		return uri;
	}
}
/**
* Removes per-request telemetry parameters and nothing else. Signed URLs keep
* their tokens, so a normalized URL is still fetchable — but the core never
* fetches a normalized URL; it fetches what the player asked for.
*
* What survives is carried over as the manifest wrote it, character for
* character. Parsing the query and serializing it again would re-encode it —
* the `~` and `=` inside an Akamai token, the `:` in an Azure expiry, a space
* as `+` — and only the request carries a parameter to strip, so the key built
* from it would no longer match the key built from the manifest.
*/
function normalizeUrl(url) {
	const query = url.indexOf("?");
	if (query === -1) return url;
	const params = url.slice(query + 1).split("&");
	const kept = params.filter((param) => {
		const equals = param.indexOf("=");
		const name = equals === -1 ? param : param.slice(0, equals);
		return !PER_REQUEST_QUERY_PARAMS.has(name);
	});
	if (kept.length === params.length) return url;
	return kept.length ? `${url.slice(0, query)}?${kept.join("&")}` : url.slice(0, query);
}
/**
* A URL with its entire query string discarded. Stricter than `normalizeUrl`,
* which removes named parameters only: this is for naming a swarm and for
* matching a playlist whose signed token rotates, where every parameter is
* suspect. See specs/segment-identity.md.
*/
function stripQuery(url) {
	const query = url.indexOf("?");
	return query === -1 ? url : url.slice(0, query);
}
/** `url|start-end` with an inclusive end, matching the engines' runtime IDs. */
function segmentKey(url, byteRange) {
	const normalized = normalizeUrl(url);
	if (!byteRange) return normalized;
	return `${normalized}|${byteRange.start}-${byteRange.end}`;
}
/** The normalized URL of the file a segment key names: the key less its range. */
function fileOfSegmentKey(key) {
	return key.replace(/\|\d+-\d+$/, "");
}
/**
* m3u8 `{ offset, length }` → inclusive `[start, end]`.
*
* A byte range written as a bare length — an `EXT-X-MAP` with
* `BYTERANGE="600"` — starts at the beginning of the resource, which is what
* a player requests for it. Nothing here may produce a key holding `NaN`: it
* would match no request ever made, and the segment would look unknown.
*/
function byteRangeFromOffsetLength(range) {
	if (!range || !Number.isFinite(range.length) || range.length <= 0) return;
	const { offset } = range;
	const start = typeof offset === "number" && Number.isFinite(offset) ? offset : 0;
	return {
		start,
		end: start + range.length - 1
	};
}
/** `Range: bytes=a-b` → inclusive `[a, b]`; open-ended ranges are not keys. */
function byteRangeFromRangeHeader(header) {
	if (!header) return void 0;
	const match = /^\s*bytes=(\d+)-(\d+)\s*$/i.exec(header);
	if (!match) return void 0;
	const start = Number(match[1]);
	const end = Number(match[2]);
	return start <= end ? {
		start,
		end
	} : void 0;
}
/** Half-open `[start, end)` from a player → inclusive `[start, end - 1]`. */
function byteRangeFromHalfOpen(start, end) {
	if (start === void 0 || end === void 0 || end <= start) return;
	return {
		start,
		end: end - 1
	};
}
/**
* The initialization segments of a stream, each kept once. A playlist repeats
* the same reference on every segment it applies to, and carries more than one
* where its media changes mid-stream: an HLS discontinuity with a new
* `EXT-X-MAP`, or a period boundary in DASH.
*/
function distinctInitSegments(list) {
	const seen = /* @__PURE__ */ new Set();
	const result = [];
	for (const initSegment of list) {
		const key = segmentKey(initSegment.url, initSegment.byteRange);
		if (seen.has(key)) continue;
		seen.add(key);
		result.push(initSegment);
	}
	return result;
}
/** Whether the requested range covers the index range entirely. */
function rangeCovers(requested, index) {
	if (!requested) return true;
	return requested.start <= index.start && requested.end >= index.end;
}
// src/manifest/utc-time.ts
/**
* An `xs:dateTime`, as a `UTCTiming` server answers (`http-xsdate`,
* `http-iso`) and as a `direct` value carries it: a date, a time with any
* number of fraction digits, and an optional time zone.
*/
var XS_DATE_TIME = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d+))?(Z|[+-]\d{2}:?\d{2})?$/;
/**
* The time a `UTCTiming` answer or value gives, in epoch milliseconds; `NaN`
* where the text holds none.
*
* `Date.parse` alone is not enough. It reads a date-time with no time zone as
* local time, which puts the clock off by the device's UTC offset, where the
* DASH guidelines say the time is UTC. And ECMAScript defines only three
* fraction digits, so an engine may refuse more. Text in that form is read
* here, as UTC where it names no zone; any other text, such as a `Date`
* header, is left to `Date.parse`.
*/
function parseUtcTime(text) {
	const match = XS_DATE_TIME.exec(text.trim());
	if (!match) return Date.parse(text);
	const [, year, month, day, hour, minute, second, fraction = "", zone] = match;
	const milliseconds = Number(`${fraction}000`.slice(0, 3));
	const time = Date.UTC(Number(year), Number(month) - 1, Number(day), Number(hour), Number(minute), Number(second), milliseconds);
	if (!zone || zone === "Z") return time;
	const digits = zone.slice(1).replace(":", "");
	const offsetMinutes = Number(digits.slice(0, 2)) * 60 + Number(digits.slice(2));
	return time - (zone.startsWith("-") ? -1 : 1) * offsetMinutes * 6e4;
}
// src/manifest/clock-sync.ts
/** How long one time server has to answer before the next one is tried. */
var REQUEST_TIMEOUT_MS = 5e3;
/** How soon a synchronization that found no time is tried again. */
var RETRY_INTERVAL_MS = 6e4;
/**
* The clock the core computes clock-based segment lists with: the local clock,
* corrected by the offset to the time server a manifest names. A DASH player
* synchronizes with the MPD's `UTCTiming` before it computes which segments
* exist; the core must reach the same answer, or it lists segments the player
* will not ask for yet — and an elected peer fetches them early, into a 404 —
* or does not list the ones it does ask for. See specs/manifest-registry.md,
* "Segments computed from the clock".
*
* Synchronizes once per source. Where the manifest names no usable source or
* every one fails, the local clock stands, and a failure is retried at most
* once a minute.
*/
var ManifestClockSync = class {
	offset = 0;
	synced = false;
	attemptedAt;
	/** Moves on at `reset`, so a synchronization that outlived it changes nothing. */
	generation = 0;
	controller;
	logger = (0, import_browser.default)("p2pml-core:clock");
	/** The present on the synchronized clock, in epoch milliseconds. */
	now() {
		return Date.now() + this.offset;
	}
	/**
	* Synchronizes with the first source that answers, in the manifest's order
	* of preference, unless the clock is synchronized already or the last
	* attempt started less than a minute ago — which also covers one under way.
	*
	* @param receivedAt - When the manifest that names the sources arrived, on
	* the local clock: a `direct` time is compared with it. An attempt can come
	* later than that, from a parse of a kept manifest, and a `direct` time
	* compared with the present would be off by the manifest's age.
	* @returns Whether the clock moved.
	*/
	async sync(sources, receivedAt = Date.now()) {
		if (this.synced) return false;
		if (this.attemptedAt !== void 0 && Date.now() - this.attemptedAt < RETRY_INTERVAL_MS) return false;
		this.attemptedAt = Date.now();
		if (!sources.length) {
			this.logger("the manifest names no usable time source; local clock");
			return false;
		}
		const { generation } = this;
		for (const source of sources) {
			const offset = await this.offsetFrom(source, receivedAt);
			if (generation !== this.generation) return false;
			if (offset === void 0) continue;
			this.offset = offset;
			this.synced = true;
			this.logger("synchronized with %s: %d ms from the local clock", source.method === "direct" ? "the manifest" : source.url, Math.round(offset));
			return offset !== 0;
		}
		this.logger("no time source answered; local clock");
		return false;
	}
	/** Forgets the offset and abandons a synchronization under way. */
	reset() {
		this.generation++;
		this.controller?.abort();
		this.controller = void 0;
		this.offset = 0;
		this.synced = false;
		this.attemptedAt = void 0;
	}
	/**
	* The offset one source gives, or `undefined` when it gives none. An HTTP
	* answer is taken as the time halfway through the request, which halves
	* the error the round trip adds. A `direct` time is compared with the
	* moment the manifest arrived, not with the moment the loop reaches it:
	* sources before it can fail only after their timeout, and that wait would
	* set the clock back by as much.
	*/
	async offsetFrom(source, receivedAt) {
		if (source.method === "direct") return source.time - receivedAt;
		const controller = isAbortControllerSupported ? new AbortController() : void 0;
		this.controller = controller;
		let timeout;
		try {
			const sent = Date.now();
			const time = await Promise.race([this.requestTime(source, controller?.signal), new Promise((_, reject) => {
				timeout = setTimeout(() => {
					controller?.abort();
					reject(/* @__PURE__ */ new Error("timed out"));
				}, REQUEST_TIMEOUT_MS);
			})]);
			const received = Date.now();
			if (Number.isNaN(time)) {
				this.logger("%s answered with no time", source.url);
				return;
			}
			return time - (sent + received) / 2;
		} catch (error) {
			this.logger("%s failed: %O", source.url, error);
			return;
		} finally {
			clearTimeout(timeout);
			if (this.controller === controller) this.controller = void 0;
		}
	}
	/**
	* The time a server gives, in epoch milliseconds; `NaN` when its answer
	* holds none. Cross-origin, a `Date` header is readable only where the
	* server exposes it, which a `head` source's server must.
	*/
	async requestTime(source, signal) {
		const response = await fetch(source.url, {
			method: source.method === "head" ? "HEAD" : "GET",
			mode: "cors",
			credentials: "omit",
			cache: "no-store",
			signal
		});
		if (!response.ok) return NaN;
		if (source.method === "head") return Date.parse(response.headers.get("date") ?? "");
		return parseUtcTime(await response.text());
	}
};
// src/manifest/clocked-manifest.ts
/**
* How far in the past the core computes a clock-based segment list by itself.
* Time servers disagree by tens of milliseconds and more, a synchronization
* over a new connection overestimates the offset by part of the handshake,
* and an origin refuses a request for a segment that is not yet available on
* its own clock (livesim2 answers 425 Too Early, others 404). A segment the
* core lists, an elected peer fetches at once; listing it this long after it
* became available keeps that fetch after the origin's clock. A player's own
* request is not held to the margin: see `reparseForMiss`.
*/
var AVAILABILITY_MARGIN_MS = 500;
/**
* How long after a clock-based list changes the core parses it again: a
* margin over the instant itself, so the parse lands after the change.
*/
var CLOCK_CHANGE_MARGIN_MS = 50;
/** The least time between two scheduled parses of a clock-based list. */
var MIN_CLOCK_REEVALUATION_MS = 250;
/**
* How soon a scheduled parse that failed is tried again, the first time. Its
* list's next change has passed, so the usual schedule would retry at the
* least interval, four times a second, for as long as the failure lasts.
* Each failure after it doubles the wait, up to `MAX_CLOCK_RETRY_MS`: a
* failure that repeats for the same text costs a full parse of a possibly
* large MPD each time, and an MPD the player never refreshes would pay it for
* the whole session.
*/
var CLOCK_RETRY_MS = 1e3;
/** The longest wait between two tries of a parse that keeps failing. */
var MAX_CLOCK_RETRY_MS = 6e4;
/**
* The presentation's manifest when its segment list follows from the clock,
* kept and parsed again as time passes. It decides when to parse and for
* which moment; the core parses and applies, as it does any manifest. See
* specs/manifest-registry.md, "Segments computed from the clock".
*
* A core plays one presentation, and an MPD that moves to another URL is still
* the one MPD, so only the latest such manifest is kept, and the next one its
* parser reads replaces it.
*/
var ClockedManifest = class {
	reparse;
	clockSync = new ManifestClockSync();
	kept;
	timer;
	/**
	* The latest moment a list was computed for. The listing time never goes
	* back from it, so no parse takes back a segment an earlier one listed —
	* until the clock itself is corrected.
	*/
	listedUntil = -1e400;
	/** How long the next try of a failed parse waits; see `CLOCK_RETRY_MS`. */
	retryDelay = CLOCK_RETRY_MS;
	logger = (0, import_browser.default)("p2pml-core:clock");
	timerToken;
	keptToken;
	/**
	* @param reparse - Parses a kept manifest for `now` and applies it, as the
	* core does any manifest, and reports a parse that succeeds through
	* `track`. Returns `false` when the parse failed.
	*/
	constructor(reparse) {
		this.reparse = reparse;
	}
	/**
	* The moment a segment list is computed for: the present on the
	* synchronized clock, less the margin that keeps the core's own requests
	* after the origin's clock — or with no margin, where a player's request
	* prompted the parse. Never earlier than the last list.
	*/
	listingTime(promptedByPlayer = false) {
		const margin = promptedByPlayer ? 0 : AVAILABILITY_MARGIN_MS;
		this.listedUntil = Math.max(this.listedUntil, this.clockSync.now() - margin);
		return this.listedUntil;
	}
	/**
	* Takes in a manifest that parsed. One whose segment list follows from the
	* clock is kept, the clock is synchronized with the time sources it names,
	* and the next parse is scheduled for when the list next changes. Between
	* the player's refreshes of such a manifest the core would otherwise know no
	* segment that became available since the last one — and a player that asks
	* for a segment the moment it exists asks for exactly those.
	*/
	track(source, clock) {
		this.retryDelay = CLOCK_RETRY_MS;
		if (!clock) {
			this.release(source, "ended");
			return;
		}
		this.kept = {
			...source,
			nextChangeAt: clock.nextChangeAt
		};
		this.keptToken ??= void 0;
		this.schedule();
		this.clockSync.sync(clock.utcTiming, source.receivedAt).then((moved) => {
			if (!moved) return;
			this.listedUntil = -1e400;
			this.reevaluate();
		}).catch((error) => {
			this.logger("clock synchronization failed: %O", error);
		});
	}
	/**
	* Takes in a manifest the player fetched that failed to parse. The kept one
	* is let go, as for one with no clock: the player has replaced it with a
	* manifest the core cannot read, and the kept one would go on listing
	* segments the player may no longer ask for. A live event that ended can
	* serve a static MPD too large to parse — livesim2's lists every segment
	* since 1970. The registry keeps what it listed, and the next manifest that
	* parses is kept again, so one bad response stops the list only until the
	* player's next refresh.
	*/
	failed(source) {
		this.release(source, "failed");
	}
	/** Lets go of the kept manifest, where `source` is from its parser. */
	release(source, cause) {
		if (this.kept?.parser !== source.parser) return;
		this.kept = void 0;
		this.keptToken = void 0;
		this.schedule();
	}
	/**
	* Answers a registry miss with a parse for the present, where one can list
	* something new. The player keeps its own clock, synchronized with the same
	* time source, and asks for a segment the moment that clock says it exists
	* — which can be before the scheduled parse, held back by its margin, has
	* listed it. The request is the player's word that the segment exists, so
	* this parse has no margin.
	*
	* The parse is made only once the present has reached the list's next
	* change: before it, a parse lists nothing new. So a request a moment before
	* a boundary does not keep one a moment after it from being answered, and a
	* run of misses for URLs no manifest lists costs at most a parse per
	* boundary.
	*
	* While a failed parse waits for its retry, a miss makes no parse. The list
	* then stays as it was and its next change stays in the past, so each miss
	* would make a parse that fails again, in the player's request path; the
	* retry and its backoff are the only tries.
	*
	* @returns Whether it parsed.
	*/
	reparseForMiss() {
		const nextChangeAt = this.kept?.nextChangeAt;
		if (nextChangeAt === void 0 || this.clockSync.now() < nextChangeAt || this.parseFailing) return false;
		this.reevaluate(true);
		return true;
	}
	/** Forgets the kept manifest and the clock, for the next source. */
	reset() {
		this.clockSync.reset();
		this.kept = void 0;
		if (this.keptToken);
		this.keptToken = void 0;
		this.schedule();
		this.listedUntil = -1e400;
		this.retryDelay = CLOCK_RETRY_MS;
	}
	/**
	* Whether the last parse of the kept manifest failed, so a retry is
	* pending: a failure grows the wait past the first one, and a success sets
	* it back.
	*/
	get parseFailing() {
		return this.retryDelay > CLOCK_RETRY_MS;
	}
	/** Arms the one timer for the next change of the kept list. */
	schedule(retryDelay) {
		clearTimeout(this.timer);
		this.timer = void 0;
		if (this.timerToken);
		this.timerToken = void 0;
		const nextChangeAt = this.kept?.nextChangeAt;
		if (nextChangeAt === void 0) return;
		const delay = retryDelay ?? Math.max(MIN_CLOCK_REEVALUATION_MS, nextChangeAt - (this.clockSync.now() - AVAILABILITY_MARGIN_MS) + CLOCK_CHANGE_MARGIN_MS);
		this.timerToken = void 0;
		this.timer = setTimeout(() => {
			this.timer = void 0;
			this.timerToken = void 0;
			this.reevaluate();
		}, delay);
	}
	/**
	* Parses the kept manifest again for the present, as though the player had
	* fetched it again. The registry diffs the result like any refresh: segments
	* that became available are added, and those that left the window are
	* removed.
	*/
	reevaluate(promptedByPlayer = false) {
		const manifest = this.kept;
		if (!manifest) return;
		if (this.reparse(manifest, this.listingTime(promptedByPlayer))) return;
		this.schedule(this.retryDelay);
		this.retryDelay = Math.min(this.retryDelay * 2, MAX_CLOCK_RETRY_MS);
	}
};
// src/manifest/registry.ts
/** The name the MPD's segments outside any stream are kept under. */
var MPD_KEY = "MPD";
function nonStreamSegmentsOf(locations) {
	const ranges = /* @__PURE__ */ new Set();
	const files = /* @__PURE__ */ new Set();
	for (const { url, byteRange } of locations) if (byteRange) ranges.add(segmentKey(url, byteRange));
	else files.add(normalizeUrl(url));
	return {
		ranges,
		files
	};
}
var ManifestRegistry = class {
	segmentFilter;
	streams = /* @__PURE__ */ new Map();
	logger = (0, import_browser.default)("p2pml-core:registry");
	/**
	* @param segmentFilter - Decides whether a segment is shared, each time a
	* manifest lists it; a segment it keeps off P2P is passed through. The core
	* passes the stream type's `segmentFilter`.
	*/
	constructor(segmentFilter) {
		this.segmentFilter = segmentFilter;
	}
	/**
	* Playlists a master named as carrying no video or audio — subtitle
	* renditions, I-frame playlists — by URL with the query stripped. A media
	* playlist arriving at one is not a stream; see `resolveStreamKey`.
	*/
	excludedPlaylists = /* @__PURE__ */ new Set();
	/**
	* The segments the manifests list outside any stream, by segment key, for
	* each manifest that lists them: an HLS playlist that is no stream under
	* its URL with the query stripped, and the MPD under `MPD_KEY`, since a
	* core plays one presentation. Each parse replaces its manifest's set, so
	* a live list keeps to its window.
	*/
	nonStreamSegments = /* @__PURE__ */ new Map();
	getStreams() {
		return Array.from(this.streams.values());
	}
	hasStreams() {
		return this.streams.size > 0;
	}
	getStream(key) {
		return this.streams.get(key);
	}
	/** Every stream as it now stands, for a caller that needs the whole picture. */
	describeAll() {
		return this.getStreams().map(describe);
	}
	/**
	* Applies one parsed manifest. Idempotent: re-applying an unchanged
	* manifest changes nothing and reports no updates.
	*
	* @param text - The manifest as fetched, which a `streamIdBuilder` reads
	* for a stream this manifest declares.
	*/
	apply(manifest, text = "") {
		const updates = [];
		const ignored = [];
		for (const url of manifest.excludedPlaylists ?? []) this.excludedPlaylists.add(stripQuery(url));
		if (manifest.nonStreamSegments) this.nonStreamSegments.set(MPD_KEY, nonStreamSegmentsOf(manifest.nonStreamSegments));
		let declaration;
		const declarationOf = () => declaration ??= {
			url: manifest.requestedUrl ?? manifest.url,
			text,
			streams: manifest.streams.map((s) => ({
				runtimeId: s.key,
				streamType: s.type,
				defaultStreamId: s.streamId ?? s.type,
				index: s.index,
				properties: s.properties
			}))
		};
		for (const parsed of manifest.streams) {
			const key = this.resolveStreamKey(parsed, manifest);
			if (key === void 0) {
				ignored.push(parsed.key);
				this.nonStreamSegments.set(stripQuery(parsed.key), nonStreamSegmentsOf([...parsed.segments ?? [], ...parsed.initSegments ?? []]));
				continue;
			}
			const stream = this.upsertStream(key, parsed, declarationOf);
			if (!parsed.segments) {
				if (stream.indexSource.kind === "external") updates.push(describe(stream));
				continue;
			}
			updates.push(this.applySegments(stream, parsed.segments, manifest.protocol));
		}
		return {
			updates,
			ignored
		};
	}
	/**
	* Whether this key is the initialization segment of a registered stream.
	*
	* Asked rather than remembered: an initialization segment rotates on a
	* discontinuity, a new period or an ad break, and the registry holds the
	* one a stream currently declares. A core that instead kept every key it
	* had ever seen would grow for the life of a live session and go on
	* recognising URLs no stream declares any more.
	*/
	isInitSegment(key) {
		for (const stream of this.streams.values()) for (const initSegment of stream.initSegments) if (segmentKey(initSegment.url, initSegment.byteRange) === key) return true;
		return false;
	}
	/**
	* Whether this key is a segment the core recognises and does not share,
	* so that a request for it passes through without a registry miss, like
	* one for an initialization segment. Three kinds: a segment a manifest lists
	* outside any stream — of a subtitle or I-frame playlist, or of a DASH text
	* AdaptationSet or trick-mode Representation — a DASH segment of a stream
	* that is too short for an ID of its own (`sharesId`), and a segment the
	* `segmentFilter` keeps off P2P. See specs/manifest-registry.md.
	*/
	isPassThroughSegment(key) {
		const file = fileOfSegmentKey(key);
		for (const { ranges, files } of this.nonStreamSegments.values()) if (ranges.has(key) || files.has(file)) return true;
		for (const stream of this.streams.values()) if (stream.unshared.has(key) || stream.segments.get(key)?.shared === false) return true;
		return false;
	}
	/** Streams whose external index a request for this URL and range would fetch. */
	streamsAwaitingIndex(url, byteRange) {
		const wanted = normalizeUrl(url);
		const result = [];
		for (const stream of this.streams.values()) {
			const source = stream.indexSource;
			if (source.kind !== "external") continue;
			if (normalizeUrl(source.url) !== wanted) continue;
			if (!rangeCovers(byteRange, source.byteRange)) continue;
			result.push(stream);
		}
		return result;
	}
	/**
	* Lays a stream's segments out from its `sidx` box the way ISO BMFF defines
	* it, which is the layout the player requests: the first subsegment starts
	* `firstOffset` bytes after the end of the `sidx` box itself — not after the
	* declared index range, which may hold further boxes — and the rest follow
	* each other. Presentation time accumulates from the period start in the
	* box's timescale. References to further index boxes are not followed.
	*/
	resolveExternalIndex(url, byteRange, sidx) {
		const updates = [];
		for (const stream of this.streamsAwaitingIndex(url, byteRange)) {
			const source = stream.indexSource;
			if (source.kind !== "external") continue;
			const segments = [];
			let start = (byteRange?.start ?? 0) + sidx.boxOffset + sidx.boxSize + sidx.firstOffset;
			let presentationTime = source.periodStart;
			const dash = { periodStart: source.periodStart };
			for (const reference of sidx.references) {
				const duration = reference.subsegmentDuration / sidx.timescale;
				if (reference.referenceType === 1) {
					start += reference.referencedSize;
					presentationTime += duration;
					continue;
				}
				segments.push({
					url: source.url,
					byteRange: {
						start,
						end: start + reference.referencedSize - 1
					},
					duration,
					sequence: segments.length,
					presentationTime,
					dash
				});
				start += reference.referencedSize;
				presentationTime += duration;
			}
			const mutable = this.streams.get(stream.key);
			if (!mutable) continue;
			updates.push(this.applySegments(mutable, segments, "dash"));
		}
		return updates;
	}
	upsertStream(key, parsed, declarationOf) {
		const existing = this.streams.get(key);
		const carriesIdentity = !existing;
		const declared = parsed.streamId !== void 0;
		const declaration = carriesIdentity && declared ? declarationOf() : void 0;
		const stream = {
			key,
			type: existing?.type ?? parsed.type,
			properties: carriesIdentity ? parsed.properties : existing.properties,
			streamId: carriesIdentity ? parsed.streamId ?? parsed.type : existing.streamId,
			index: carriesIdentity ? parsed.index : existing.index,
			manifest: carriesIdentity ? declaration : existing.manifest,
			identified: carriesIdentity ? declared : existing.identified,
			indexSource: parsed.indexSource,
			initSegments: parsed.initSegments?.length ? parsed.initSegments : existing?.initSegments ?? [],
			isLive: parsed.isLive ?? existing?.isLive,
			declaredWindow: parsed.segments ? parsed.declaredWindow : existing?.declaredWindow,
			segments: existing?.segments ?? /* @__PURE__ */ new Map(),
			timeline: existing?.timeline ?? /* @__PURE__ */ new Map(),
			unshared: existing?.unshared ?? /* @__PURE__ */ new Set()
		};
		this.streams.set(key, stream);
		return stream;
	}
	/**
	* An HLS media playlist is matched to the stream its master declared by
	* URL, tolerating a differing query string (signed tokens rotate) and a
	* redirect (the master named what was asked for, not where the response
	* came from). No match means a media playlist loaded directly, which is a
	* single anonymous stream.
	*
	* A match by URL with the query stripped is taken only where one declared
	* stream matches: a master that tells its variants apart by query string
	* alone leaves every one of them matching, and attaching the playlist to
	* whichever came first would register one rendition's segments under
	* another's identity — peers would then serve the wrong bytes by sequence
	* number. The playlist is an anonymous stream instead, shared only if it is
	* alone of its type. An anonymous stream already registered at the same
	* stripped URL is that stream on its next load, whatever token it carries;
	* counted among the matches, it would make every load ambiguous and leave
	* a stream behind on each one.
	*
	* An unmatched playlist is known by what was asked for rather than by where
	* the response came from: a CDN that answers each request from somewhere
	* else would otherwise leave a new stream behind on every refresh.
	*
	* A media playlist a master named as a subtitle rendition or an I-frame
	* playlist is not a stream of this presentation, and resolves to no key:
	* registered anonymously, its WebVTT segments would answer segment lookups.
	* Only a playlist no stream claims by its exact URL — a master naming one
	* URL as both a variant and a subtitle is malformed, and the variant it
	* declared keeps it. Query aside, though, an excluded name is never matched
	* to a declared stream: the playlist could as well be the rendition's, and
	* attaching it would put WebVTT segments under a video stream's identity.
	* That ignores a variant's own refresh under a rotated token too, for the
	* one master that tells its variant from its subtitles by query alone.
	*/
	resolveStreamKey(parsed, manifest) {
		if (this.streams.has(parsed.key)) return parsed.key;
		if (manifest.protocol !== "hls") return parsed.key;
		if (!parsed.segments) return this.resolveDeclaredKey(parsed, manifest);
		const requested = parsed.key === manifest.url ? manifest.requestedUrl : void 0;
		if (requested !== void 0 && this.streams.has(requested)) return requested;
		const names = [parsed.key, requested].filter((name) => name !== void 0).map(stripQuery);
		for (const wanted of names) {
			if (this.excludedPlaylists.has(wanted)) continue;
			const declared = [];
			let anonymous;
			for (const [key, stream] of this.streams) {
				if (stripQuery(key) !== wanted) continue;
				if (stream.identified) declared.push(key);
				else anonymous ??= key;
			}
			if (declared.length === 1) return declared[0];
			if (anonymous !== void 0) return anonymous;
		}
		if (names.some((name) => this.excludedPlaylists.has(name))) return;
		return requested ?? parsed.key;
	}
	/**
	* A stream a master declares under a URL a registered stream already has,
	* query aside, is that stream: a media playlist loaded first under one
	* token and named by the master under another, or a master re-fetched
	* with its playlist tokens rotated. Registered beside it, the master's
	* stream would take the playlist's next refresh and leave the first behind
	* with a stale segment set and no P2P. Only a sole such stream, and only
	* where the master declares one stream at that URL: a master telling its
	* variants apart by query alone cannot say which of them a stream was. An
	* identified stream keeps the identity its first master gave it.
	*/
	resolveDeclaredKey(parsed, manifest) {
		const wanted = stripQuery(parsed.key);
		if (manifest.streams.filter((s) => stripQuery(s.key) === wanted).length !== 1) return parsed.key;
		let match;
		for (const key of this.streams.keys()) {
			if (stripQuery(key) !== wanted) continue;
			if (match !== void 0) return parsed.key;
			match = key;
		}
		return match ?? parsed.key;
	}
	applySegments(stream, segments = [], protocol) {
		const next = /* @__PURE__ */ new Map();
		const unshared = /* @__PURE__ */ new Set();
		const times = this.layoutTimeline(stream, segments, protocol);
		segments.forEach((s, i) => {
			const key = segmentKey(s.url, s.byteRange);
			if (protocol === "dash" && !sharesId(s)) {
				if (!stream.unshared.has(key) && !unshared.has(key));
				unshared.add(key);
				next.delete(key);
				return;
			}
			if (unshared.has(key)) return;
			const startTime = times[i];
			const endTime = startTime + s.duration;
			const listedOff = next.get(key)?.shared === false;
			const noted = listedOff || stream.segments.get(key)?.shared === false;
			const passes = this.passesFilter(stream, s, noted, startTime, endTime);
			next.set(key, {
				key,
				url: s.url,
				byteRange: s.byteRange,
				externalId: externalIdOf(s, protocol),
				startTime,
				endTime,
				shared: passes && !listedOff
			});
		});
		let added = 0;
		let removed = 0;
		for (const key of stream.segments.keys()) if (!next.has(key)) {
			stream.segments.delete(key);
			removed++;
		}
		for (const [key, segment] of next) {
			if (!stream.segments.has(key)) added++;
			stream.segments.set(key, segment);
		}
		stream.unshared = unshared;
		return {
			...describe(stream),
			added,
			removed
		};
	}
	/**
	* Whether the integrator's filter lets a segment be shared. It is asked
	* each time a manifest lists the segment, and decides from the segment
	* alone. A throw keeps the segment off P2P: a bug in the filter must not
	* stop the manifest from being read. The counters and the log note a
	* segment once, when it first goes off P2P.
	*/
	passesFilter(stream, s, noted, startTime, endTime) {
		if (!this.segmentFilter) return true;
		try {
			const shared = this.segmentFilter({
				streamType: stream.type,
				runtimeId: stream.key,
				url: s.url,
				byteRange: s.byteRange,
				startTime,
				endTime,
				hls: s.hls,
				dash: s.dash
			});
			if (!shared && !noted);
			return shared;
		} catch (error) {
			if (!noted) this.logger("segmentFilter failed for %s: %O", s.url, error);
			return false;
		}
	}
	/**
	* Start times that mean the same thing across refreshes.
	*
	* - DASH: presentation time, already stable.
	* - HLS with `EXT-X-PROGRAM-DATE-TIME`: the tokenizer extrapolates it to
	*   every segment; wall-clock seconds are the timeline.
	* - HLS without it: anchor on media sequence. Lay out from a sequence
	*   number already placed; if none overlaps, continue from the last known
	*   end, or start at zero. The zero point never leaves the core.
	*/
	layoutTimeline(stream, segments, protocol) {
		if (protocol === "dash") return segments.map((s) => s.presentationTime ?? 0);
		const { timeline } = stream;
		const dates = segments.map((s) => s.programDateTime);
		if (dates.every((date) => date !== void 0)) {
			const times = dates.map((date) => date / 1e3);
			this.remember(stream, segments, times);
			return times;
		}
		const anchorIndex = segments.findIndex((s) => timeline.has(s.sequence));
		const times = new Array(segments.length);
		if (anchorIndex === -1) {
			let start = 0;
			if (timeline.size) {
				const lastSequence = Math.max(...timeline.keys());
				start = (timeline.get(lastSequence) ?? 0) + (this.durationOf(stream, lastSequence) ?? 0);
			}
			for (let i = 0; i < segments.length; i++) {
				times[i] = start;
				start += segments[i].duration;
			}
		} else {
			times[anchorIndex] = timeline.get(segments[anchorIndex].sequence) ?? 0;
			for (let i = anchorIndex + 1; i < segments.length; i++) times[i] = times[i - 1] + segments[i - 1].duration;
			for (let i = anchorIndex - 1; i >= 0; i--) times[i] = times[i + 1] - segments[i].duration;
		}
		this.remember(stream, segments, times);
		return times;
	}
	/** Records where each sequence number sits, for the next refresh to anchor on. */
	remember(stream, segments, times) {
		if (segments.length === 0) return;
		const { timeline } = stream;
		segments.forEach((s, i) => timeline.set(s.sequence, times[i]));
		if (timeline.size > segments.length * 4) {
			const keep = new Set(segments.map((s) => s.sequence));
			for (const sequence of timeline.keys()) if (!keep.has(sequence)) timeline.delete(sequence);
		}
	}
	durationOf(stream, sequence) {
		for (const segment of stream.segments.values()) if (segment.externalId === sequence) return segment.endTime - segment.startTime;
	}
};
function externalIdOf(s, protocol) {
	return protocol === "dash" ? dashUnitOf(s.presentationTime ?? 0) : s.sequence;
}
/**
* A presentation time in the 100 ms units of a DASH segment ID, rounded:
* the one rounding both the ID and `sharesId` use, which the uniqueness of
* the IDs rests on. `margin`, in units, is taken off before rounding.
*/
function dashUnitOf(seconds, margin = 0) {
	return Math.round(seconds * 10 - margin);
}
/**
* How far past a unit boundary, in 100 ms units, a segment's end must be for
* the next segment's start to round above it: 0.1 ms. The parser computes
* each start on its own, as `periodStart + t / timescale`, so the next start
* and this end can differ in their last bits, and at a `.5` boundary round
* to different units. That difference is below 1e-5 units even at epoch-scale
* live times.
*/
var UNIT_BOUNDARY_MARGIN = .001;
/**
* Whether a DASH segment has an ID no other segment of its stream can have:
* its end is clearly in a later 100 ms unit than its start. A segment that
* starts and ends in one unit has the ID of the segment after it. Such a
* segment is usually shorter than 100 ms, at an ad splice or a period end,
* but the rule reads the units, not the duration. The store and the peers
* know a segment by its ID, so they would give one segment for the other.
* Each peer decides from the segment alone, so every peer leaves out the same
* ones. See specs/segment-identity.md.
*/
function sharesId(s) {
	if (!Number.isFinite(s.duration)) return true;
	const start = s.presentationTime ?? 0;
	return dashUnitOf(start + s.duration, UNIT_BOUNDARY_MARGIN) > dashUnitOf(start);
}
/** A stream's current state, with nothing added or removed. */
function describe(stream) {
	let start = 1e400;
	let end = -1e400;
	for (const segment of stream.segments.values()) {
		start = Math.min(start, segment.startTime);
		end = Math.max(end, segment.endTime);
	}
	const segmentCount = stream.segments.size;
	return {
		streamKey: stream.key,
		type: stream.type,
		isLive: stream.isLive === true,
		start: segmentCount ? start : 0,
		end: segmentCount ? end : 0,
		segmentCount,
		declaredWindow: stream.declaredWindow,
		added: 0,
		removed: 0
	};
}
// src/utils/hash.ts
function sha1(str) {
	const bytes = utf8ToUintArray(str);
	const words = [];
	const msgLen = bytes.length * 8;
	for (let i = 0; i < bytes.length; i++) words[i >> 2] |= (bytes[i] & 255) << 24 - i % 4 * 8;
	words[msgLen >> 5] |= 128 << 24 - msgLen % 32;
	words[(msgLen + 64 >> 9 << 4) + 15] = msgLen;
	let h0 = 0x67452301;
	let h1 = 0xefcdab89;
	let h2 = 0x98badcfe;
	let h3 = 271733878;
	let h4 = 0xc3d2e1f0;
	const w = [];
	for (let i = 0; i < words.length; i += 16) {
		const a = h0, b = h1, c = h2, d = h3, e = h4;
		for (let j = 0; j < 80; j++) {
			if (j < 16) w[j] = words[i + j] | 0;
			else {
				const n = w[j - 3] ^ w[j - 8] ^ w[j - 14] ^ w[j - 16];
				w[j] = n << 1 | n >>> 31;
			}
			let f;
			if (j < 20) f = (h1 & h2 | ~h1 & h3) + 0x5a827999;
			else if (j < 40) f = (h1 ^ h2 ^ h3) + 0x6ed9eba1;
			else if (j < 60) f = (h1 & h2 | h1 & h3 | h2 & h3) - 0x70e44324;
			else f = (h1 ^ h2 ^ h3) - 899497514;
			const t = (h0 << 5 | h0 >>> 27) + h4 + (w[j] >>> 0) + f | 0;
			h4 = h3;
			h3 = h2;
			h2 = h1 << 30 | h1 >>> 2;
			h1 = h0;
			h0 = t;
		}
		h0 = h0 + a | 0;
		h1 = h1 + b | 0;
		h2 = h2 + c | 0;
		h3 = h3 + d | 0;
		h4 = h4 + e | 0;
	}
	let bin = "";
	const wordsOut = [
		h0,
		h1,
		h2,
		h3,
		h4
	];
	for (let i = 0; i < 20; i++) {
		const shift = 24 - i % 4 * 8;
		const word = wordsOut[i >> 2];
		bin += String.fromCharCode(word >>> shift & 255);
	}
	return bin;
}
// src/stream-identity.ts
/**
* Version of the peer swarm protocol. Included in every stream swarm ID, so peers
* with incompatible protocols never join the same swarm.
*
* Changing how a stream ID or a segment ID is derived in any way requires
* bumping this version. See specs/segment-identity.md.
*/
var PEER_PROTOCOL_VERSION = "v3";
/**
* Builds a stream swarm ID: the pre-hash string that names a stream's P2P
* swarm. Its hash is the infohash announced to trackers (see
* {@link computeInfoHash}).
*
* The `streamId` tells the stream from the content's other streams. By
* default the core derives it from the manifest — for HLS the stream's type
* and its index among the master's streams of that type (`main0`,
* `secondary1`), for DASH the type and the Representation `@id`
* (`main-video-720`) — or a `streamIdBuilder` returns it. See
* specs/segment-identity.md.
*
* Environment-agnostic: run it on a server (Node.js 16+) to predict the swarm
* ID, and with {@link computeInfoHash} the infohash, that a client announces.
*/
function buildStreamSwarmId(swarmId, streamId) {
	return `v3-${swarmId}-${streamId}`;
}
/**
* Computes the infohash announced to trackers for the given stream swarm ID.
*
* A BitTorrent tracker `infoHash` MUST be exactly 20 bytes.
* We take 15 bytes of the binary SHA-1 and encode it to Base64.
* This produces exactly a 20-character ASCII string (no padding).
* Note: this is a 20-byte ASCII representation, not a standard
* 20-byte binary SHA-1 infoHash.
*
* This function is environment-agnostic: use it on a server (Node.js 16+) to
* compute the infohashes to allowlist on a private tracker.
*/
function computeInfoHash(streamSwarmId) {
	return btoa(sha1(streamSwarmId).slice(0, 15));
}
// src/source-naming.ts
/**
* What names the swarms of the source playing: the URL its first manifest
* came from, or one the integration gave, and what each `swarmId` function
* returned for it. `reset()` forgets it all for the next source. See
* specs/segment-identity.md.
*/
var SourceNaming = class {
	/** The URL that names the source, with its query; the name drops it. */
	requestedUrl;
	/** What each `swarmId` function returned for the source playing. */
	swarmIds = /* @__PURE__ */ new Map();
	/** Names the source by a URL the integration gives; its query is dropped. */
	nameBy(url) {
		this.requestedUrl = url;
	}
	/** Names the source by its first manifest, unless it is named already. */
	noteFirstManifest(url) {
		this.requestedUrl ??= url;
	}
	/**
	* The identity of a stream the registry holds, from its stream type's
	* config. Throws where the stream cannot be named: no swarm name, or a
	* `swarmId` function or `streamIdBuilder` that gave no usable ID.
	*/
	identify(stream, properties, config) {
		const { requestedUrl } = this;
		const configured = config.swarmId;
		let swarmId;
		if (typeof configured !== "function") swarmId = configured ?? (requestedUrl === void 0 ? void 0 : stripQuery(requestedUrl));
		else if (requestedUrl !== void 0) {
			swarmId = this.swarmIds.get(configured);
			if (swarmId === void 0) {
				swarmId = configured({
					manifestUrl: stripQuery(requestedUrl),
					requestedUrl
				});
				if (swarmId === "") throw new Error("swarmId must return a non-empty string");
				this.swarmIds.set(configured, swarmId);
			}
		}
		if (swarmId === void 0) throw new Error("Failed to register stream: no swarmId is configured and no manifest has named the swarm.");
		let { streamId } = stream;
		if (config.streamIdBuilder) {
			const customStreamId = config.streamIdBuilder({
				swarmId,
				runtimeId: stream.key,
				streamType: stream.type,
				properties,
				defaultStreamId: stream.streamId,
				index: stream.index,
				manifest: stream.manifest
			});
			if (customStreamId !== void 0) {
				if (typeof customStreamId !== "string" || customStreamId === "") throw new Error("streamIdBuilder must return a non-empty string or undefined");
				streamId = customStreamId;
			}
		}
		const streamSwarmId = buildStreamSwarmId(swarmId, streamId);
		return {
			swarmId,
			streamId,
			streamSwarmId,
			infoHash: computeInfoHash(streamSwarmId)
		};
	}
	reset() {
		this.requestedUrl = void 0;
		this.swarmIds.clear();
	}
};
// src/presentation.ts
/**
* What the source playing consists of: the manifests the player handed over,
* parsed into the registry, and the streams registered from it, with their
* identity and the segments they share. It takes in manifests and segment
* indexes, re-parses a manifest whose segment list follows from the clock,
* names the source's swarms, and keeps the streams in step with the
* registry; `Core` serves requests from what it holds. See
* specs/manifest-registry.md and specs/segment-identity.md.
*/
var Presentation = class {
	manifestParsers;
	configs;
	hooks;
	/** Registered streams, keyed by the manifest-derived stream key. */
	streams = /* @__PURE__ */ new Map();
	/** Whether the source is live, and where its live window places a player. */
	streamDetails = {
		isLive: false,
		liveTarget: void 0
	};
	/** What names the swarms of the source playing. */
	naming = new SourceNaming();
	/** Stream keys whose registration failed; reported once, then left alone. */
	failedStreamKeys = /* @__PURE__ */ new Set();
	unshareableLogged = /* @__PURE__ */ new Set();
	manifestRegistry;
	logger = (0, import_browser.default)("p2pml-core:core");
	manifestLogger = (0, import_browser.default)("p2pml-core:manifest");
	/**
	* The presentation's manifest when its segment list follows from the
	* clock, parsed again as time passes. It decides when; this parses.
	*/
	clockedManifest = new ClockedManifest((source, now) => this.reapplyManifest(source, now));
	/**
	* @param manifestParsers - Kept as given: parsers are capabilities, not
	* tunables, so they stay outside the merged config, are never deep-copied,
	* and are not surfaced by `getConfig()`.
	* @param configs - The stream configs, by reference: a dynamic config
	* update changes them in place.
	*/
	constructor(manifestParsers, configs, hooks) {
		this.manifestParsers = manifestParsers;
		this.configs = configs;
		this.hooks = hooks;
		this.manifestRegistry = this.createManifestRegistry();
	}
	/** See `Core.processManifest`. */
	processManifest(manifest) {
		const text = typeof manifest.data === "string" ? manifest.data : new TextDecoder().decode(manifest.data);
		const parser = manifest.protocol ? this.manifestParsers.find((p) => p.protocol === manifest.protocol) : this.manifestParsers.find((p) => p.canParse(text));
		if (!parser) {
			this.manifestLogger("no parser for manifest %s", manifest.url);
			return;
		}
		const { requestedUrl } = manifest;
		const source = {
			parser,
			text,
			url: manifest.url,
			requestedUrl,
			receivedAt: Date.now()
		};
		const applied = this.applyManifest(source);
		if (!applied) {
			this.clockedManifest.failed(source);
			return;
		}
		if (this.manifestRegistry.hasStreams()) this.naming.noteFirstManifest(requestedUrl ?? manifest.url);
		this.syncStreamsFromRegistry();
		this.logRegistryUpdates(manifest.url, applied.updates, applied.ignored);
		return summarize(applied.updates);
	}
	/** See `Core.processSegmentIndex`. */
	processSegmentIndex(index) {
		let sidx;
		for (const parser of this.manifestParsers) if (parser.parseSegmentIndex) {
			try {
				sidx = parser.parseSegmentIndex(index.data);
			} catch (error) {
				this.manifestLogger("failed to read the index fetched from %s: %O", index.url, error);
				return;
			}
			break;
		}
		if (!sidx) {
			this.manifestLogger("no sidx box in the index fetched from %s", index.url);
			return;
		}
		const updates = this.manifestRegistry.resolveExternalIndex(index.url, index.byteRange, sidx);
		if (!updates.length) {
			this.manifestLogger("no stream awaits an index at %s", index.url);
			return;
		}
		this.syncStreamsFromRegistry();
		this.logRegistryUpdates(index.url, updates);
		return summarize(this.manifestRegistry.describeAll());
	}
	/** See `Core.isSegmentIndex`. */
	isSegmentIndex(url, byteRange) {
		return this.manifestRegistry.streamsAwaitingIndex(url, byteRange).length > 0;
	}
	/** See `Core.hasSegment`. */
	hasSegment(url, byteRange) {
		return !!getSegmentFromStreamsMap(this.streams, segmentKey(url, byteRange));
	}
	/** See `Core.getStream`. */
	getStream(streamRuntimeId) {
		const stream = this.streams.get(streamRuntimeId);
		return stream && this.toStreamSnapshot(stream);
	}
	/** See `Core.getStreams`. */
	getStreams() {
		return Array.from(this.streams.values(), (stream) => this.toStreamSnapshot(stream));
	}
	/**
	* Whether the registry recognises a key it does not share: an
	* initialization segment, or a segment it passes through. A request for
	* one is no registry miss.
	*/
	isRecognised(key) {
		return this.manifestRegistry.isInitSegment(key) || this.manifestRegistry.isPassThroughSegment(key);
	}
	/** Names the source by a URL the integration gives. */
	nameBy(url) {
		this.naming.nameBy(url);
	}
	/**
	* Readies this for the next source: the registry, the clocked manifest,
	* the streams, the swarm name and the live state are all forgotten.
	*/
	reset() {
		this.manifestRegistry = this.createManifestRegistry();
		this.clockedManifest.reset();
		this.streams.clear();
		this.failedStreamKeys.clear();
		this.unshareableLogged.clear();
		this.naming.reset();
		this.streamDetails = {
			isLive: false,
			liveTarget: void 0
		};
	}
	/**
	* Parses a manifest on the synchronized clock and applies it to the
	* registry. A manifest whose segment list follows from the clock is kept, to
	* be parsed again as time passes; see `ClockedManifest`.
	*
	* @param now - The moment a clock-based segment list is computed for.
	* @returns The registry's account of the change, or `undefined` when the
	* manifest failed to parse, which leaves the registry as it was.
	*/
	applyManifest(source, now = this.clockedManifest.listingTime()) {
		const { parser, text, url, requestedUrl } = source;
		let parsed;
		let applied;
		try {
			parsed = parser.parse(text, url, { now });
			applied = this.manifestRegistry.apply(requestedUrl !== void 0 && requestedUrl !== url ? {
				...parsed,
				requestedUrl
			} : parsed, this.configs.main.streamIdBuilder || this.configs.secondary.streamIdBuilder ? text : void 0);
		} catch (error) {
			this.manifestLogger("failed to parse %s: %O", url, error);
			return;
		}
		this.clockedManifest.track(source, parsed.clock);
		return applied;
	}
	/**
	* Parses a kept clock-based manifest again for `now`, as though the player
	* had fetched it again, and brings the streams up to date with it.
	*
	* @returns Whether the parse succeeded.
	*/
	reapplyManifest(source, now) {
		const applied = this.applyManifest(source, now);
		if (!applied) return false;
		this.syncStreamsFromRegistry();
		this.logRegistryUpdates(source.url, applied.updates, applied.ignored);
		return true;
	}
	/**
	* The segment a player's request is for. A miss under a clock-based list is
	* answered with a parse for the present before it counts, where one can list
	* something new; see `ClockedManifest.reparseForMiss`.
	*/
	findSegment(key) {
		const segment = getSegmentFromStreamsMap(this.streams, key);
		if (segment || this.isRecognised(key) || !this.clockedManifest.reparseForMiss()) return segment;
		return getSegmentFromStreamsMap(this.streams, key);
	}
	logRegistryUpdates(url, updates, ignored = []) {
		if (!this.manifestLogger.enabled) return;
		if (ignored.length) {
			this.manifestLogger("%s — not a stream of this presentation by the master's word; ignored", url);
			return;
		}
		const changed = updates.filter((u) => u.added || u.removed);
		this.manifestLogger("%s — %d streams registered, %s", url, this.streams.size, changed.length ? changed.map((u) => `${u.streamKey}: +${u.added} -${u.removed}`).join(", ") : "no segment changes");
	}
	/**
	* Makes the registered streams mirror the manifest registry: registers
	* streams the registry has and `streams` does not, and diffs every stream's
	* segments by URL key. A stream whose registration failed is skipped.
	*/
	syncStreamsFromRegistry() {
		let isLive = false;
		const liveStreams = [];
		for (const registryStream of this.manifestRegistry.getStreams()) {
			if (registryStream.isLive === true) {
				isLive = true;
				liveStreams.push({
					type: registryStream.type,
					target: liveDelayForSegments(registryStream.segments.values(), registryStream.declaredWindow)
				});
			}
			let stream = this.streams.get(registryStream.key);
			if (!stream) {
				if (this.failedStreamKeys.has(registryStream.key)) continue;
				stream = this.registerStream(registryStream);
				if (!stream) continue;
			}
			this.syncSegments(stream, registryStream);
		}
		this.streamDetails.isLive = isLive;
		this.streamDetails.liveTarget = pickLiveTarget(liveStreams);
	}
	syncSegments(stream, registryStream) {
		let changed = false;
		const left = /* @__PURE__ */ new Set();
		for (const [key, segment] of stream.segments) if (!registryStream.segments.get(key)?.shared) {
			stream.segments.delete(key);
			left.add(segment.externalId);
			changed = true;
		}
		for (const [key, segment] of registryStream.segments) {
			if (!segment.shared) continue;
			left.delete(segment.externalId);
			if (stream.segments.has(key)) continue;
			stream.segments.set(key, {
				runtimeId: key,
				externalId: segment.externalId,
				url: segment.url,
				byteRange: segment.byteRange,
				startTime: segment.startTime,
				endTime: segment.endTime,
				stream
			});
			changed = true;
		}
		if (left.size) this.hooks.onSegmentsLeft(stream, [...left]);
		if (!changed) return;
		this.hooks.onSegmentsChanged(stream);
	}
	/**
	* Builds a detached snapshot of a registered stream: its identity and
	* integration-specific fields without the internal segments registry.
	* Everything the core hands out — event payloads and getters — is a
	* snapshot, so consumers can never reach or retain core state.
	*/
	toStreamSnapshot(stream) {
		const { segments, ...snapshot } = stream;
		return snapshot;
	}
	/**
	* Registers a stream the manifest registry produced, computing its identity
	* (`swarmId`, `streamId`, `streamSwarmId`, `infoHash`) exactly once.
	*
	* Never throws: a stream that fails to register (an invalid custom stream
	* ID) stays unknown to the core — its segments load
	* through the player's default path without P2P — and the failure is
	* reported once via the `onStreamRegistrationError` event.
	*/
	registerStream(registryStream) {
		const properties = Object.freeze({ ...registryStream.properties });
		try {
			return this.addStream(registryStream, properties);
		} catch (error) {
			this.failedStreamKeys.add(registryStream.key);
			this.logger("failed to register stream %s: %O", registryStream.key, error);
			this.hooks.onStreamRegistrationError({
				runtimeId: registryStream.key,
				streamType: registryStream.type,
				properties,
				error: error instanceof Error ? error : new Error(String(error))
			});
			return;
		}
	}
	addStream(stream, properties) {
		const config = stream.type === "main" ? this.configs.main : this.configs.secondary;
		const registeredStream = {
			runtimeId: stream.key,
			type: stream.type,
			properties,
			...this.naming.identify(stream, properties, config),
			segments: /* @__PURE__ */ new Map()
		};
		this.streams.set(stream.key, registeredStream);
		this.hooks.onStreamAdded({ stream: this.toStreamSnapshot(registeredStream) });
		return registeredStream;
	}
	/**
	* A stream no manifest identified carries the stream ID every unidentified
	* stream of its type carries — its type alone, `main` — so it is the same
	* swarm for all of them. That is right for a media playlist loaded on its
	* own, which is the whole stream: every viewer of that URL plays the same
	* bytes. It is wrong as soon as another stream of that type is registered
	* in the same swarm, which means a rendition whose media playlist the
	* registry could not match to the master that named it — a CDN that signs
	* its playlist URLs per response is enough. Peers would then exchange
	* segments of different renditions by number, so it is not shared.
	*/
	isShareable(stream) {
		if (this.manifestRegistry.getStream(stream.runtimeId)?.identified !== false) return true;
		for (const other of this.streams.values()) {
			if (other === stream) continue;
			if (other.type !== stream.type || other.swarmId !== stream.swarmId) continue;
			if (!this.unshareableLogged.has(stream.runtimeId)) {
				this.unshareableLogged.add(stream.runtimeId);
				this.logger("no manifest identified %s and it is not the only %s stream of its swarm; it loads without P2P", stream.runtimeId, stream.type);
			}
			return false;
		}
		return true;
	}
	/**
	* A registry that asks each stream type's `segmentFilter` whether a
	* segment is shared; with no filter configured, a registry that asks
	* nothing. `segmentFilter` cannot change at runtime.
	*/
	createManifestRegistry() {
		const main = this.configs.main.segmentFilter;
		const secondary = this.configs.secondary.segmentFilter;
		if (!main && !secondary) return new ManifestRegistry();
		return new ManifestRegistry((context) => {
			const filter = context.streamType === "main" ? main : secondary;
			return filter ? filter(context) : true;
		});
	}
};
function summarize(updates) {
	return { streams: updates.map((u) => ({
		key: u.streamKey,
		type: u.type,
		isLive: u.isLive,
		start: u.start,
		end: u.end,
		segmentCount: u.segmentCount,
		...u.declaredWindow === void 0 ? {} : { declaredWindow: u.declaredWindow }
	})) };
}
// src/segment-storage/utils.ts
var getStorageItemId = (streamId, segmentId) => `${streamId}|${segmentId}`;
var isAndroid = (userAgent) => /Android/i.test(userAgent);
var isIPadOrIPhone = (userAgent) => /iPad|iPhone/i.test(userAgent);
var isAndroidWebview = (userAgent) => /Android/i.test(userAgent) && (/; wv\)/i.test(userAgent) || !/Chrome|Firefox/i.test(userAgent));
// src/segment-storage/segment-memory-storage.ts
var BYTES_PER_MiB = 1048576;
/**
* How far behind the position a live stream's segments are kept: three of
* their own lengths, and never less than {@link LIVE_TRAILING_MIN_SECONDS}.
*
* Three segments is what peers need of each other. The position is where a
* player's buffer ends, and peers at one placement request within a second or
* two of each other on one stream, so a peer a little behind another still
* finds the segment it wants held rather than having to fetch it again.
*/
var LIVE_TRAILING_SEGMENTS = 3;
/**
* The floor under that window. On a stream of short segments three of them
* are a few seconds, less than peers' positions can differ by — a peer that
* started a little later, or stalled once — and a segment evicted early is
* one the peer behind fetches over HTTP instead. The few megabytes this keeps
* are nothing against a budget of gigabytes.
*/
var LIVE_TRAILING_MIN_SECONDS = 15;
var SegmentMemoryStorage = class SegmentMemoryStorage {
	userAgent = navigator.userAgent;
	segmentMemoryStorageLimit = 4096;
	currentStorageUsage = 0;
	cache = /* @__PURE__ */ new Map();
	logger;
	coreConfig;
	/**
	* The latest position of each stream type: the start of the segment its
	* player requested last. A segment is judged against its own type's
	* position, which is where its own queue starts. One position for both
	* would be the other stream's half the time: at the start of a live DASH
	* stream dash.js fills video 12–20 s ahead of audio, and every video
	* request evicted audio segments that the audio queue still prefetched, so
	* it fetched them again, hundreds of times a minute. A type that stops
	* requesting keeps its position; its loader stops fetching with it, so
	* what that keeps is only what it already held.
	*/
	positions = /* @__PURE__ */ new Map();
	/**
	* Whether the stream the player last asked a segment of is live, which is
	* what tells the retention rule to keep a trailing window. Undefined until
	* the first request, when there is no position to measure anything against
	* either.
	*/
	lastRequestedIsLive;
	segmentChangeCallback;
	/** Tells the probes of two storages on one page apart. */
	static probeSequence = 0;
	unprobe;
	constructor() {
		this.logger = (0, import_browser.default)("p2pml-core:segment-memory-storage");
		this.logger.color = "RebeccaPurple";
		this.unprobe = void 0;
	}
	async initialize(coreConfig, _mainStreamConfig, _secondaryStreamConfig) {
		this.coreConfig = coreConfig;
		this.setMemoryStorageLimit();
		this.logger("initialized");
	}
	onPlaybackUpdated(position, rate, streamType) {
		this.positions.set(streamType, {
			position,
			rate
		});
	}
	onSegmentRequested(_swarmId, _streamSwarmId, _segmentId, _startTime, _endTime, _streamType, isLiveStream) {
		this.lastRequestedIsLive = isLiveStream;
	}
	async storeSegment(_swarmId, streamSwarmId, segmentId, data, startTime, endTime, streamType, isLiveStream) {
		this.clear(isLiveStream, data.byteLength);
		const storageId = getStorageItemId(streamSwarmId, segmentId);
		const replaced = this.cache.get(storageId);
		if (replaced) this.decreaseStorageUsage(replaced.data.byteLength);
		this.cache.set(storageId, {
			data,
			segmentId,
			streamSwarmId,
			streamType,
			startTime,
			endTime
		});
		this.increaseStorageUsage(data.byteLength);
		this.logger(`add segment: ${segmentId} to ${streamSwarmId}`);
		if (!this.segmentChangeCallback) throw new Error("dispatchStorageUpdatedEvent is not set");
		this.segmentChangeCallback(streamSwarmId);
	}
	async getSegmentData(_swarmId, streamSwarmId, segmentId) {
		const segmentStorageId = getStorageItemId(streamSwarmId, segmentId);
		const dataItem = this.cache.get(segmentStorageId);
		if (dataItem === void 0) return void 0;
		return dataItem.data;
	}
	getUsage() {
		if (this.lastRequestedIsLive === void 0 || !this.positions.size) return {
			totalCapacity: this.segmentMemoryStorageLimit,
			usedCapacity: this.currentStorageUsage
		};
		const isLiveStream = this.lastRequestedIsLive;
		let calculatedUsedCapacity = 0;
		for (const segmentData of this.cache.values()) {
			if (!this.isRetained(segmentData, isLiveStream)) continue;
			calculatedUsedCapacity += segmentData.data.byteLength;
		}
		return {
			totalCapacity: this.segmentMemoryStorageLimit,
			usedCapacity: calculatedUsedCapacity / BYTES_PER_MiB
		};
	}
	/**
	* Drops segments their manifest stopped listing, whatever the position: no
	* request can reach them again. Without this, a paused live player's
	* storage would keep every segment that ends after its frozen position —
	* each new one its peers fetch with it — until the storage brake stopped it.
	*/
	onSegmentsRemoved(_swarmId, streamSwarmId, segmentIds) {
		let removed = false;
		for (const segmentId of segmentIds) {
			const storageId = getStorageItemId(streamSwarmId, segmentId);
			const item = this.cache.get(storageId);
			if (!item) continue;
			this.cache.delete(storageId);
			this.decreaseStorageUsage(item.data.byteLength);
			this.logger(`Removed segment ${segmentId} from stream ${streamSwarmId}: no longer in its manifest`);
			removed = true;
		}
		if (removed) this.sendUpdatesToAffectedStreams(/* @__PURE__ */ new Set([streamSwarmId]));
	}
	hasSegment(_swarmId, streamSwarmId, externalId) {
		const segmentStorageId = getStorageItemId(streamSwarmId, externalId);
		return this.cache.get(segmentStorageId) !== void 0;
	}
	getStoredSegmentIds(_swarmId, streamSwarmId) {
		const externalIds = [];
		for (const { segmentId, streamSwarmId: streamCacheId } of this.cache.values()) {
			if (streamCacheId !== streamSwarmId) continue;
			externalIds.push(segmentId);
		}
		return externalIds;
	}
	clear(isLiveStream, newSegmentSize) {
		if (!this.positions.size || !this.coreConfig) return;
		if (!this.isMemoryLimitReached(newSegmentSize) && !isLiveStream) return;
		const affectedStreams = /* @__PURE__ */ new Set();
		const sortedCache = Array.from(this.cache.values()).sort((a, b) => a.startTime - b.startTime);
		for (const segmentData of sortedCache) {
			const { streamSwarmId, segmentId, data } = segmentData;
			const storageId = getStorageItemId(streamSwarmId, segmentId);
			if (this.isRetained(segmentData, isLiveStream)) continue;
			this.cache.delete(storageId);
			affectedStreams.add(streamSwarmId);
			this.decreaseStorageUsage(data.byteLength);
			this.logger(`Removed segment ${segmentId} from stream ${streamSwarmId}`);
			if (!this.isMemoryLimitReached(newSegmentSize) && !isLiveStream) break;
		}
		this.sendUpdatesToAffectedStreams(affectedStreams);
	}
	isMemoryLimitReached(segmentByteLength) {
		return this.currentStorageUsage + segmentByteLength / BYTES_PER_MiB > this.segmentMemoryStorageLimit;
	}
	setSegmentChangeCallback(callback) {
		this.segmentChangeCallback = callback;
	}
	sendUpdatesToAffectedStreams(affectedStreams) {
		if (affectedStreams.size === 0) return;
		affectedStreams.forEach((stream) => {
			if (!this.segmentChangeCallback) throw new Error("dispatchStorageUpdatedEvent is not set");
			this.segmentChangeCallback(stream);
		});
	}
	/**
	* Whether the cache has to keep this segment: everything from the position
	* on — the start of the segment a player requested last — and on live a
	* trailing window as well, so a peer a little behind this one — or a viewer
	* who pauses or steps back — still finds it there. That window is the
	* segment's own length a few times over, under a floor in seconds, and
	* follows no configured value: the urgency threshold is sized for requests
	* and can be as short as a single segment.
	*
	* Eviction frees what this refuses to keep and `getUsage` reports what it
	* keeps as occupied, so the brake on prefetching is measured against the
	* same rule that decides what can be freed. Reporting only the bytes from
	* the position on would leave a live stream's retained trailing window
	* invisible: unfreeable capacity that the brake would treat as free.
	*/
	isRetained(segmentData, isLiveStream) {
		const { startTime, endTime, streamType } = segmentData;
		const position = this.positions.get(streamType)?.position;
		if (position === void 0 || position <= endTime) return true;
		if (!isLiveStream) return false;
		return position <= endTime + Math.max(LIVE_TRAILING_SEGMENTS * (endTime - startTime), LIVE_TRAILING_MIN_SECONDS);
	}
	increaseStorageUsage(segmentByteLength) {
		this.currentStorageUsage += segmentByteLength / BYTES_PER_MiB;
	}
	decreaseStorageUsage(segmentByteLength) {
		this.currentStorageUsage -= segmentByteLength / BYTES_PER_MiB;
	}
	setMemoryStorageLimit() {
		if (this.coreConfig?.segmentMemoryStorageLimit) {
			this.segmentMemoryStorageLimit = this.coreConfig.segmentMemoryStorageLimit;
			return;
		}
		if (isAndroidWebview(this.userAgent) || isIPadOrIPhone(this.userAgent)) this.segmentMemoryStorageLimit = 1024;
		else if (isAndroid(this.userAgent)) this.segmentMemoryStorageLimit = 2048;
	}
	destroy() {
		this.unprobe?.();
		this.cache.clear();
		this.segmentChangeCallback = void 0;
	}
};
// src/utils/peer.ts
var TRACKER_CLIENT_VERSION_PREFIX = `-PM${formatVersion("5.0.0")}-`;
var HASH_SYMBOLS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
var PEER_ID_LENGTH = 20;
function generatePeerId(trackerClientVersionPrefix) {
	const trackerClientId = [trackerClientVersionPrefix];
	const randomCharsCount = PEER_ID_LENGTH - trackerClientVersionPrefix.length;
	for (let i = 0; i < randomCharsCount; i++) trackerClientId.push(HASH_SYMBOLS[Math.floor(Math.random() * 62)]);
	return trackerClientId.join("");
}
function formatVersion(versionString) {
	const splittedVersion = versionString.split(".");
	return `${`00${splittedVersion[0]}`.slice(-2)}${`00${splittedVersion[1]}`.slice(-2)}`;
}
// src/core-config.ts
/**
* Config keys a major release renamed or removed, each with its counter and
* the reason it is ignored. The config merge keeps only known keys, so an old
* one would vanish without a word; a caller in plain JavaScript, or with a
* config object that is not a literal, gets no compile error for it. Each is
* reported instead, and never carried over: the meaning of a renamed key can
* change with it.
*/
var OBSOLETE_CONFIG_KEYS = {
	highDemandTimeWindow: {
		counter: "Config:renamed-key",
		reason: "it is renamed \"urgentBufferThreshold\", and its meaning changed. Choose a value for \"urgentBufferThreshold\""
	},
	streamSwarmIdBuilder: {
		counter: "Config:renamed-key",
		reason: "it is renamed \"streamIdBuilder\", which returns only the stream ID; the core adds the protocol version and the swarm ID. A prefix such as a tenant moves to the stream ID: streamIdBuilder: ({ defaultStreamId }) => `tenant-a-${defaultStreamId}`"
	},
	validateHTTPSegment: {
		counter: "Config:removed-key",
		reason: "it is removed. HTTP is trusted. A download that holds a peer's bytes is validated with validateP2PSegment, whichever source finishes it"
	}
};
/**
* Stream config keys that cannot change at runtime: stream identity, read
* once when a stream is registered, and the segment filter, read once when
* the registry is made.
*/
var STATIC_ONLY_KEYS = [
	"swarmId",
	"streamIdBuilder",
	"segmentFilter"
];
/** Default configuration for common core settings. */
var DEFAULT_COMMON_CORE_CONFIG = {
	segmentMemoryStorageLimit: void 0,
	customSegmentStorageFactory: void 0,
	trackerClientVersionPrefix: TRACKER_CLIENT_VERSION_PREFIX
};
/** Default configuration for stream settings. */
var DEFAULT_STREAM_CONFIG = {
	isP2PUploadDisabled: false,
	isP2PDisabled: false,
	simultaneousHttpDownloads: 2,
	simultaneousP2PDownloads: 3,
	urgentBufferThreshold: void 0,
	httpDownloadInitialTimeoutMs: 0,
	httpDownloadTimeWindow: 30,
	p2pDownloadTimeWindow: 6e3,
	webRtcMaxMessageSize: 65535,
	p2pNotReceivingBytesTimeoutMs: 2e3,
	p2pInactiveLoaderDestroyTimeoutMs: 3e4,
	httpNotReceivingBytesTimeoutMs: 3e3,
	httpFirstByteTimeoutMs: 1e4,
	httpErrorRetries: 3,
	p2pErrorRetries: 3,
	announceTrackers: [
		"wss://tracker.novage.com.ua",
		"wss://tracker.webtorrent.dev",
		"wss://tracker.openwebtorrent.com"
	],
	rtcConfig: { iceServers: [{ urls: "stun:stun.l.google.com:19302" }, { urls: "stun:global.stun.twilio.com:3478" }] },
	validateP2PSegment: void 0,
	httpRequestSetup: void 0,
	swarmId: void 0,
	streamIdBuilder: void 0,
	segmentFilter: void 0,
	p2pMaxPeers: 50,
	p2pChurnMaxPeersMultiplier: 1.5,
	p2pChurnCleanupIntervalMs: 3e4,
	p2pChurnGracePeriodMs: 15e3,
	webRtcOffersCount: 5,
	webRtcOfferTimeoutMs: 5e4,
	webRtcIceGatheringTimeoutMs: 5e3,
	webRtcConnectionTimeoutMs: 15e3
};
/**
* The three configs a core works from, each the defaults overridden by what
* the integrator passed: the top level, then the stream type's own object.
*/
function mergeCoreConfig(config) {
	const filteredConfig = filterUndefinedProps(config ?? {});
	return {
		common: mergeAndFilterConfig({
			defaultConfig: DEFAULT_COMMON_CORE_CONFIG,
			baseConfig: filteredConfig
		}),
		main: mergeAndFilterConfig({
			defaultConfig: DEFAULT_STREAM_CONFIG,
			baseConfig: filteredConfig,
			specificStreamConfig: filteredConfig.mainStream
		}),
		secondary: mergeAndFilterConfig({
			defaultConfig: DEFAULT_STREAM_CONFIG,
			baseConfig: filteredConfig,
			specificStreamConfig: filteredConfig.secondaryStream
		})
	};
}
/**
* Warns once for each renamed or removed key a config still names, at its
* top level or in `mainStream` or `secondaryStream`: the key is ignored.
* For a renamed key the integrator has to choose a value for the new one;
* for a removed one, the warning says what replaces it.
*/
function reportObsoleteConfigKeys(config, reported) {
	if (typeof config !== "object" || config === null) return;
	const levels = [config];
	for (const key of ["mainStream", "secondaryStream"]) {
		const nested = config[key];
		if (typeof nested === "object" && nested !== null) levels.push(nested);
	}
	for (const level of levels) for (const oldKey of Object.keys(OBSOLETE_CONFIG_KEYS)) {
		if (!(oldKey in level) || reported.has(oldKey)) continue;
		const { counter, reason } = OBSOLETE_CONFIG_KEYS[oldKey];
		reported.add(oldKey);
		console.warn(`[p2p-media-loader] The config key "${oldKey}" is ignored: ${reason}; see https://github.com/Novage/p2p-media-loader/blob/main/MIGRATION.md`);
	}
}
/**
* The config without the keys that cannot change at runtime; each one passed
* is logged as ignored.
*/
function stripStaticOnlyProps(config, logger) {
	const passed = STATIC_ONLY_KEYS.filter((key) => key in config);
	if (!passed.length) return config;
	logger(`${passed.join(", ")} cannot be changed at runtime; ignoring them in the dynamic configuration update`);
	const sanitized = { ...config };
	delete sanitized.swarmId;
	delete sanitized.streamIdBuilder;
	delete sanitized.segmentFilter;
	return sanitized;
}
// src/webtorrent/websocket-client/index.ts
var WebSocketClient = class {
	#config;
	#state = "disconnected";
	#ws = null;
	#backoffCount = 0;
	#connectedAt = null;
	#reconnectTimeoutId = null;
	#eventTarget = new EventTarget();
	constructor(config) {
		const initialDelay = Math.max(100, config.initialDelay ?? 1e3);
		this.#config = {
			url: config.url,
			initialDelay,
			maxDelay: Math.max(initialDelay, config.maxDelay ?? 3e4),
			jitterMultiplier: Math.max(0, config.jitterMultiplier ?? .2)
		};
	}
	get state() {
		return this.#state;
	}
	addEventListener(eventName, listener) {
		this.#eventTarget.addEventListener(eventName, listener);
	}
	removeEventListener(eventName, listener) {
		this.#eventTarget.removeEventListener(eventName, listener);
	}
	connect() {
		if (this.#state === "connected" || this.#state === "connecting" || this.#state === "disposed") return;
		this.#state = "connecting";
		this.#clearReconnectTimeout();
		try {
			this.#ws = new WebSocket(this.#config.url);
			this.#ws.binaryType = "arraybuffer";
			this.#ws.onopen = this.#onOpen;
			this.#ws.onclose = this.#onClose;
			this.#ws.onerror = this.#onError;
			this.#ws.onmessage = this.#onMessage;
		} catch (error) {
			this.#state = "disconnected";
			const errorEvent = new ErrorEvent("error", {
				message: error instanceof Error ? error.message : "Unknown WebSocket creation error",
				error
			});
			this.#eventTarget.dispatchEvent("error", errorEvent);
		}
	}
	send(data) {
		if (this.#state !== "connected" || !this.#ws) throw new Error("WebSocketClient: Cannot send data when not connected");
		this.#ws.send(data);
	}
	dispose() {
		this.#state = "disposed";
		this.#clearReconnectTimeout();
		if (this.#ws) {
			this.#ws.onopen = null;
			this.#ws.onclose = null;
			this.#ws.onerror = null;
			this.#ws.onmessage = null;
			this.#ws.close();
			this.#ws = null;
		}
		this.#eventTarget.clear();
	}
	#onOpen = () => {
		if (this.#state === "disposed") return;
		this.#state = "connected";
		this.#connectedAt = performance.now();
		this.#eventTarget.dispatchEvent("connected");
	};
	#onClose = () => {
		if (this.#state === "disposed") return;
		if (this.#ws) {
			this.#ws.onopen = null;
			this.#ws.onclose = null;
			this.#ws.onerror = null;
			this.#ws.onmessage = null;
			this.#ws = null;
		}
		this.#scheduleReconnect();
		this.#eventTarget.dispatchEvent("disconnected");
	};
	#onError = (event) => {
		if (this.#state === "disposed") return;
		this.#eventTarget.dispatchEvent("error", event);
	};
	#onMessage = (event) => {
		if (this.#state === "disposed") return;
		this.#eventTarget.dispatchEvent("message", event.data);
	};
	#scheduleReconnect() {
		if (this.#state === "disposed") return;
		this.#state = "reconnecting";
		if (this.#connectedAt !== null && performance.now() - this.#connectedAt >= this.#config.maxDelay) this.#backoffCount = 0;
		this.#connectedAt = null;
		const baseDelay = Math.min(this.#config.initialDelay * Math.pow(2, this.#backoffCount), this.#config.maxDelay);
		const jitter = baseDelay * this.#config.jitterMultiplier;
		const randomJitter = Math.random() * 2 * jitter - jitter;
		const delay = Math.max(0, baseDelay + randomJitter);
		if (baseDelay < this.#config.maxDelay) this.#backoffCount++;
		this.#reconnectTimeoutId = setTimeout(() => {
			if (this.#state !== "disposed") this.connect();
		}, delay);
		this.#eventTarget.dispatchEvent("reconnecting");
	}
	#clearReconnectTimeout() {
		if (this.#reconnectTimeoutId !== null) {
			clearTimeout(this.#reconnectTimeoutId);
			this.#reconnectTimeoutId = null;
		}
	}
};
// src/webtorrent/webtorrent-socket-pool/index.ts
var WebTorrentSocketPool = class {
	#sockets = /* @__PURE__ */ new Map();
	#eventTarget = new EventTarget();
	addEventListener(eventName, listener) {
		this.#eventTarget.addEventListener(eventName, listener);
	}
	removeEventListener(eventName, listener) {
		this.#eventTarget.removeEventListener(eventName, listener);
	}
	acquire(url) {
		let entry = this.#sockets.get(url);
		if (!entry) {
			const client = new WebSocketClient({ url });
			client.addEventListener("error", (error) => {
				this.#eventTarget.dispatchEvent("error", error, url);
			});
			client.connect();
			entry = {
				client,
				refCount: 0,
				token: void 0
			};
			this.#sockets.set(url, entry);
		}
		entry.refCount++;
		let isReleased = false;
		return {
			client: entry.client,
			release: () => {
				if (isReleased) return;
				isReleased = true;
				entry.refCount--;
				if (entry.refCount <= 0) {
					if (entry.refCount < 0) console.error(`[WebTorrentSocketPool] Negative refCount detected for ${url}`);
					if (this.#sockets.get(url) === entry) this.#sockets.delete(url);
					entry.client.dispose();
				}
			}
		};
	}
	/**
	* Closes every socket the pool holds, and leaves the pool usable. A core
	* resets itself between sources and keeps its pool, so what it subscribed to
	* once — its socket error log — has to outlast the reset; clearing the
	* listeners here silenced that log for every source after the first.
	* Loaders release their sockets before a core resets, so this normally finds
	* none; it closes whatever one failed to release.
	*/
	closeAllSockets() {
		const entries = Array.from(this.#sockets.values());
		this.#sockets.clear();
		for (const entry of entries) try {
			entry.client.dispose();
		} catch (error) {
			console.error("[WebTorrentSocketPool] Failed to dispose WebSocketClient:", error);
		}
	}
};
// src/core.ts
/** Core class for managing media streams loading via P2P. */
var Core = class Core {
	/**
	* @internal The diagnostics ledger, for the player adapters; see
	* specs/diagnostics.md. Reached through `Core`, which every adapter imports
	* already, rather than through an import of its own: an adapter can meet a
	* core of another version, and a core without the ledger must cost the
	* adapter its records, never its load. Typed as possibly absent for that
	* reason.
	*/
	static diagnostics = void 0;
	/** Default configuration for common core settings. */
	static DEFAULT_COMMON_CORE_CONFIG = DEFAULT_COMMON_CORE_CONFIG;
	/** Default configuration for stream settings. */
	static DEFAULT_STREAM_CONFIG = DEFAULT_STREAM_CONFIG;
	eventTarget = new EventTarget();
	/** The source playing: its manifests, registry, streams and their names. */
	presentation;
	get streams() {
		return this.presentation.streams;
	}
	get streamDetails() {
		return this.presentation.streamDetails;
	}
	get clockedManifest() {
		return this.presentation.clockedManifest;
	}
	mainStreamConfig;
	secondaryStreamConfig;
	commonCoreConfig;
	/**
	* The player's last report on the current source, and when it came: a
	* stream loader created after it starts from it rather than from nothing.
	*/
	lastPlayback;
	bandwidthCalculators = {
		all: new BandwidthCalculator(),
		http: new BandwidthCalculator()
	};
	segmentStorage;
	storageDiagnosticsToken;
	/**
	* The core's work on one source, from its first manifest to `destroy()`.
	* The core outlives it: `destroy()` readies it for the next source.
	*/
	sourceDiagnosticsToken;
	/** Tells the bandwidth probes of two cores on one page apart. */
	static bandwidthProbeSequence = 0;
	unprobeBandwidth;
	webTorrentSocketPool = new WebTorrentSocketPool();
	/** Whether the missing WebRTC has been logged and counted already. */
	webRtcMissingReported = false;
	/** The renamed or removed config keys this core has reported, each once. */
	reportedObsoleteKeys = /* @__PURE__ */ new Set();
	logger = (0, import_browser.default)("p2pml-core:core");
	socketPoolLogger = (0, import_browser.default)("p2pml-core:webtorrent-socket-pool");
	peerId;
	mainStreamLoader;
	secondaryStreamLoader;
	storageInitPromise;
	/** Bumped by every initialization and every `destroy()`; see below. */
	storageGeneration = 0;
	/**
	* Requests that have entered `loadSegment` but have no stream loader yet,
	* because the segment storage is still being initialized. There is nothing
	* for `abortSegmentLoading` to cancel in that window, so it marks them here
	* instead. See specs/player-adapters.md.
	*/
	startingRequests = /* @__PURE__ */ new Set();
	registryMissLogger = (0, import_browser.default)("p2pml-core:registry-miss");
	/**
	* Constructs a new Core instance with optional initial configuration.
	*
	* @param config - Optional partial configuration to override default settings.
	*
	* @example
	* // Create a Core instance with custom configuration for HTTP and P2P downloads.
	* import { Core } from "p2p-media-loader-core";
	*
	* const core = new Core({
	*   simultaneousHttpDownloads: 5,
	*   simultaneousP2PDownloads: 5,
	*   httpErrorRetries: 5,
	*   p2pErrorRetries: 5
	* });
	*
	* @example
	* // Create a Core instance using the default configuration.
	* import { Core } from "p2p-media-loader-core";
	*
	* const core = new Core();
	*/
	constructor(config) {
		reportObsoleteConfigKeys(config, this.reportedObsoleteKeys);
		const merged = mergeCoreConfig(config);
		this.commonCoreConfig = merged.common;
		this.mainStreamConfig = merged.main;
		this.secondaryStreamConfig = merged.secondary;
		this.presentation = new Presentation(config?.manifestParsers ?? [], {
			main: this.mainStreamConfig,
			secondary: this.secondaryStreamConfig
		}, {
			onStreamAdded: (params) => this.eventTarget.dispatchEvent("onStreamAdded", params),
			onStreamRegistrationError: (params) => this.eventTarget.dispatchEvent("onStreamRegistrationError", params),
			onSegmentsChanged: (stream) => {
				this.mainStreamLoader?.updateStream(stream);
				this.secondaryStreamLoader?.updateStream(stream);
			},
			onSegmentsLeft: (stream, segmentIds) => this.releaseFromStorage(stream, segmentIds)
		});
		this.peerId = generatePeerId(this.commonCoreConfig.trackerClientVersionPrefix);
		this.webTorrentSocketPool.addEventListener("error", (error, url) => {
			this.socketPoolLogger(`WebSocket error for tracker url ${url}:`, error);
		});
	}
	/**
	* Retrieves the current configuration for the core instance.
	*
	* @returns A deep copy of the core configuration. Changing it changes
	* nothing in the core; `applyDynamicConfig` is how to do that.
	*/
	getConfig() {
		return {
			...deepCopy(this.commonCoreConfig),
			mainStream: deepCopy(this.mainStreamConfig),
			secondaryStream: deepCopy(this.secondaryStreamConfig)
		};
	}
	/**
	* Applies a set of dynamic configuration updates to the core, merging with the existing configuration.
	*
	* Three common settings are accepted here but do not change the running
	* core. `customSegmentStorageFactory` is called, and the built-in memory
	* storage reads `segmentMemoryStorageLimit`, when the segment storage is
	* created — on the first segment request after construction or after
	* `destroy()` — so a change applies from the next storage, not to the one
	* in use. `trackerClientVersionPrefix` is read once, at construction, and a
	* change to it has no effect.
	*
	* @param dynamicConfig - A set of configuration changes to apply.
	*
	* @example
	* // Assuming `core` is an instance of Core
	*
	* // Example of dynamically updating the download time windows and timeout settings.
	* const dynamicConfig = {
	*   httpDownloadTimeWindow: 60,  // Set HTTP download time window to 60 seconds
	*   p2pDownloadTimeWindow: 60,   // Set P2P download time window to 60 seconds
	*   httpNotReceivingBytesTimeoutMs: 1500,  // Set HTTP timeout to 1500 milliseconds
	*   p2pNotReceivingBytesTimeoutMs: 1500    // Set P2P timeout to 1500 milliseconds
	* };
	* core.applyDynamicConfig(dynamicConfig);
	*/
	applyDynamicConfig(dynamicConfig) {
		reportObsoleteConfigKeys(dynamicConfig, this.reportedObsoleteKeys);
		const { mainStream, secondaryStream } = dynamicConfig;
		const mainStreamConfigCopy = deepCopy(this.mainStreamConfig);
		const secondaryStreamConfigCopy = deepCopy(this.secondaryStreamConfig);
		this.overrideAllConfigs(dynamicConfig, mainStream, secondaryStream);
		this.processSpecificDynamicConfigParams(mainStreamConfigCopy, dynamicConfig, "main");
		this.processSpecificDynamicConfigParams(secondaryStreamConfigCopy, dynamicConfig, "secondary");
	}
	processSpecificDynamicConfigParams(prevConfig, updatedConfig, streamType) {
		const isP2PDisabled = this.getUpdatedStreamProperty("isP2PDisabled", updatedConfig, streamType);
		if (isP2PDisabled && prevConfig.isP2PDisabled !== isP2PDisabled) this.destroyStreamLoader(streamType);
		const isP2PUploadDisabled = this.getUpdatedStreamProperty("isP2PUploadDisabled", updatedConfig, streamType);
		if (isP2PUploadDisabled !== void 0 && prevConfig.isP2PUploadDisabled !== isP2PUploadDisabled) (streamType === "main" ? this.mainStreamLoader : this.secondaryStreamLoader)?.sendBroadcastAnnouncement(isP2PUploadDisabled);
	}
	getUpdatedStreamProperty(propertyName, updatedConfig, streamType) {
		return (streamType === "main" ? updatedConfig.mainStream : updatedConfig.secondaryStream)?.[propertyName] ?? updatedConfig[propertyName];
	}
	/**
	* Adds an event listener for the specified event type on the core event target.
	*
	* @param eventName - The name of the event to listen for.
	* @param listener - The callback function to invoke when the event is fired.
	*/
	addEventListener(eventName, listener) {
		this.eventTarget.addEventListener(eventName, listener);
	}
	/**
	* Removes an event listener for the specified event type on the core event target.
	*
	* @param eventName - The name of the event to listen for.
	* @param listener - The callback function to be removed.
	*/
	removeEventListener(eventName, listener) {
		this.eventTarget.removeEventListener(eventName, listener);
	}
	/**
	* Names the swarm explicitly, in place of the first manifest's URL.
	*
	* By default the swarm ID is the URL of the first manifest handed to
	* `processManifest` that registers a stream — its `requestedUrl` where the
	* caller passes one, its `url` otherwise — with its entire query string
	* discarded. An integration that knows a better name — one shared by every
	* viewer regardless of CDN or redirect — may set it here before the first
	* manifest arrives, or configure `swarmId` instead. See
	* specs/segment-identity.md.
	*
	* @param url - The URL to name the swarm by; its query string is discarded.
	*/
	setManifestResponseUrl(url) {
		this.presentation.nameBy(url);
	}
	/**
	* Parses a manifest the player has fetched and brings the registry up to
	* date: streams are registered with their identity, their segments are
	* added and removed by URL key, and the live state is derived. This is how
	* streams enter the core; segments also come from `processSegmentIndex`,
	* and from the core parsing a clock-based manifest again as time passes.
	* See specs/manifest-registry.md.
	*
	* A manifest with no matching parser is ignored, and a parse failure leaves
	* the registry as it was — a transient bad response must not empty a
	* working segment list. A failure inside `parse` is caught; one thrown by a
	* parser's `canParse`, consulted when no `protocol` is given, propagates.
	* Idempotent: re-processing an unchanged manifest changes nothing and emits
	* no events.
	*
	* @returns What the manifest described — each stream it listed segments
	* for, with the bounds of those segments on the manifest timeline — so an
	* adapter can size its player's live window from the same parse; or
	* `undefined` when the manifest was ignored or failed to parse.
	*/
	processManifest(manifest) {
		if (!this.sourceDiagnosticsToken) {
			this.sourceDiagnosticsToken = void 0;
			if (this.sourceDiagnosticsToken) this.probeBandwidth();
		}
		return this.presentation.processManifest(manifest);
	}
	/**
	* Resolves a stream's external segment index — the `sidx` box of a DASH
	* `SegmentBase` representation — from the bytes the player fetched for it.
	* The stream, registered from the MPD without segments, gains them here.
	* See specs/manifest-registry.md, "Resolving an external index".
	*
	* Data with no parsable `sidx` box, or for which no stream is waiting,
	* changes nothing. A throw from a parser's `parseSegmentIndex` is caught,
	* logged and counted, and also changes nothing: the index loads without
	* P2P. The index is read by the first parser that has `parseSegmentIndex`.
	*
	* @param index.url - The media file the index was read from.
	* @param index.byteRange - The range that was fetched, if the request had one.
	* @param index.data - The response body, which may be wider than the index.
	* @returns How the presentation stands once the index is read — every
	* stream of it, not only the one the index resolved, since a presentation
	* whose streams each carry their own index would otherwise be described one
	* stream at a time. `undefined` when no stream awaited an index here.
	*/
	processSegmentIndex(index) {
		return this.presentation.processSegmentIndex(index);
	}
	/**
	* Whether a request is for a registered stream's external segment index —
	* the `sidx` range of a DASH `SegmentBase` representation. Such a request
	* is not a media segment: the adapter lets the player load it and hands the
	* response to `processSegmentIndex`.
	*
	* @param url - The URL the player is about to request.
	* @param byteRange - Its byte range, if any; a range covering the index counts.
	*/
	isSegmentIndex(url, byteRange) {
		return this.presentation.isSegmentIndex(url, byteRange);
	}
	/**
	* Tells the segment storage which of a stream's segments its manifest no
	* longer lists, so that it can drop them; see
	* `SegmentStorage.onSegmentsRemoved`. The storage may be an integrator's
	* own and free to throw, and processing a manifest must not.
	*/
	releaseFromStorage(stream, segmentIds) {
		const storage = this.segmentStorage;
		if (!storage?.onSegmentsRemoved) return;
		try {
			storage.onSegmentsRemoved(stream.swarmId, stream.streamSwarmId, segmentIds);
		} catch (error) {
			this.logger("the segment storage refused segments that left: %O", error);
		}
	}
	/**
	* Whether a segment request resolves against the core's streams.
	*
	* @param url - The URL the player is about to request.
	* @param byteRange - Its byte range, when the segment is a range of a file.
	* @returns `true` if a stream of the core holds the segment, otherwise
	* `false`; a segment the core passes through, such as one a
	* `segmentFilter` keeps off P2P, is not held.
	*/
	hasSegment(url, byteRange) {
		return this.presentation.hasSegment(url, byteRange);
	}
	/**
	* Retrieves a registered stream by its key, if it exists.
	*
	* @param streamRuntimeId - The stream key: the media playlist URL for HLS,
	* the Representation id for DASH.
	* @returns A detached snapshot of the registered stream with its computed
	* identity, or `undefined` if not found. The identity fields never change
	* after registration, so the snapshot stays accurate for the stream's lifetime.
	*/
	getStream(streamRuntimeId) {
		return this.presentation.getStream(streamRuntimeId);
	}
	/**
	* Retrieves all currently registered streams with their computed identities,
	* including the infohashes announced to trackers. Unlike the `onStreamAdded`
	* event, this reflects the full set at any moment, so late subscribers can
	* catch up on streams registered before they attached.
	*
	* @returns Detached snapshots of the registered streams, in registration order.
	*/
	getStreams() {
		return this.presentation.getStreams();
	}
	/**
	* Loads a segment the player requested, from a peer, from the segment
	* store, or over HTTP. Initializes segment storage if it has not been
	* initialized yet.
	*
	* @param url - The URL the player is requesting.
	* @param options.byteRange - Its byte range, when the segment is a range of a file.
	* @param options.signal - Aborts the request. Environments without
	* `AbortController` may call `abortSegmentLoading` instead.
	* @returns The segment bytes and the bandwidth they were fetched at.
	* @throws {CoreRequestError} `"aborted"` when cancelled. `"failed"` when the
	* request's one HTTP attempt failed at the origin, after a peer that has the
	* segment was tried where there was one; `httpStatus` is that response's
	* status, for the player to retry by as it would its own load. The core
	* makes no retry of its own for the request: a player, or an integration
	* on its behalf, retries. It is also `"failed"`, with no `cause` and no
	* `httpStatus`, when the segment storage throws, when the loader cannot
	* start, or, with HTTP off (`httpErrorRetries` 0), when a peer fails it.
	* @throws {Error} If the segment is not in the registry; check
	* `isSegmentLoadable` first.
	* @throws What initializing the segment storage threw — a
	* `customSegmentStorageFactory` that is not a function or that throws, or a
	* storage whose `initialize` rejects — unless the request was aborted
	* meanwhile. The next request tries the initialization again.
	*/
	async loadSegment(url, options = {}) {
		const key = segmentKey(url, options.byteRange);
		const { signal } = options;
		if (signal?.aborted) throw new CoreRequestError("aborted");
		const starting = {
			key,
			aborted: false
		};
		this.startingRequests.add(starting);
		try {
			await this.initializeSegmentStorage();
		} catch (error) {
			if (starting.aborted || signal?.aborted) throw new CoreRequestError("aborted");
			throw error;
		} finally {
			this.startingRequests.delete(starting);
		}
		if (starting.aborted || signal?.aborted) throw new CoreRequestError("aborted");
		const segment = this.identifySegment(key);
		const loader = this.getStreamHybridLoader(segment);
		return new Promise((resolve, reject) => {
			const callbacks = {
				onSuccess: (response) => {
					signal?.removeEventListener("abort", onAbort);
					resolve(response);
				},
				onError: (error) => {
					signal?.removeEventListener("abort", onAbort);
					reject(error);
				}
			};
			const onAbort = () => loader.abortSegmentRequest(key);
			signal?.addEventListener("abort", onAbort);
			loader.loadSegment(segment, callbacks).catch((error) => {
				this.logger("loader failed to start %s: %O", key, error);
				callbacks.onError(new CoreRequestError("failed", String(error)));
			});
		});
	}
	/**
	* Aborts a pending `loadSegment` request. The request's promise rejects
	* with a `CoreRequestError` of type `"aborted"`.
	*
	* @param url - The URL the request was made with.
	* @param byteRange - The byte range the request was made with, if any.
	*/
	abortSegmentLoading(url, byteRange) {
		const key = segmentKey(url, byteRange);
		for (const starting of this.startingRequests) if (starting.key === key) starting.aborted = true;
		this.mainStreamLoader?.abortSegmentRequest(key);
		this.secondaryStreamLoader?.abortSegmentRequest(key);
	}
	/**
	* Reports the player's playback state to the stream loaders. Every
	* integration must call it whenever the state changes: the core judges
	* whether each request is urgent by the reported buffer, and takes a player
	* that has not reported as one with nothing buffered, so that every request
	* the storage cannot serve goes over HTTP at once.
	*
	* Only the buffer ahead of the playhead and the rate are needed — never the
	* absolute position. See `getPlaybackStateFromMediaElement` for the browser
	* case, and specs/playback-contract.md for why.
	*
	* @param state - The current playback state.
	*/
	updatePlayback(state) {
		this.lastPlayback = {
			state,
			at: performance.now()
		};
		this.mainStreamLoader?.updatePlayback(state);
		this.secondaryStreamLoader?.updatePlayback(state);
	}
	/**
	* Whether the core will serve a request for this segment: it is in the
	* registry, P2P is enabled for its stream type, the page has WebRTC, and
	* its stream is shareable — not a stream no manifest identified that shares
	* its swarm with another of its type. This is the check an adapter makes
	* before routing a request through `loadSegment`; a `false` means "use the
	* player's own loader".
	*
	* A request for a URL the registry does not know is reported through the
	* `onSegmentRegistryMiss` event, so a disagreement between the core's parse
	* and the player's is observable. Initialization segments, external segment
	* indexes (see `isSegmentIndex`), the segments of subtitles and trick play,
	* DASH segments too short for an ID of their own (they start and end in one
	* 100 ms unit), and segments a `segmentFilter` keeps off P2P are recognised
	* and passed through without a report; they are never shared.
	*
	* @param url - The URL the player is about to request.
	* @param byteRange - Its byte range, when the segment is a range of a file.
	*/
	isSegmentLoadable(url, byteRange) {
		const key = segmentKey(url, byteRange);
		const segment = this.presentation.findSegment(key);
		if (!segment) {
			if (!this.presentation.isRecognised(key) && !this.presentation.isSegmentIndex(url, byteRange)) {
				this.registryMissLogger("%s", key);
				this.eventTarget.dispatchEvent("onSegmentRegistryMiss", {
					url,
					byteRange
				});
			}
			return false;
		}
		if ((segment.stream.type === "main" ? this.mainStreamConfig : this.secondaryStreamConfig).isP2PDisabled) return false;
		if (!this.hasWebRtc()) return false;
		return this.presentation.isShareable(segment.stream);
	}
	/**
	* Whether the page has WebRTC. Without it no peer can connect, so the core
	* serves nothing and the player loads every segment itself, as with P2P
	* disabled: no tracker socket opens and no announce repeats for nothing.
	* Said once per core.
	*/
	hasWebRtc() {
		if (isWebRtcAvailable) return true;
		if (!this.webRtcMissingReported) {
			this.webRtcMissingReported = true;
			this.logger("no WebRTC on this page: P2P is off, the player loads alone");
		}
		return false;
	}
	/**
	* Cleans up resources used by the Core instance, including destroying any active stream loaders
	* and clearing stored segments.
	*
	* The core is left ready for the next source: the manifest registry and
	* the registered streams are emptied, and the swarm name the last source
	* gave — by `setManifestResponseUrl` or by its first manifest — is
	* forgotten, so the next source names its own. A configured `swarmId`
	* string stays; a `swarmId` function names the next source again.
	* Every part is torn down even when one before it throws — an integrator's
	* own segment storage is free to — and the first failure is rethrown once
	* all have run.
	*
	* Event listeners deliberately survive: the player integrations reuse one
	* Core instance across media sources, destroying it between loads, and
	* subscriptions (e.g. `onStreamAdded`, `onPeerConnect`) are expected to
	* keep working after the next source loads. Use `removeEventListener` to
	* unsubscribe explicitly.
	*/
	destroy() {
		for (const starting of this.startingRequests) starting.aborted = true;
		this.presentation.reset();
		const failures = runAll([
			() => this.mainStreamLoader?.destroy(),
			() => this.secondaryStreamLoader?.destroy(),
			() => this.segmentStorage?.setSegmentChangeCallback(void 0),
			() => this.segmentStorage?.destroy(),
			() => this.webTorrentSocketPool.closeAllSockets()
		]);
		const { all, http } = this.bandwidthCalculators;
		for (const [name, calculator] of [["all", all], ["http", http]]) if (calculator.loadingCount > 0);
		this.mainStreamLoader = void 0;
		this.secondaryStreamLoader = void 0;
		this.lastPlayback = void 0;
		if (this.storageDiagnosticsToken) this.storageDiagnosticsToken = void 0;
		if (this.sourceDiagnosticsToken) this.sourceDiagnosticsToken = void 0;
		this.unprobeBandwidth?.();
		this.unprobeBandwidth = void 0;
		this.segmentStorage = void 0;
		this.storageInitPromise = void 0;
		this.storageGeneration++;
		if (failures.length) throw failures[0];
	}
	/**
	* The downloads each shared bandwidth calculator measures as loading. They
	* are the downloads under way: summed over the page's cores, `all` equals
	* the open `Download:http` and `Download:p2p` records, and `http` the open
	* `Download:http` ones. A calculator ahead of them missed a stop, and its
	* loading-only clock runs for ever. Kept for one source, as `CoreSource` is,
	* so it never holds on to a core the page has let go.
	*/
	probeBandwidth() {
		const { all, http } = this.bandwidthCalculators;
		this.unprobeBandwidth = void 0;
	}
	async initializeSegmentStorage() {
		if (this.segmentStorage) return;
		if (this.storageInitPromise) return this.storageInitPromise;
		const generation = ++this.storageGeneration;
		const init = this.createSegmentStorage(() => this.storageGeneration === generation);
		this.storageInitPromise = init;
		try {
			await init;
		} finally {
			if (this.storageInitPromise === init) this.storageInitPromise = void 0;
		}
	}
	/**
	* Builds and initializes the segment storage, and installs it if this
	* initialization is still the current one when it is done.
	*/
	async createSegmentStorage(isCurrent) {
		const { isLive } = this.streamDetails;
		const createCustomStorage = this.commonCoreConfig.customSegmentStorageFactory;
		if (createCustomStorage && typeof createCustomStorage !== "function") throw new Error("Storage configuration is invalid");
		const segmentStorage = createCustomStorage ? createCustomStorage(isLive) : new SegmentMemoryStorage();
		try {
			await segmentStorage.initialize(this.commonCoreConfig, this.mainStreamConfig, this.secondaryStreamConfig);
		} catch (error) {
			segmentStorage.destroy();
			throw error;
		}
		if (!isCurrent()) {
			segmentStorage.setSegmentChangeCallback(void 0);
			segmentStorage.destroy();
			return;
		}
		segmentStorage.setSegmentChangeCallback((streamSwarmId) => {
			this.eventTarget.dispatchEvent(`onStorageUpdated-${streamSwarmId}`);
		});
		this.segmentStorage = segmentStorage;
		this.storageDiagnosticsToken = void 0;
	}
	identifySegment(key) {
		const segment = this.presentation.findSegment(key);
		if (!segment) throw new Error(`Segment is not in the registry: ${key}`);
		return segment;
	}
	overrideAllConfigs(dynamicConfig, mainStream, secondaryStream) {
		const sanitizedDynamicConfig = stripStaticOnlyProps(dynamicConfig, this.logger);
		const sanitizedMainStream = mainStream && stripStaticOnlyProps(mainStream, this.logger);
		const sanitizedSecondaryStream = secondaryStream && stripStaticOnlyProps(secondaryStream, this.logger);
		overrideConfig(this.commonCoreConfig, sanitizedDynamicConfig);
		overrideConfig(this.mainStreamConfig, sanitizedDynamicConfig);
		overrideConfig(this.secondaryStreamConfig, sanitizedDynamicConfig);
		if (sanitizedMainStream) overrideConfig(this.mainStreamConfig, sanitizedMainStream);
		if (sanitizedSecondaryStream) overrideConfig(this.secondaryStreamConfig, sanitizedSecondaryStream);
	}
	destroyStreamLoader(streamType) {
		if (streamType === "main") {
			this.mainStreamLoader?.destroy();
			this.mainStreamLoader = void 0;
		} else {
			this.secondaryStreamLoader?.destroy();
			this.secondaryStreamLoader = void 0;
		}
	}
	getStreamHybridLoader(segment) {
		if (segment.stream.type === "main") {
			this.mainStreamLoader ??= this.createNewHybridLoader(segment);
			return this.mainStreamLoader;
		} else {
			this.secondaryStreamLoader ??= this.createNewHybridLoader(segment);
			return this.secondaryStreamLoader;
		}
	}
	createNewHybridLoader(segment) {
		if (!this.segmentStorage) throw new Error("Segment storage is not initialized");
		const streamConfig = segment.stream.type === "main" ? this.mainStreamConfig : this.secondaryStreamConfig;
		const loader = new HybridLoader(segment, this.streamDetails, streamConfig, this.bandwidthCalculators, this.segmentStorage, this.webTorrentSocketPool, this.eventTarget, this.peerId);
		if (this.lastPlayback) loader.updatePlayback(this.lastPlayback.state, this.lastPlayback.at);
		return loader;
	}
};
// src/playback.ts
/**
* The playback contract: everything the core needs to know about where the
* player is and how urgently it needs what it just asked for.
*
* Deliberately not player-shaped. It is the intersection of what a media
* element, ExoPlayer and AVPlayer can all answer, so adding a player never
* means widening it. See specs/playback-contract.md.
*/
/**
* Seconds buffered ahead of `currentTime`, taken from the range that contains
* it.
*
* The containing range is the one that matters, not the last one: after a seek
* across a gap the buffer is a set of disjoint islands, and the final island
* may describe media the playhead is nowhere near.
*/
function getBufferAhead(ranges, currentTime) {
	for (const { start, end } of ranges) if (start <= currentTime && currentTime <= end) return Math.max(0, end - currentTime);
	return 0;
}
/** Reads the contract straight off a media element. */
function getPlaybackStateFromMediaElement(media) {
	const { buffered, currentTime } = media;
	const ranges = [];
	for (let i = 0; i < buffered.length; i++) ranges.push({
		start: buffered.start(i),
		end: buffered.end(i)
	});
	return {
		bufferAhead: getBufferAhead(ranges, currentTime),
		rate: media.paused ? 0 : media.playbackRate
	};
}
/**
* Every event after which the buffer ahead of the playhead or the rate may
* have changed. `progress` covers buffer growth without playhead movement.
*/
var PLAYBACK_EVENTS = [
	"timeupdate",
	"progress",
	"seeking",
	"seeked",
	"ratechange",
	"play",
	"pause",
	"waiting"
];
/**
* Reports a media element's playback to a receiver. Every adapter whose
* player plays through a media element uses this, so the events the core
* learns from are one list rather than one per adapter, and so is the
* bookkeeping of which element is being watched.
*
* @param report - Called with the state after every event that can change it.
*
* @category Integration
*/
function trackMediaElementPlayback(report) {
	let watched;
	const handle = (event) => {
		report(getPlaybackStateFromMediaElement(event.target));
	};
	const watch = (media) => {
		if (media === watched) return;
		if (watched) for (const event of PLAYBACK_EVENTS) watched.removeEventListener(event, handle);
		watched = media;
		if (!media) return;
		for (const event of PLAYBACK_EVENTS) media.addEventListener(event, handle);
	};
	return {
		watch,
		report: () => {
			if (watched) report(getPlaybackStateFromMediaElement(watched));
		},
		stop: () => watch(void 0)
	};
}
// src/download-time.ts
/**
* The time a download of `bytes` would take at `bandwidth` bits per second,
* in whole milliseconds and never less than one: what an adapter reports to
* its player as the duration of a segment the core served, so the player's
* own bandwidth estimate reads the core's hint rather than the wall clock —
* which says nothing about the network for a segment that came from a peer
* or from storage. A bandwidth of nothing is reported as one millisecond.
*
* Shared by the engine packages and exported for them alone: not part of
* the public API, and free to change in any release.
*
* @internal
*/
function downloadTimeMs(bandwidth, bytes) {
	if (bandwidth <= 0) return 1;
	return Math.max(1, Math.round(bytes * 8 * 1e3 / bandwidth));
}
// ../../node_modules/.pnpm/@videojs+vhs-utils@4.1.3/node_modules/@videojs/vhs-utils/es/stream.js
/**
* @file stream.js
*/
/**
* A lightweight readable stream implemention that handles event dispatching.
*
* @class Stream
*/
var Stream = /*#__PURE__*/ function() {
	function Stream() {
		this.listeners = {};
	}
	/**
	* Add a listener for a specified event type.
	*
	* @param {string} type the event name
	* @param {Function} listener the callback to be invoked when an event of
	* the specified type occurs
	*/
	var _proto = Stream.prototype;
	_proto.on = function on(type, listener) {
		if (!this.listeners[type]) this.listeners[type] = [];
		this.listeners[type].push(listener);
	};
	_proto.off = function off(type, listener) {
		if (!this.listeners[type]) return false;
		var index = this.listeners[type].indexOf(listener);
		this.listeners[type] = this.listeners[type].slice(0);
		this.listeners[type].splice(index, 1);
		return index > -1;
	};
	_proto.trigger = function trigger(type) {
		var callbacks = this.listeners[type];
		if (!callbacks) return;
		if (arguments.length === 2) {
			var length = callbacks.length;
			for (var i = 0; i < length; ++i) callbacks[i].call(this, arguments[1]);
		} else {
			var args = Array.prototype.slice.call(arguments, 1);
			var _length = callbacks.length;
			for (var _i = 0; _i < _length; ++_i) callbacks[_i].apply(this, args);
		}
	};
	_proto.dispose = function dispose() {
		this.listeners = {};
	};
	_proto.pipe = function pipe(destination) {
		this.on("data", function(data) {
			destination.push(data);
		});
	};
	return Stream;
}();
// src/manifest/shims/extends.ts
/**
* Stands in for `@babel/runtime/helpers/extends`, the one Babel helper
* m3u8-parser's build imports. Every target has `Object.assign`.
*/
var extends_default = Object.assign;
// ../../node_modules/.pnpm/@videojs+vhs-utils@4.1.3/node_modules/@videojs/vhs-utils/es/decode-b64-to-uint8-array.js
var import_window = /* @__PURE__ */ __toESM((/* @__PURE__ */ __commonJSMin(((exports, module) => {
	var win;
	if (typeof window !== "undefined") win = window;
	else if (typeof global !== "undefined") win = global;
	else if (typeof self !== "undefined") win = self;
	else win = {};
	module.exports = win;
})))());
var atob = function atob(s) {
	return import_window.default.atob ? import_window.default.atob(s) : Buffer.from(s, "base64").toString("binary");
};
function decodeB64ToUint8Array(b64Text) {
	var decodedString = atob(b64Text);
	var array = new Uint8Array(decodedString.length);
	for (var i = 0; i < decodedString.length; i++) array[i] = decodedString.charCodeAt(i);
	return array;
}
// ../../node_modules/.pnpm/m3u8-parser@7.2.1/node_modules/m3u8-parser/dist/m3u8-parser.es.js
/*! @name m3u8-parser @version 7.2.1 @license Apache-2.0 */
/**
* @file m3u8/line-stream.js
*/
/**
* A stream that buffers string input and generates a `data` event for each
* line.
*
* @class LineStream
* @extends Stream
*/
var LineStream = class extends Stream {
	constructor() {
		super();
		this.buffer = "";
	}
	/**
	* Add new data to be parsed.
	*
	* @param {string} data the text to process
	*/
	push(data) {
		let nextNewline;
		this.buffer += data;
		nextNewline = this.buffer.indexOf("\n");
		for (; nextNewline > -1; nextNewline = this.buffer.indexOf("\n")) {
			this.trigger("data", this.buffer.substring(0, nextNewline));
			this.buffer = this.buffer.substring(nextNewline + 1);
		}
	}
};
var TAB = String.fromCharCode(9);
var parseByterange = function(byterangeString) {
	const match = /([0-9.]*)?@?([0-9.]*)?/.exec(byterangeString || "");
	const result = {};
	if (match[1]) result.length = parseInt(match[1], 10);
	if (match[2]) result.offset = parseInt(match[2], 10);
	return result;
};
/**
* "forgiving" attribute list psuedo-grammar:
* attributes -> keyvalue (',' keyvalue)*
* keyvalue   -> key '=' value
* key        -> [^=]*
* value      -> '"' [^"]* '"' | [^,]*
*/
var attributeSeparator = function() {
	return /* @__PURE__ */ new RegExp("(?:^|,)((?:[^=]*)=(?:\"[^\"]*\"|[^,]*))");
};
/**
* Parse attributes from a line given the separator
*
* @param {string} attributes the attribute line to parse
*/
var parseAttributes = function(attributes) {
	const result = {};
	if (!attributes) return result;
	const attrs = attributes.split(attributeSeparator());
	let i = attrs.length;
	let attr;
	while (i--) {
		if (attrs[i] === "") continue;
		attr = /([^=]*)=(.*)/.exec(attrs[i]).slice(1);
		attr[0] = attr[0].replace(/^\s+|\s+$/g, "");
		attr[1] = attr[1].replace(/^\s+|\s+$/g, "");
		attr[1] = attr[1].replace(/^['"](.*)['"]$/g, "$1");
		result[attr[0]] = attr[1];
	}
	return result;
};
/**
* Converts a string into a resolution object
*
* @param {string} resolution a string such as 3840x2160
*
* @return {Object} An object representing the resolution
*
*/
var parseResolution = (resolution) => {
	const split = resolution.split("x");
	const result = {};
	if (split[0]) result.width = parseInt(split[0], 10);
	if (split[1]) result.height = parseInt(split[1], 10);
	return result;
};
/**
* A line-level M3U8 parser event stream. It expects to receive input one
* line at a time and performs a context-free parse of its contents. A stream
* interpretation of a manifest can be useful if the manifest is expected to
* be too large to fit comfortably into memory or the entirety of the input
* is not immediately available. Otherwise, it's probably much easier to work
* with a regular `Parser` object.
*
* Produces `data` events with an object that captures the parser's
* interpretation of the input. That object has a property `tag` that is one
* of `uri`, `comment`, or `tag`. URIs only have a single additional
* property, `line`, which captures the entirety of the input without
* interpretation. Comments similarly have a single additional property
* `text` which is the input without the leading `#`.
*
* Tags always have a property `tagType` which is the lower-cased version of
* the M3U8 directive without the `#EXT` or `#EXT-X-` prefix. For instance,
* `#EXT-X-MEDIA-SEQUENCE` becomes `media-sequence` when parsed. Unrecognized
* tags are given the tag type `unknown` and a single additional property
* `data` with the remainder of the input.
*
* @class ParseStream
* @extends Stream
*/
var ParseStream = class extends Stream {
	constructor() {
		super();
		this.customParsers = [];
		this.tagMappers = [];
	}
	/**
	* Parses an additional line of input.
	*
	* @param {string} line a single line of an M3U8 file to parse
	*/
	push(line) {
		let match;
		let event;
		line = line.trim();
		if (line.length === 0) return;
		if (line[0] !== "#") {
			this.trigger("data", {
				type: "uri",
				uri: line
			});
			return;
		}
		this.tagMappers.reduce((acc, mapper) => {
			const mappedLine = mapper(line);
			if (mappedLine === line) return acc;
			return acc.concat([mappedLine]);
		}, [line]).forEach((newLine) => {
			for (let i = 0; i < this.customParsers.length; i++) if (this.customParsers[i].call(this, newLine)) return;
			if (newLine.indexOf("#EXT") !== 0) {
				this.trigger("data", {
					type: "comment",
					text: newLine.slice(1)
				});
				return;
			}
			newLine = newLine.replace("\r", "");
			match = /^#EXTM3U/.exec(newLine);
			if (match) {
				this.trigger("data", {
					type: "tag",
					tagType: "m3u"
				});
				return;
			}
			match = /^#EXTINF:([0-9\.]*)?,?(.*)?$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "inf"
				};
				if (match[1]) event.duration = parseFloat(match[1]);
				if (match[2]) event.title = match[2];
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-TARGETDURATION:([0-9.]*)?/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "targetduration"
				};
				if (match[1]) event.duration = parseInt(match[1], 10);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-VERSION:([0-9.]*)?/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "version"
				};
				if (match[1]) event.version = parseInt(match[1], 10);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-MEDIA-SEQUENCE:(\-?[0-9.]*)?/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "media-sequence"
				};
				if (match[1]) event.number = parseInt(match[1], 10);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-DISCONTINUITY-SEQUENCE:(\-?[0-9.]*)?/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "discontinuity-sequence"
				};
				if (match[1]) event.number = parseInt(match[1], 10);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-PLAYLIST-TYPE:(.*)?$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "playlist-type"
				};
				if (match[1]) event.playlistType = match[1];
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-BYTERANGE:(.*)?$/.exec(newLine);
			if (match) {
				event = extends_default(parseByterange(match[1]), {
					type: "tag",
					tagType: "byterange"
				});
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-ALLOW-CACHE:(YES|NO)?/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "allow-cache"
				};
				if (match[1]) event.allowed = !/NO/.test(match[1]);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-MAP:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "map"
				};
				if (match[1]) {
					const attributes = parseAttributes(match[1]);
					if (attributes.URI) event.uri = attributes.URI;
					if (attributes.BYTERANGE) event.byterange = parseByterange(attributes.BYTERANGE);
				}
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-STREAM-INF:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "stream-inf"
				};
				if (match[1]) {
					event.attributes = parseAttributes(match[1]);
					if (event.attributes.RESOLUTION) event.attributes.RESOLUTION = parseResolution(event.attributes.RESOLUTION);
					if (event.attributes.BANDWIDTH) event.attributes.BANDWIDTH = parseInt(event.attributes.BANDWIDTH, 10);
					if (event.attributes["FRAME-RATE"]) event.attributes["FRAME-RATE"] = parseFloat(event.attributes["FRAME-RATE"]);
					if (event.attributes["PROGRAM-ID"]) event.attributes["PROGRAM-ID"] = parseInt(event.attributes["PROGRAM-ID"], 10);
				}
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-MEDIA:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "media"
				};
				if (match[1]) event.attributes = parseAttributes(match[1]);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-ENDLIST/.exec(newLine);
			if (match) {
				this.trigger("data", {
					type: "tag",
					tagType: "endlist"
				});
				return;
			}
			match = /^#EXT-X-DISCONTINUITY/.exec(newLine);
			if (match) {
				this.trigger("data", {
					type: "tag",
					tagType: "discontinuity"
				});
				return;
			}
			match = /^#EXT-X-PROGRAM-DATE-TIME:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "program-date-time"
				};
				if (match[1]) {
					event.dateTimeString = match[1];
					event.dateTimeObject = new Date(match[1]);
				}
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-KEY:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "key"
				};
				if (match[1]) {
					event.attributes = parseAttributes(match[1]);
					if (event.attributes.IV) {
						if (event.attributes.IV.substring(0, 2).toLowerCase() === "0x") event.attributes.IV = event.attributes.IV.substring(2);
						event.attributes.IV = event.attributes.IV.match(/.{8}/g);
						event.attributes.IV[0] = parseInt(event.attributes.IV[0], 16);
						event.attributes.IV[1] = parseInt(event.attributes.IV[1], 16);
						event.attributes.IV[2] = parseInt(event.attributes.IV[2], 16);
						event.attributes.IV[3] = parseInt(event.attributes.IV[3], 16);
						event.attributes.IV = new Uint32Array(event.attributes.IV);
					}
				}
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-START:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "start"
				};
				if (match[1]) {
					event.attributes = parseAttributes(match[1]);
					event.attributes["TIME-OFFSET"] = parseFloat(event.attributes["TIME-OFFSET"]);
					event.attributes.PRECISE = /YES/.test(event.attributes.PRECISE);
				}
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-CUE-OUT-CONT:(.*)?$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "cue-out-cont"
				};
				if (match[1]) event.data = match[1];
				else event.data = "";
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-CUE-OUT:(.*)?$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "cue-out"
				};
				if (match[1]) event.data = match[1];
				else event.data = "";
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-CUE-IN:?(.*)?$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "cue-in"
				};
				if (match[1]) event.data = match[1];
				else event.data = "";
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-SKIP:(.*)$/.exec(newLine);
			if (match && match[1]) {
				event = {
					type: "tag",
					tagType: "skip"
				};
				event.attributes = parseAttributes(match[1]);
				if (event.attributes.hasOwnProperty("SKIPPED-SEGMENTS")) event.attributes["SKIPPED-SEGMENTS"] = parseInt(event.attributes["SKIPPED-SEGMENTS"], 10);
				if (event.attributes.hasOwnProperty("RECENTLY-REMOVED-DATERANGES")) event.attributes["RECENTLY-REMOVED-DATERANGES"] = event.attributes["RECENTLY-REMOVED-DATERANGES"].split(TAB);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-PART:(.*)$/.exec(newLine);
			if (match && match[1]) {
				event = {
					type: "tag",
					tagType: "part"
				};
				event.attributes = parseAttributes(match[1]);
				["DURATION"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = parseFloat(event.attributes[key]);
				});
				["INDEPENDENT", "GAP"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = /YES/.test(event.attributes[key]);
				});
				if (event.attributes.hasOwnProperty("BYTERANGE")) event.attributes.byterange = parseByterange(event.attributes.BYTERANGE);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-SERVER-CONTROL:(.*)$/.exec(newLine);
			if (match && match[1]) {
				event = {
					type: "tag",
					tagType: "server-control"
				};
				event.attributes = parseAttributes(match[1]);
				[
					"CAN-SKIP-UNTIL",
					"PART-HOLD-BACK",
					"HOLD-BACK"
				].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = parseFloat(event.attributes[key]);
				});
				["CAN-SKIP-DATERANGES", "CAN-BLOCK-RELOAD"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = /YES/.test(event.attributes[key]);
				});
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-PART-INF:(.*)$/.exec(newLine);
			if (match && match[1]) {
				event = {
					type: "tag",
					tagType: "part-inf"
				};
				event.attributes = parseAttributes(match[1]);
				["PART-TARGET"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = parseFloat(event.attributes[key]);
				});
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-PRELOAD-HINT:(.*)$/.exec(newLine);
			if (match && match[1]) {
				event = {
					type: "tag",
					tagType: "preload-hint"
				};
				event.attributes = parseAttributes(match[1]);
				["BYTERANGE-START", "BYTERANGE-LENGTH"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) {
						event.attributes[key] = parseInt(event.attributes[key], 10);
						const subkey = key === "BYTERANGE-LENGTH" ? "length" : "offset";
						event.attributes.byterange = event.attributes.byterange || {};
						event.attributes.byterange[subkey] = event.attributes[key];
						delete event.attributes[key];
					}
				});
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-RENDITION-REPORT:(.*)$/.exec(newLine);
			if (match && match[1]) {
				event = {
					type: "tag",
					tagType: "rendition-report"
				};
				event.attributes = parseAttributes(match[1]);
				["LAST-MSN", "LAST-PART"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = parseInt(event.attributes[key], 10);
				});
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-DATERANGE:(.*)$/.exec(newLine);
			if (match && match[1]) {
				event = {
					type: "tag",
					tagType: "daterange"
				};
				event.attributes = parseAttributes(match[1]);
				["ID", "CLASS"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = String(event.attributes[key]);
				});
				["START-DATE", "END-DATE"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = new Date(event.attributes[key]);
				});
				["DURATION", "PLANNED-DURATION"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = parseFloat(event.attributes[key]);
				});
				["END-ON-NEXT"].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = /YES/i.test(event.attributes[key]);
				});
				[
					"SCTE35-CMD",
					" SCTE35-OUT",
					"SCTE35-IN"
				].forEach(function(key) {
					if (event.attributes.hasOwnProperty(key)) event.attributes[key] = event.attributes[key].toString(16);
				});
				const clientAttributePattern = /^X-([A-Z]+-)+[A-Z]+$/;
				for (const key in event.attributes) {
					if (!clientAttributePattern.test(key)) continue;
					const isHexaDecimal = /[0-9A-Fa-f]{6}/g.test(event.attributes[key]);
					const isDecimalFloating = /^\d+(\.\d+)?$/.test(event.attributes[key]);
					event.attributes[key] = isHexaDecimal ? event.attributes[key].toString(16) : isDecimalFloating ? parseFloat(event.attributes[key]) : String(event.attributes[key]);
				}
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-INDEPENDENT-SEGMENTS/.exec(newLine);
			if (match) {
				this.trigger("data", {
					type: "tag",
					tagType: "independent-segments"
				});
				return;
			}
			match = /^#EXT-X-I-FRAMES-ONLY/.exec(newLine);
			if (match) {
				this.trigger("data", {
					type: "tag",
					tagType: "i-frames-only"
				});
				return;
			}
			match = /^#EXT-X-CONTENT-STEERING:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "content-steering"
				};
				event.attributes = parseAttributes(match[1]);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-I-FRAME-STREAM-INF:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "i-frame-playlist"
				};
				event.attributes = parseAttributes(match[1]);
				if (event.attributes.URI) event.uri = event.attributes.URI;
				if (event.attributes.BANDWIDTH) event.attributes.BANDWIDTH = parseInt(event.attributes.BANDWIDTH, 10);
				if (event.attributes.RESOLUTION) event.attributes.RESOLUTION = parseResolution(event.attributes.RESOLUTION);
				if (event.attributes["AVERAGE-BANDWIDTH"]) event.attributes["AVERAGE-BANDWIDTH"] = parseInt(event.attributes["AVERAGE-BANDWIDTH"], 10);
				if (event.attributes["FRAME-RATE"]) event.attributes["FRAME-RATE"] = parseFloat(event.attributes["FRAME-RATE"]);
				this.trigger("data", event);
				return;
			}
			match = /^#EXT-X-DEFINE:(.*)$/.exec(newLine);
			if (match) {
				event = {
					type: "tag",
					tagType: "define"
				};
				event.attributes = parseAttributes(match[1]);
				this.trigger("data", event);
				return;
			}
			this.trigger("data", {
				type: "tag",
				data: newLine.slice(4)
			});
		});
	}
	/**
	* Add a parser for custom headers
	*
	* @param {Object}   options              a map of options for the added parser
	* @param {RegExp}   options.expression   a regular expression to match the custom header
	* @param {string}   options.customType   the custom type to register to the output
	* @param {Function} [options.dataParser] function to parse the line into an object
	* @param {boolean}  [options.segment]    should tag data be attached to the segment object
	*/
	addParser({ expression, customType, dataParser, segment }) {
		if (typeof dataParser !== "function") dataParser = (line) => line;
		this.customParsers.push((line) => {
			if (expression.exec(line)) {
				this.trigger("data", {
					type: "custom",
					data: dataParser(line),
					customType,
					segment
				});
				return true;
			}
		});
	}
	/**
	* Add a custom header mapper
	*
	* @param {Object}   options
	* @param {RegExp}   options.expression   a regular expression to match the custom header
	* @param {Function} options.map          function to translate tag into a different tag
	*/
	addTagMapper({ expression, map }) {
		const mapFn = (line) => {
			if (expression.test(line)) return map(line);
			return line;
		};
		this.tagMappers.push(mapFn);
	}
};
var camelCase = (str) => str.toLowerCase().replace(/-(\w)/g, (a) => a[1].toUpperCase());
var camelCaseKeys = function(attributes) {
	const result = {};
	Object.keys(attributes).forEach(function(key) {
		result[camelCase(key)] = attributes[key];
	});
	return result;
};
var setHoldBack = function(manifest) {
	const { serverControl, targetDuration, partTargetDuration } = manifest;
	if (!serverControl) return;
	const tag = "#EXT-X-SERVER-CONTROL";
	const hb = "holdBack";
	const phb = "partHoldBack";
	const minTargetDuration = targetDuration && targetDuration * 3;
	const minPartDuration = partTargetDuration && partTargetDuration * 2;
	if (targetDuration && !serverControl.hasOwnProperty(hb)) {
		serverControl[hb] = minTargetDuration;
		this.trigger("info", { message: `${tag} defaulting HOLD-BACK to targetDuration * 3 (${minTargetDuration}).` });
	}
	if (minTargetDuration && serverControl[hb] < minTargetDuration) {
		this.trigger("warn", { message: `${tag} clamping HOLD-BACK (${serverControl[hb]}) to targetDuration * 3 (${minTargetDuration})` });
		serverControl[hb] = minTargetDuration;
	}
	if (partTargetDuration && !serverControl.hasOwnProperty(phb)) {
		serverControl[phb] = partTargetDuration * 3;
		this.trigger("info", { message: `${tag} defaulting PART-HOLD-BACK to partTargetDuration * 3 (${serverControl[phb]}).` });
	}
	if (partTargetDuration && serverControl[phb] < minPartDuration) {
		this.trigger("warn", { message: `${tag} clamping PART-HOLD-BACK (${serverControl[phb]}) to partTargetDuration * 2 (${minPartDuration}).` });
		serverControl[phb] = minPartDuration;
	}
};
/**
* A parser for M3U8 files. The current interpretation of the input is
* exposed as a property `manifest` on parser objects. It's just two lines to
* create and parse a manifest once you have the contents available as a string:
*
* ```js
* var parser = new m3u8.Parser();
* parser.push(xhr.responseText);
* ```
*
* New input can later be applied to update the manifest object by calling
* `push` again.
*
* The parser attempts to create a usable manifest object even if the
* underlying input is somewhat nonsensical. It emits `info` and `warning`
* events during the parse if it encounters input that seems invalid or
* requires some property of the manifest object to be defaulted.
*
* @class Parser
* @param {Object} [opts] Options for the constructor, needed for substitutions
* @param {string} [opts.uri] URL to check for query params
* @param {Object} [opts.mainDefinitions] Definitions on main playlist that can be imported
* @extends Stream
*/
var Parser = class extends Stream {
	constructor(opts = {}) {
		super();
		this.lineStream = new LineStream();
		this.parseStream = new ParseStream();
		this.lineStream.pipe(this.parseStream);
		this.mainDefinitions = opts.mainDefinitions || {};
		this.params = new URL(opts.uri, "https://a.com").searchParams;
		this.lastProgramDateTime = null;
		const self = this;
		const uris = [];
		let currentUri = {};
		let currentMap;
		let key;
		let hasParts = false;
		const noop = function() {};
		const defaultMediaGroups = {
			"AUDIO": {},
			"VIDEO": {},
			"CLOSED-CAPTIONS": {},
			"SUBTITLES": {}
		};
		const widevineUuid = "urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed";
		let currentTimeline = 0;
		this.manifest = {
			allowCache: true,
			discontinuityStarts: [],
			dateRanges: [],
			iFramePlaylists: [],
			segments: []
		};
		let lastByterangeEnd = 0;
		let lastPartByterangeEnd = 0;
		const dateRangeTags = {};
		this.on("end", () => {
			if (currentUri.uri || !currentUri.parts && !currentUri.preloadHints) return;
			if (!currentUri.map && currentMap) currentUri.map = currentMap;
			if (!currentUri.key && key) currentUri.key = key;
			if (!currentUri.timeline && typeof currentTimeline === "number") currentUri.timeline = currentTimeline;
			this.manifest.preloadSegment = currentUri;
		});
		this.parseStream.on("data", function(entry) {
			let mediaGroup;
			let rendition;
			if (self.manifest.definitions) for (const def in self.manifest.definitions) {
				if (entry.uri) entry.uri = entry.uri.replace(`{$${def}}`, self.manifest.definitions[def]);
				if (entry.attributes) {
					for (const attr in entry.attributes) if (typeof entry.attributes[attr] === "string") entry.attributes[attr] = entry.attributes[attr].replace(`{$${def}}`, self.manifest.definitions[def]);
				}
			}
			({
				tag() {
					({
						version() {
							if (entry.version) this.manifest.version = entry.version;
						},
						"allow-cache"() {
							this.manifest.allowCache = entry.allowed;
							if (!("allowed" in entry)) {
								this.trigger("info", { message: "defaulting allowCache to YES" });
								this.manifest.allowCache = true;
							}
						},
						byterange() {
							const byterange = {};
							if ("length" in entry) {
								currentUri.byterange = byterange;
								byterange.length = entry.length;
								if (!("offset" in entry)) entry.offset = lastByterangeEnd;
							}
							if ("offset" in entry) {
								currentUri.byterange = byterange;
								byterange.offset = entry.offset;
							}
							lastByterangeEnd = byterange.offset + byterange.length;
						},
						endlist() {
							this.manifest.endList = true;
						},
						inf() {
							if (!("mediaSequence" in this.manifest)) {
								this.manifest.mediaSequence = 0;
								this.trigger("info", { message: "defaulting media sequence to zero" });
							}
							if (!("discontinuitySequence" in this.manifest)) {
								this.manifest.discontinuitySequence = 0;
								this.trigger("info", { message: "defaulting discontinuity sequence to zero" });
							}
							if (entry.title) currentUri.title = entry.title;
							if (entry.duration > 0) currentUri.duration = entry.duration;
							if (entry.duration === 0) {
								currentUri.duration = .01;
								this.trigger("info", { message: "updating zero segment duration to a small value" });
							}
							this.manifest.segments = uris;
						},
						key() {
							if (!entry.attributes) {
								this.trigger("warn", { message: "ignoring key declaration without attribute list" });
								return;
							}
							if (entry.attributes.METHOD === "NONE") {
								key = null;
								return;
							}
							if (!entry.attributes.URI) {
								this.trigger("warn", { message: "ignoring key declaration without URI" });
								return;
							}
							if (entry.attributes.KEYFORMAT === "com.apple.streamingkeydelivery") {
								this.manifest.contentProtection = this.manifest.contentProtection || {};
								this.manifest.contentProtection["com.apple.fps.1_0"] = { attributes: entry.attributes };
								return;
							}
							if (entry.attributes.KEYFORMAT === "com.microsoft.playready") {
								this.manifest.contentProtection = this.manifest.contentProtection || {};
								this.manifest.contentProtection["com.microsoft.playready"] = { uri: entry.attributes.URI };
								return;
							}
							if (entry.attributes.KEYFORMAT === widevineUuid) {
								if ([
									"SAMPLE-AES",
									"SAMPLE-AES-CTR",
									"SAMPLE-AES-CENC"
								].indexOf(entry.attributes.METHOD) === -1) {
									this.trigger("warn", { message: "invalid key method provided for Widevine" });
									return;
								}
								if (entry.attributes.METHOD === "SAMPLE-AES-CENC") this.trigger("warn", { message: "SAMPLE-AES-CENC is deprecated, please use SAMPLE-AES-CTR instead" });
								if (entry.attributes.URI.substring(0, 23) !== "data:text/plain;base64,") {
									this.trigger("warn", { message: "invalid key URI provided for Widevine" });
									return;
								}
								if (!(entry.attributes.KEYID && entry.attributes.KEYID.substring(0, 2) === "0x")) {
									this.trigger("warn", { message: "invalid key ID provided for Widevine" });
									return;
								}
								this.manifest.contentProtection = this.manifest.contentProtection || {};
								this.manifest.contentProtection["com.widevine.alpha"] = {
									attributes: {
										schemeIdUri: entry.attributes.KEYFORMAT,
										keyId: entry.attributes.KEYID.substring(2)
									},
									pssh: decodeB64ToUint8Array(entry.attributes.URI.split(",")[1])
								};
								return;
							}
							if (!entry.attributes.METHOD) this.trigger("warn", { message: "defaulting key method to AES-128" });
							key = {
								method: entry.attributes.METHOD || "AES-128",
								uri: entry.attributes.URI
							};
							if (typeof entry.attributes.IV !== "undefined") key.iv = entry.attributes.IV;
						},
						"media-sequence"() {
							if (!isFinite(entry.number)) {
								this.trigger("warn", { message: "ignoring invalid media sequence: " + entry.number });
								return;
							}
							this.manifest.mediaSequence = entry.number;
						},
						"discontinuity-sequence"() {
							if (!isFinite(entry.number)) {
								this.trigger("warn", { message: "ignoring invalid discontinuity sequence: " + entry.number });
								return;
							}
							this.manifest.discontinuitySequence = entry.number;
							currentTimeline = entry.number;
						},
						"playlist-type"() {
							if (!/VOD|EVENT/.test(entry.playlistType)) {
								this.trigger("warn", { message: "ignoring unknown playlist type: " + entry.playlist });
								return;
							}
							this.manifest.playlistType = entry.playlistType;
						},
						map() {
							currentMap = {};
							if (entry.uri) currentMap.uri = entry.uri;
							if (entry.byterange) currentMap.byterange = entry.byterange;
							if (key) currentMap.key = key;
						},
						"stream-inf"() {
							this.manifest.playlists = uris;
							this.manifest.mediaGroups = this.manifest.mediaGroups || defaultMediaGroups;
							if (!entry.attributes) {
								this.trigger("warn", { message: "ignoring empty stream-inf attributes" });
								return;
							}
							if (!currentUri.attributes) currentUri.attributes = {};
							extends_default(currentUri.attributes, entry.attributes);
						},
						media() {
							this.manifest.mediaGroups = this.manifest.mediaGroups || defaultMediaGroups;
							if (!(entry.attributes && entry.attributes.TYPE && entry.attributes["GROUP-ID"] && entry.attributes.NAME)) {
								this.trigger("warn", { message: "ignoring incomplete or missing media group" });
								return;
							}
							const mediaGroupType = this.manifest.mediaGroups[entry.attributes.TYPE];
							mediaGroupType[entry.attributes["GROUP-ID"]] = mediaGroupType[entry.attributes["GROUP-ID"]] || {};
							mediaGroup = mediaGroupType[entry.attributes["GROUP-ID"]];
							rendition = { default: /yes/i.test(entry.attributes.DEFAULT) };
							if (rendition.default) rendition.autoselect = true;
							else rendition.autoselect = /yes/i.test(entry.attributes.AUTOSELECT);
							if (entry.attributes.LANGUAGE) rendition.language = entry.attributes.LANGUAGE;
							if (entry.attributes.URI) rendition.uri = entry.attributes.URI;
							if (entry.attributes["INSTREAM-ID"]) rendition.instreamId = entry.attributes["INSTREAM-ID"];
							if (entry.attributes.CHARACTERISTICS) rendition.characteristics = entry.attributes.CHARACTERISTICS;
							if (entry.attributes.FORCED) rendition.forced = /yes/i.test(entry.attributes.FORCED);
							mediaGroup[entry.attributes.NAME] = rendition;
						},
						discontinuity() {
							currentTimeline += 1;
							currentUri.discontinuity = true;
							this.manifest.discontinuityStarts.push(uris.length);
						},
						"program-date-time"() {
							if (typeof this.manifest.dateTimeString === "undefined") {
								this.manifest.dateTimeString = entry.dateTimeString;
								this.manifest.dateTimeObject = entry.dateTimeObject;
							}
							currentUri.dateTimeString = entry.dateTimeString;
							currentUri.dateTimeObject = entry.dateTimeObject;
							const { lastProgramDateTime } = this;
							this.lastProgramDateTime = new Date(entry.dateTimeString).getTime();
							if (lastProgramDateTime === null) this.manifest.segments.reduceRight((programDateTime, segment) => {
								segment.programDateTime = programDateTime - segment.duration * 1e3;
								return segment.programDateTime;
							}, this.lastProgramDateTime);
						},
						targetduration() {
							if (!isFinite(entry.duration) || entry.duration < 0) {
								this.trigger("warn", { message: "ignoring invalid target duration: " + entry.duration });
								return;
							}
							this.manifest.targetDuration = entry.duration;
							setHoldBack.call(this, this.manifest);
						},
						start() {
							if (!entry.attributes || isNaN(entry.attributes["TIME-OFFSET"])) {
								this.trigger("warn", { message: "ignoring start declaration without appropriate attribute list" });
								return;
							}
							this.manifest.start = {
								timeOffset: entry.attributes["TIME-OFFSET"],
								precise: entry.attributes.PRECISE
							};
						},
						"cue-out"() {
							currentUri.cueOut = entry.data;
						},
						"cue-out-cont"() {
							currentUri.cueOutCont = entry.data;
						},
						"cue-in"() {
							currentUri.cueIn = entry.data;
						},
						"skip"() {
							this.manifest.skip = camelCaseKeys(entry.attributes);
							this.warnOnMissingAttributes_("#EXT-X-SKIP", entry.attributes, ["SKIPPED-SEGMENTS"]);
						},
						"part"() {
							hasParts = true;
							const segmentIndex = this.manifest.segments.length;
							const part = camelCaseKeys(entry.attributes);
							currentUri.parts = currentUri.parts || [];
							currentUri.parts.push(part);
							if (part.byterange) {
								if (!part.byterange.hasOwnProperty("offset")) part.byterange.offset = lastPartByterangeEnd;
								lastPartByterangeEnd = part.byterange.offset + part.byterange.length;
							}
							const partIndex = currentUri.parts.length - 1;
							this.warnOnMissingAttributes_(`#EXT-X-PART #${partIndex} for segment #${segmentIndex}`, entry.attributes, ["URI", "DURATION"]);
							if (this.manifest.renditionReports) this.manifest.renditionReports.forEach((r, i) => {
								if (!r.hasOwnProperty("lastPart")) this.trigger("warn", { message: `#EXT-X-RENDITION-REPORT #${i} lacks required attribute(s): LAST-PART` });
							});
						},
						"server-control"() {
							const attrs = this.manifest.serverControl = camelCaseKeys(entry.attributes);
							if (!attrs.hasOwnProperty("canBlockReload")) {
								attrs.canBlockReload = false;
								this.trigger("info", { message: "#EXT-X-SERVER-CONTROL defaulting CAN-BLOCK-RELOAD to false" });
							}
							setHoldBack.call(this, this.manifest);
							if (attrs.canSkipDateranges && !attrs.hasOwnProperty("canSkipUntil")) this.trigger("warn", { message: "#EXT-X-SERVER-CONTROL lacks required attribute CAN-SKIP-UNTIL which is required when CAN-SKIP-DATERANGES is set" });
						},
						"preload-hint"() {
							const segmentIndex = this.manifest.segments.length;
							const hint = camelCaseKeys(entry.attributes);
							const isPart = hint.type && hint.type === "PART";
							currentUri.preloadHints = currentUri.preloadHints || [];
							currentUri.preloadHints.push(hint);
							if (hint.byterange) {
								if (!hint.byterange.hasOwnProperty("offset")) {
									hint.byterange.offset = isPart ? lastPartByterangeEnd : 0;
									if (isPart) lastPartByterangeEnd = hint.byterange.offset + hint.byterange.length;
								}
							}
							const index = currentUri.preloadHints.length - 1;
							this.warnOnMissingAttributes_(`#EXT-X-PRELOAD-HINT #${index} for segment #${segmentIndex}`, entry.attributes, ["TYPE", "URI"]);
							if (!hint.type) return;
							for (let i = 0; i < currentUri.preloadHints.length - 1; i++) {
								const otherHint = currentUri.preloadHints[i];
								if (!otherHint.type) continue;
								if (otherHint.type === hint.type) this.trigger("warn", { message: `#EXT-X-PRELOAD-HINT #${index} for segment #${segmentIndex} has the same TYPE ${hint.type} as preload hint #${i}` });
							}
						},
						"rendition-report"() {
							const report = camelCaseKeys(entry.attributes);
							this.manifest.renditionReports = this.manifest.renditionReports || [];
							this.manifest.renditionReports.push(report);
							const index = this.manifest.renditionReports.length - 1;
							const required = ["LAST-MSN", "URI"];
							if (hasParts) required.push("LAST-PART");
							this.warnOnMissingAttributes_(`#EXT-X-RENDITION-REPORT #${index}`, entry.attributes, required);
						},
						"part-inf"() {
							this.manifest.partInf = camelCaseKeys(entry.attributes);
							this.warnOnMissingAttributes_("#EXT-X-PART-INF", entry.attributes, ["PART-TARGET"]);
							if (this.manifest.partInf.partTarget) this.manifest.partTargetDuration = this.manifest.partInf.partTarget;
							setHoldBack.call(this, this.manifest);
						},
						"daterange"() {
							this.manifest.dateRanges.push(camelCaseKeys(entry.attributes));
							const index = this.manifest.dateRanges.length - 1;
							this.warnOnMissingAttributes_(`#EXT-X-DATERANGE #${index}`, entry.attributes, ["ID", "START-DATE"]);
							const dateRange = this.manifest.dateRanges[index];
							if (dateRange.endDate && dateRange.startDate && new Date(dateRange.endDate) < new Date(dateRange.startDate)) this.trigger("warn", { message: "EXT-X-DATERANGE END-DATE must be equal to or later than the value of the START-DATE" });
							if (dateRange.duration && dateRange.duration < 0) this.trigger("warn", { message: "EXT-X-DATERANGE DURATION must not be negative" });
							if (dateRange.plannedDuration && dateRange.plannedDuration < 0) this.trigger("warn", { message: "EXT-X-DATERANGE PLANNED-DURATION must not be negative" });
							const endOnNextYes = !!dateRange.endOnNext;
							if (endOnNextYes && !dateRange.class) this.trigger("warn", { message: "EXT-X-DATERANGE with an END-ON-NEXT=YES attribute must have a CLASS attribute" });
							if (endOnNextYes && (dateRange.duration || dateRange.endDate)) this.trigger("warn", { message: "EXT-X-DATERANGE with an END-ON-NEXT=YES attribute must not contain DURATION or END-DATE attributes" });
							if (dateRange.duration && dateRange.endDate) {
								const newDateInSeconds = dateRange.startDate.getTime() + dateRange.duration * 1e3;
								this.manifest.dateRanges[index].endDate = new Date(newDateInSeconds);
							}
							if (!dateRangeTags[dateRange.id]) dateRangeTags[dateRange.id] = dateRange;
							else {
								for (const attribute in dateRangeTags[dateRange.id]) if (!!dateRange[attribute] && JSON.stringify(dateRangeTags[dateRange.id][attribute]) !== JSON.stringify(dateRange[attribute])) {
									this.trigger("warn", { message: "EXT-X-DATERANGE tags with the same ID in a playlist must have the same attributes values" });
									break;
								}
								const dateRangeWithSameId = this.manifest.dateRanges.findIndex((dateRangeToFind) => dateRangeToFind.id === dateRange.id);
								this.manifest.dateRanges[dateRangeWithSameId] = extends_default(this.manifest.dateRanges[dateRangeWithSameId], dateRange);
								dateRangeTags[dateRange.id] = extends_default(dateRangeTags[dateRange.id], dateRange);
								this.manifest.dateRanges.pop();
							}
						},
						"independent-segments"() {
							this.manifest.independentSegments = true;
						},
						"i-frames-only"() {
							this.manifest.iFramesOnly = true;
							this.requiredCompatibilityversion(this.manifest.version, 4);
						},
						"content-steering"() {
							this.manifest.contentSteering = camelCaseKeys(entry.attributes);
							this.warnOnMissingAttributes_("#EXT-X-CONTENT-STEERING", entry.attributes, ["SERVER-URI"]);
						},
						/** @this {Parser} */
						define() {
							this.manifest.definitions = this.manifest.definitions || {};
							const addDef = (n, v) => {
								if (n in this.manifest.definitions) {
									this.trigger("error", { message: `EXT-X-DEFINE: Duplicate name ${n}` });
									return;
								}
								this.manifest.definitions[n] = v;
							};
							if ("QUERYPARAM" in entry.attributes) {
								if ("NAME" in entry.attributes || "IMPORT" in entry.attributes) {
									this.trigger("error", { message: "EXT-X-DEFINE: Invalid attributes" });
									return;
								}
								const val = this.params.get(entry.attributes.QUERYPARAM);
								if (!val) {
									this.trigger("error", { message: `EXT-X-DEFINE: No query param ${entry.attributes.QUERYPARAM}` });
									return;
								}
								addDef(entry.attributes.QUERYPARAM, decodeURIComponent(val));
								return;
							}
							if ("NAME" in entry.attributes) {
								if ("IMPORT" in entry.attributes) {
									this.trigger("error", { message: "EXT-X-DEFINE: Invalid attributes" });
									return;
								}
								if (!("VALUE" in entry.attributes) || typeof entry.attributes.VALUE !== "string") {
									this.trigger("error", { message: `EXT-X-DEFINE: No value for ${entry.attributes.NAME}` });
									return;
								}
								addDef(entry.attributes.NAME, entry.attributes.VALUE);
								return;
							}
							if ("IMPORT" in entry.attributes) {
								if (!this.mainDefinitions[entry.attributes.IMPORT]) {
									this.trigger("error", { message: `EXT-X-DEFINE: No value ${entry.attributes.IMPORT} to import, or IMPORT used on main playlist` });
									return;
								}
								addDef(entry.attributes.IMPORT, this.mainDefinitions[entry.attributes.IMPORT]);
								return;
							}
							this.trigger("error", { message: "EXT-X-DEFINE: No attribute" });
						},
						"i-frame-playlist"() {
							this.manifest.iFramePlaylists.push({
								attributes: entry.attributes,
								uri: entry.uri,
								timeline: currentTimeline
							});
							this.warnOnMissingAttributes_("#EXT-X-I-FRAME-STREAM-INF", entry.attributes, ["BANDWIDTH", "URI"]);
						}
					}[entry.tagType] || noop).call(self);
				},
				uri() {
					currentUri.uri = entry.uri;
					uris.push(currentUri);
					if (this.manifest.targetDuration && !("duration" in currentUri)) {
						this.trigger("warn", { message: "defaulting segment duration to the target duration" });
						currentUri.duration = this.manifest.targetDuration;
					}
					if (key) currentUri.key = key;
					currentUri.timeline = currentTimeline;
					if (currentMap) currentUri.map = currentMap;
					lastPartByterangeEnd = 0;
					if (this.lastProgramDateTime !== null) {
						currentUri.programDateTime = this.lastProgramDateTime;
						this.lastProgramDateTime += currentUri.duration * 1e3;
					}
					currentUri = {};
				},
				comment() {},
				custom() {
					if (entry.segment) {
						currentUri.custom = currentUri.custom || {};
						currentUri.custom[entry.customType] = entry.data;
					} else {
						this.manifest.custom = this.manifest.custom || {};
						this.manifest.custom[entry.customType] = entry.data;
					}
				}
			})[entry.type].call(self);
		});
	}
	requiredCompatibilityversion(currentVersion, targetVersion) {
		if (currentVersion < targetVersion || !currentVersion) this.trigger("warn", { message: `manifest must be at least version ${targetVersion}` });
	}
	warnOnMissingAttributes_(identifier, attributes, required) {
		const missing = [];
		required.forEach(function(key) {
			if (!attributes.hasOwnProperty(key)) missing.push(key);
		});
		if (missing.length) this.trigger("warn", { message: `${identifier} lacks required attribute(s): ${missing.join(", ")}` });
	}
	/**
	* Parse the input string and update the manifest object.
	*
	* @param {string} chunk a potentially incomplete portion of the manifest
	*/
	push(chunk) {
		this.lineStream.push(chunk);
	}
	/**
	* Flush any remaining input. This can be handy if the last line of an M3U8
	* manifest did not contain a trailing newline but the file has been
	* completely received.
	*/
	end() {
		this.lineStream.push("\n");
		if (this.manifest.dateRanges.length && this.lastProgramDateTime === null) this.trigger("warn", { message: "A playlist with EXT-X-DATERANGE tag must contain atleast one EXT-X-PROGRAM-DATE-TIME tag" });
		this.lastProgramDateTime = null;
		this.trigger("end");
	}
	/**
	* Add an additional parser for non-standard tags
	*
	* @param {Object}   options              a map of options for the added parser
	* @param {RegExp}   options.expression   a regular expression to match the custom header
	* @param {string}   options.customType   the custom type to register to the output
	* @param {Function} [options.dataParser] function to parse the line into an object
	* @param {boolean}  [options.segment]    should tag data be attached to the segment object
	*/
	addParser(options) {
		this.parseStream.addParser(options);
	}
	/**
	* Add a custom header mapper
	*
	* @param {Object}   options
	* @param {RegExp}   options.expression   a regular expression to match the custom header
	* @param {Function} options.map          function to translate tag into a different tag
	*/
	addTagMapper(options) {
		this.parseStream.addTagMapper(options);
	}
};
// src/manifest/properties.ts
/**
* A variant's properties, each as the manifest states it. A missing
* `BANDWIDTH` says nothing about the rest: a resolution or a codec string is
* read the same by every peer whether it is there or not. See
* specs/segment-identity.md.
*/
function videoStreamProperties(a) {
	return {
		bitrate: a.bandwidth ?? 0,
		codecs: a.codecs,
		width: a.width,
		height: a.height,
		frameRate: a.frameRate,
		videoRange: a.videoRange
	};
}
/**
* An alternate video rendition — a camera angle with a playlist of its own.
* RFC 8216 gives it the characteristics of the variant that references its
* group, so the variant's attributes are its properties, and the rendition's
* own `NAME` and `LANGUAGE` are what tell it from the variant.
*/
function videoRenditionProperties(a, rendition) {
	return {
		...videoStreamProperties(a),
		language: rendition.language,
		name: rendition.name
	};
}
/** An alternate audio rendition; bitrate is 0 by convention across players. */
function audioStreamProperties(a) {
	return {
		bitrate: 0,
		codecs: a.codecs,
		language: a.language,
		channels: a.channels,
		name: a.name
	};
}
// src/manifest/hls.ts
/**
* HLS tokenizer over m3u8-parser. Produces `ParsedManifest`; interprets
* nothing. Two things are added on top of the library from the master's text:
* `CHANNELS` on `EXT-X-MEDIA`, which m3u8-parser drops, and the order of the
* renditions in a group, which its name-keyed object can lose.
*
* A master's streams get their default stream IDs here: the type and the
* index among the master's streams of that type (`main0`, `secondary1`). See
* specs/segment-identity.md, "HLS: the stream's place in the master".
*
* Only video and audio are streams. A master's subtitle renditions and
* I-frame playlists are not, and are reported by URL instead so that the
* registry knows their media playlists when they arrive; an I-frame media
* playlist says so itself. See specs/manifest-registry.md, "Segments core
* does not register".
*/
var hlsManifestParser = {
	protocol: "hls",
	canParse(text) {
		return /^\s*#EXTM3U/.test(text);
	},
	parse(text, url) {
		const parser = new Parser();
		parser.addTagMapper({
			expression: /^#EXT-X-CUE-OUT(-CONT)?$/,
			map: (line) => `${line}:`
		});
		parser.push(text);
		parser.end();
		const { manifest } = parser;
		if (manifest.playlists?.length) return {
			protocol: "hls",
			url,
			...masterStreams(manifest, text, url)
		};
		if (manifest.iFramesOnly) return {
			protocol: "hls",
			url,
			streams: []
		};
		return {
			protocol: "hls",
			url,
			streams: [mediaStream(manifest, url)]
		};
	}
};
/**
* Every playlist a master names with a URI that is not one of its streams:
* I-frame playlists, subtitle renditions, and the renditions of any group no
* variant references — nothing plays those, and declared they would take an
* index from a stream that plays. One rule for all of them: a URI a declared
* stream already has is that stream's, however else the master labels it.
* Closed captions ride inside the variants and name no playlist.
*/
function excludedPlaylists(manifest, url, declared) {
	const named = [];
	for (const { uri } of manifest.iFramePlaylists ?? []) if (uri) named.push(uri);
	const mediaGroups = manifest.mediaGroups ?? {};
	for (const type of [
		"SUBTITLES",
		"VIDEO",
		"AUDIO"
	]) {
		const groups = mediaGroups[type] ?? {};
		for (const groupId of Object.keys(groups)) {
			const renditions = groups[groupId];
			for (const name of Object.keys(renditions)) {
				const { uri } = renditions[name];
				if (uri) named.push(uri);
			}
		}
	}
	const urls = /* @__PURE__ */ new Set();
	for (const uri of named) {
		const key = resolveUrl(uri, url);
		if (!declared.has(key)) urls.add(key);
	}
	return Array.from(urls);
}
function masterStreams(manifest, text, url) {
	const streams = [];
	const mediaTags = scanMediaTags(text);
	const counts = {
		main: 0,
		secondary: 0
	};
	const declare = (stream) => {
		const index = counts[stream.type]++;
		streams.push({
			...stream,
			streamId: `${stream.type}${index}`,
			index
		});
	};
	const referencedAudioGroups = /* @__PURE__ */ new Set();
	const videoAttributesByGroup = /* @__PURE__ */ new Map();
	const keys = /* @__PURE__ */ new Set();
	for (const playlist of manifest.playlists ?? []) {
		const a = playlist.attributes;
		const attributes = variantAttributes(a);
		if (a.AUDIO) referencedAudioGroups.add(a.AUDIO);
		if (a.VIDEO && !videoAttributesByGroup.has(a.VIDEO)) videoAttributesByGroup.set(a.VIDEO, attributes);
		const key = resolveUrl(playlist.uri, url);
		if (keys.has(key)) continue;
		keys.add(key);
		declare({
			key,
			type: "main",
			properties: videoStreamProperties(attributes),
			indexSource: { kind: "manifest" }
		});
	}
	const videoGroups = manifest.mediaGroups?.VIDEO ?? {};
	for (const [groupId, attributes] of videoAttributesByGroup) {
		const renditions = videoGroups[groupId] ?? {};
		for (const name of mediaTags.namesInOrder("VIDEO", groupId, renditions)) {
			const rendition = renditions[name];
			if (!rendition.uri) continue;
			const key = resolveUrl(rendition.uri, url);
			if (keys.has(key)) continue;
			keys.add(key);
			declare({
				key,
				type: "main",
				properties: videoRenditionProperties(attributes, {
					name,
					language: rendition.language
				}),
				indexSource: { kind: "manifest" }
			});
		}
	}
	const audioGroups = manifest.mediaGroups?.AUDIO ?? {};
	for (const groupId of referencedAudioGroups) {
		const renditions = audioGroups[groupId] ?? {};
		for (const name of mediaTags.namesInOrder("AUDIO", groupId, renditions)) {
			const rendition = renditions[name];
			if (!rendition.uri) continue;
			const key = resolveUrl(rendition.uri, url);
			if (keys.has(key)) continue;
			keys.add(key);
			declare({
				key,
				type: "secondary",
				properties: audioStreamProperties({
					language: rendition.language,
					channels: mediaTags.channels.get(`${groupId} ${name}`),
					name
				}),
				indexSource: { kind: "manifest" }
			});
		}
	}
	return {
		streams,
		excludedPlaylists: excludedPlaylists(manifest, url, keys)
	};
}
function variantAttributes(a) {
	return {
		bandwidth: a.BANDWIDTH,
		codecs: a.CODECS,
		width: a.RESOLUTION?.width,
		height: a.RESOLUTION?.height,
		frameRate: a["FRAME-RATE"],
		videoRange: a["VIDEO-RANGE"]
	};
}
/**
* The tags before a segment that can mark an ad break, or `undefined` where
* there are none. A cue's value can be empty (`#EXT-X-CUE-IN`), so presence
* is told by `undefined`, not by truth.
*/
function markersOf(s) {
	const { discontinuity = false, cueOut, cueOutCont, cueIn } = s;
	if (!discontinuity && cueOut === void 0 && cueOutCont === void 0 && cueIn === void 0) return;
	return {
		discontinuity,
		cueOut,
		cueOutCont,
		cueIn
	};
}
function mediaStream(manifest, url) {
	const mediaSequence = manifest.mediaSequence ?? 0;
	const parsedSegments = manifest.segments ?? [];
	const segments = parsedSegments.map((s, index) => ({
		url: resolveUrl(s.uri, url),
		byteRange: byteRangeFromOffsetLength(s.byterange),
		duration: s.duration,
		sequence: mediaSequence + index,
		programDateTime: s.programDateTime,
		hls: markersOf(s)
	}));
	const maps = new Set(parsedSegments.map((s) => s.map));
	const initSegments = [];
	for (const map of maps) {
		if (!map) continue;
		initSegments.push({
			url: resolveUrl(map.uri, url),
			byteRange: byteRangeFromOffsetLength(map.byterange)
		});
	}
	return {
		key: url,
		type: "main",
		properties: { bitrate: 0 },
		segments,
		initSegments: distinctInitSegments(initSegments),
		indexSource: { kind: "manifest" },
		isLive: manifest.endList !== true && manifest.playlistType !== "VOD"
	};
}
/**
* Reads what m3u8-parser does not keep from the master's `EXT-X-MEDIA` tags:
* `CHANNELS` of each audio rendition, keyed by `${GROUP-ID} ${NAME}`, and the
* order of the renditions in each group. m3u8-parser keys a group's
* renditions by `NAME` in an object, and an object lists integer-like keys
* (`NAME="1"`) before the others and in numeric order, not in the master's.
*/
function scanMediaTags(text) {
	const channels = /* @__PURE__ */ new Map();
	const names = /* @__PURE__ */ new Map();
	for (const line of text.split(/\r?\n/)) {
		if (!line.startsWith("#EXT-X-MEDIA:")) continue;
		const attrs = parseAttributeList(line.slice(13));
		const type = attrs.get("TYPE");
		const groupId = attrs.get("GROUP-ID");
		const name = attrs.get("NAME");
		if (!type || groupId === void 0 || name === void 0) continue;
		const group = `${type} ${groupId}`;
		names.set(group, [...names.get(group) ?? [], name]);
		const channelCount = attrs.get("CHANNELS");
		if (type === "AUDIO" && channelCount) channels.set(`${groupId} ${name}`, channelCount);
	}
	return {
		channels,
		/** The names of a group's renditions in the master's order. */
		namesInOrder(type, groupId, renditions) {
			const ordered = new Set((names.get(`${type} ${groupId}`) ?? []).filter((name) => Object.prototype.hasOwnProperty.call(renditions, name)));
			for (const name of Object.keys(renditions)) ordered.add(name);
			return Array.from(ordered);
		}
	};
}
/** RFC 8216 attribute list: `KEY=VALUE,KEY="quoted, value"`. */
function parseAttributeList(list) {
	const attrs = /* @__PURE__ */ new Map();
	const re = /([A-Z0-9-]+)=("(?:[^"\\]|\\.)*"|[^,]*)/g;
	let match;
	while ((match = re.exec(list)) !== null) {
		const raw = match[2];
		attrs.set(match[1], raw.startsWith("\"") ? raw.slice(1, -1) : raw);
	}
	return attrs;
}
var debug = import_browser.default;
export { Core, CoreRequestError, DEFAULT_URGENT_BUFFER_THRESHOLD, INITIAL_LIVE_DELAY, PEER_PROTOCOL_VERSION, PeerConnectError, PeerError, PeerWarning, RequestError, TrackerError, TrackerWarning, TypedError, buildStreamSwarmId, byteRangeFromHalfOpen, byteRangeFromRangeHeader, computeInfoHash, debug, downloadTimeMs, getBufferAhead, getPlaybackStateFromMediaElement, hlsManifestParser, liveDelayFor, liveDelayForSegments, liveDelayFromWindow, maxLiveLatencyFor, playerBufferFor, runAll, trackMediaElementPlayback, urgentBufferThresholdFor };

//# sourceMappingURL=p2p-media-loader-core-hls.es.js.map