/* Part of Wayfarer. MPL 2.0.
 * The ad blocker: EasyList, read by Ghostery's engine (MPL 2.0) on this computer. Requests are answered here and in
 * WayfarerGuard; the empty places adverts leave are closed by a style sheet that pages can't see. */
const LIST = "https://easylist.to/easylist/easylist.txt", DAYS = 4;
const C = Ci.nsIContentPolicy, TYPES = { [C.TYPE_SCRIPT]: "script", [C.TYPE_IMAGE]: "image", [C.TYPE_IMAGESET]: "image", [C.TYPE_OBJECT]: "object", [C.TYPE_SUBDOCUMENT]: "sub_frame", [C.TYPE_XMLHTTPREQUEST]: "xmlhttprequest", [C.TYPE_FETCH]: "xmlhttprequest", [C.TYPE_MEDIA]: "media", [C.TYPE_WEBSOCKET]: "websocket", [C.TYPE_PING]: "ping", [C.TYPE_BEACON]: "ping" };
const P = Services.prefs;
const sound = s => s.startsWith("[Adblock") && s.length > 2e5;

export const WayfarerAds = {
  engine: null, Request: null, ok: new Set(),
  get on() { return P.getBoolPref("wayfarer.ads", true); },
  file(n) { return PathUtils.join(PathUtils.profileDir, "wayfarer-adverts" + n); },

  async start() {
    if (this.started) return;
    this.started = true;
    const read = () => { try { this.ok = new Set(JSON.parse(P.getStringPref("wayfarer.adsOk", "[]"))); } catch { this.ok = new Set(); } };
    read(); P.addObserver("wayfarer.adsOk", read);
    ChromeUtils.registerWindowActor("WayfarerHide", {
      parent: { esModuleURI: "chrome://browser/content/wayfarer/WayfarerHideParent.sys.mjs" },
      child: { esModuleURI: "chrome://browser/content/wayfarer/WayfarerHideChild.sys.mjs", events: { DOMContentLoaded: {}, load: { capture: true } } },
      matches: ["https://*/*", "http://*/*"], allFrames: true,
    });
    const run = () => this.keep().catch(e => console.error("Wayfarer: adverts", e));
    P.addObserver("wayfarer.ads", run);
    const t = Cc["@mozilla.org/timer;1"].createInstance(Ci.nsITimer);
    t.initWithCallback(run, 6 * 36e5, Ci.nsITimer.TYPE_REPEATING_SLACK); this._timer = t;
    await run();
  },
  /* Loads what was kept, and asks for a new list when that is due. */
  async keep(from = LIST) {
    if (!this.on) return;
    const { FiltersEngine, Request } = ChromeUtils.importESModule("chrome://browser/content/wayfarer/adblocker.sys.mjs");
    this.Request = Request;
    const bin = this.file(".bin");
    if (!this.engine) try { this.engine = FiltersEngine.deserialize(await IOUtils.read(bin)); } catch {}
    let age = Infinity; try { age = Date.now() - (await IOUtils.stat(bin)).lastModified; } catch {}
    if (age < DAYS * 864e5 && this.engine) return;
    const s = await (await fetch(from, { credentials: "omit", cache: "no-store" })).text();
    if (!sound(s)) return;
    await new Promise(r => ChromeUtils.idleDispatch(r, { timeout: 4000 }));
    this.engine = FiltersEngine.parse(s, { enableCompression: false, loadCosmeticFilters: true, integrityCheck: true });
    await IOUtils.write(bin, this.engine.serialize(), { tmpPath: bin + ".new" });
  },
  spared(host) { return this.ok.has(host.replace(/^www\./, "")); },
  /* An advert's owner, or null. */
  match(url, page, host, type) {
    if (!this.engine || !this.on || !page || this.spared(host)) return null;
    const q = this.Request.fromRawDetails({ url, sourceUrl: page, type: TYPES[type] || "other" });
    return this.engine.match(q).match ? q.domain || q.hostname : null;
  },
  hide(url, names) {
    if (!this.engine || !this.on) return "";
    let u; try { u = new URL(url); } catch { return ""; }
    const domain = this.Request.fromRawDetails({ url }).domain;
    const c = this.engine.getCosmeticsFilters({ url, hostname: u.hostname, domain, ...names, getBaseRules: false, getInjectionRules: false, getExtendedRules: false, getRulesFromDOM: true, getRulesFromHostname: true, injectPureHasSafely: false });
    return c.styles || "";
  },
};
