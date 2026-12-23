/* Part of Wayfarer. MPL 2.0. */
"use strict";
const P = Services.prefs, { WayfarerGuard } = ChromeUtils.importESModule("chrome://browser/content/wayfarer/WayfarerGuard.sys.mjs"), { AppConstants } = ChromeUtils.importESModule("resource://gre/modules/AppConstants.sys.mjs");
const h = (t, p = {}, ...k) => { const [n, ...c] = t.split("."), e = document.createElement(n || "div"); if (c.length) e.className = c.join(" "); for (const [a, v] of Object.entries(p)) if (a.length > 2 && a.startsWith("on")) e.addEventListener(a.slice(2), v); else if (a === "style") e.style.cssText = v; else if (v === true) e.setAttribute(a, ""); else if (v !== false && v != null) e.setAttribute(a, v); e.append(...k.flat(9).filter(x => x != null)); return e; };
// Windows keeps the choice to itself: Wayfarer signs itself up as a browser for this person and opens the page where they pick it
const makeDefault = () => {
  if (AppConstants.platform !== "win") return ShellService.setDefaultBrowser(false);
  const exe = Services.dirsvc.get("XREExeF", Ci.nsIFile).path, put = (path, o) => { const k = Cc["@mozilla.org/windows-registry-key;1"].createInstance(Ci.nsIWindowsRegKey); k.create(k.ROOT_KEY_CURRENT_USER, path, k.ACCESS_WRITE); for (const [n, v] of Object.entries(o)) k.writeStringValue(n, v); k.close(); };
  const C = "Software\\Clients\\StartMenuInternet\\Wayfarer", K = "Software\\Classes\\WayfarerHTML", icon = `${exe},0`;
  put(K, { "": "Web Page", "FriendlyTypeName": "Web Page", "URL Protocol": "" }); put(K + "\\DefaultIcon", { "": icon }); put(K + "\\shell\\open\\command", { "": `"${exe}" -osint -url "%1"` });
  put(C, { "": "Wayfarer" }); put(C + "\\DefaultIcon", { "": icon }); put(C + "\\shell\\open\\command", { "": `"${exe}"` });
  put(C + "\\Capabilities", { ApplicationName: "Wayfarer", ApplicationIcon: icon, ApplicationDescription: "A quiet, private browser" }); put(C + "\\Capabilities\\StartMenu", { StartMenuInternet: "Wayfarer" });
  put(C + "\\Capabilities\\URLAssociations", { http: "WayfarerHTML", https: "WayfarerHTML" }); put(C + "\\Capabilities\\FileAssociations", { ".htm": "WayfarerHTML", ".html": "WayfarerHTML", ".xhtml": "WayfarerHTML", ".svg": "WayfarerHTML", ".webp": "WayfarerHTML", ".pdf": "WayfarerHTML" });
  put("Software\\RegisteredApplications", { Wayfarer: C + "\\Capabilities" });
  Cc["@mozilla.org/uriloader/external-protocol-service;1"].getService(Ci.nsIExternalProtocolService).loadURI(Services.io.newURI("ms-settings:defaultapps?registeredAppUser=Wayfarer"), Services.scriptSecurityManager.getSystemPrincipal());
};
const { ShellService } = ChromeUtils.importESModule("moz-src:///browser/components/shell/ShellService.sys.mjs");
const row = (a, b, c) => h("div.row", {}, h("div", {}, h("b", {}, a), b ? h("small", {}, b) : null), c);
const group = (t, ...r) => [h("h2", {}, t), h("div.group", {}, ...r)];
const sw = (a, b, get, set) => { const s = h("button.sw", { role: "switch", "aria-label": a, "aria-checked": String(get()), onclick: () => { set(!get()); s.setAttribute("aria-checked", String(get())); } }); return row(a, b, s); };
const bool = (a, b, p) => sw(a, b, () => P.getBoolPref(p, false), v => P.setBoolPref(p, v));
const many = (a, b, on, off) => sw(a, b, () => Object.entries(on).every(([k, v]) => (typeof v === "boolean" ? P.getBoolPref(k, !v) : P.getIntPref(k, -9)) === v), v => { for (const [k, x] of Object.entries(v ? on : off)) typeof x === "boolean" ? P.setBoolPref(k, x) : P.setIntPref(k, x); });
const seg = (l, now, set) => { const e = h("div.seg", {}, l.map(([n, v]) => h("button", { on: v === now(), onclick: ev => { set(v); for (const b of e.children) b.toggleAttribute("on", b === ev.currentTarget); } }, n))); return e; };
const str = p => () => P.getStringPref(p, ""), put = p => v => P.setStringPref(p, v), W = browsingContext.topChromeWindow;
(async () => {
  const S = await WayfarerGuard.shell(), mac = AppConstants.platform === "macosx";
  const styles = [...(S ? [["Simple Shell", "match", 0]] : []), ["Golden Gate", "goldengate", 0], ["Tahoe", "tahoe", 1], ["Sequoia", "sequoia", 2], ["Sonoma", "sonoma", 3], ["Ventura", "ventura", 4]];
  const cur = () => { const s = P.getStringPref("wayfarer.style", "match"); return s === "match" && !S ? "goldengate" : s; };
  const st = h("div.styles", {}, styles.map(([n, v, l]) => h("button", { on: v === cur(), onclick: e => { P.setStringPref("wayfarer.style", v); for (const b of st.children) b.toggleAttribute("on", b === e.currentTarget); } }, h("i", { style: `--l:url(land/${l}-false.jpg)` }), n)));
  const LV = ["Nothing is stopped or counted.", "Stops known trackers. Almost every site still works.", "Also stops embedded posts, comments and chat boxes that follow you."], says = h("small", {}, LV[P.getIntPref("wayfarer.level", 2)]);
  const lvl = h("div.row", {}, h("div", {}, h("b", {}, "Tracker prevention"), says), seg([["Light", 0], ["Moderate", 1], ["Strict", 2]], () => P.getIntPref("wayfarer.level", 2), v => { P.setIntPref("wayfarer.level", v); says.textContent = LV[v]; }));
  const btn = (t, f) => h("button.btn", { onclick: f }, t);
  document.querySelector("main").append(h("h1", {}, "Settings"), ...[
    group("General",
      sw("Reopen last time’s tabs", "When Wayfarer starts", () => P.getIntPref("browser.startup.page", 1) === 3, v => P.setIntPref("browser.startup.page", v ? 3 : 1)),
      row("Default browser", "Your system asks you to confirm the change", btn("Make Default…", makeDefault)),
      row("Bring data from another browser", "Bookmarks, history and more, from Firefox, Chrome, Edge and others", btn("Choose…", () => W.Wayfarer.bring())),
      row("Search engine, downloads, languages and more", "The engine’s own settings", btn("Open…", () => W.openPreferences()))),
    group("Appearance", st, row("Colors", "Also what websites are asked to use", seg([["Auto", "auto"], ["Light", "light"], ["Dark", "dark"]], str("wayfarer.look"), put("wayfarer.look"))),
      mac ? null : row("Window buttons", "On the left as on a Mac, or on the right as on Windows", seg([["Auto", "auto"], ["Left", "left"], ["Right", "right"]], str("wayfarer.buttons"), put("wayfarer.buttons")))),
    group("Privacy", lvl,
      bool("Block ads", "Adverts never load. You can allow them for a site under the shield", "wayfarer.ads"),
      bool("Always try the encrypted page first", "And ask before opening one without encryption", "dom.security.https_only_mode"),
      bool("Clean links", "Removes the tails like utm_source and fbclid that follow you from site to site", "privacy.query_stripping.enabled"),
      many("Keep each site’s cookies to itself", "Sites can’t read what others stored about you", { "network.cookie.cookieBehavior": 5 }, { "network.cookie.cookieBehavior": 4 }),
      many("Blur your browser’s fingerprint", "Hides fonts and hardware details used to recognize you", { "privacy.fingerprintingProtection": true }, { "privacy.fingerprintingProtection": false }),
      bool("Ask websites not to sell or share your data", "Sends the Global Privacy Control signal", "privacy.globalprivacycontrol.enabled"),
      many("Turn down notification requests", "Sites don’t get to ask", { "permissions.default.desktop-notification": 2 }, { "permissions.default.desktop-notification": 0 }),
      bool("Hide your network address in calls", "Turn off if a video call won’t connect", "media.peerconnection.ice.default_address_only"),
      many("Tell sites less about where you came from", "Other sites see only the name of the last one", { "network.http.referer.XOriginTrimmingPolicy": 2 }, { "network.http.referer.XOriginTrimmingPolicy": 0 }),
      sw("Remember history", "Kept only on this computer; also used for suggestions", () => P.getBoolPref("places.history.enabled", true), v => P.setBoolPref("places.history.enabled", v)),
      bool("Offer to save passwords", "Kept on this computer. Set a primary password in the engine’s settings", "signon.rememberSignons"),
      row("Browsing data", "History, cookies, sign-ins and stored files", btn("Clear…", () => W.Sanitizer.showUI(W)))),
    group("Services by others, off until you want them",
      many("Warn about dangerous sites and files", "Google Safe Browsing. Lists come from Google, and unusual downloads are checked there", { "browser.safebrowsing.malware.enabled": true, "browser.safebrowsing.phishing.enabled": true, "browser.safebrowsing.downloads.enabled": true }, { "browser.safebrowsing.malware.enabled": false, "browser.safebrowsing.phishing.enabled": false, "browser.safebrowsing.downloads.enabled": false }),
      row("Extensions", "Firefox extensions work. Mozilla’s shop is contacted only when you open it", btn("Open…", () => W.BrowserAddonUI.openAddonsMgr("addons://list/extension")))),
    group("Drastic Measures",
      many("Forget everything when closing", "Signs you out of every site and empties the history each time", { "privacy.sanitize.sanitizeOnShutdown": true, "privacy.clearOnShutdown_v2.browsingHistoryAndDownloads": true, "privacy.clearOnShutdown_v2.cookiesAndStorage": true, "privacy.clearOnShutdown_v2.cache": true }, { "privacy.sanitize.sanitizeOnShutdown": false }),
      bool("Look like everyone else", "The strongest fingerprint protection. Windows open small, times are in UTC, some sites break", "privacy.resistFingerprinting"),
      sw("Block all JavaScript", "Very private and very quiet. Most sites stop working properly", () => !P.getBoolPref("javascript.enabled", true), v => P.setBoolPref("javascript.enabled", !v))),
    group("Performance",
      S?.lite ? row("Lite mode", "Turned on by Simple Shell, for an easy time on this computer", null) : bool("Lite mode", "No animations and plain panels, for older computers", "wayfarer.lite"),
      many("Fewer processes", "Uses less memory. Sites share processes, which is slightly less strict about keeping them apart", { "dom.ipc.processCount": 2 }, { "dom.ipc.processCount": 4 })),
    group("About", mac || AppConstants.platform !== "win" ? null : bool("Keep Wayfarer up to date", W.Wayfarer?.fresh() || "New versions come from GitHub and go in when you close Wayfarer", "wayfarer.update"), row(`Wayfarer, Firefox edition ${"%WF%"}`, `Built on Firefox ${AppConstants.MOZ_APP_VERSION_DISPLAY}, with everything that talks to Mozilla taken out. Not made or endorsed by Mozilla`, btn("Open GitHub", () => W.gBrowser.selectedTab = W.gBrowser.addTrustedTab("https://github.com/gdnarrator-sketch/wayfarer")))),
  ].flat(2).filter(Boolean));
})();
