/* Part of Wayfarer. MPL 2.0.
 * Watches every request before it leaves: known trackers are turned away and counted, and nothing
 * of the browser's own talks to Mozilla. */
import { WayfarerAds } from "chrome://browser/content/wayfarer/WayfarerAds.sys.mjs";
const lazy = {};
ChromeUtils.defineESModuleGetters(lazy, { PrivateBrowsingUtils: "resource://gre/modules/PrivateBrowsingUtils.sys.mjs" });

const MOZ = /(^|\.)(mozilla\.(org|com|net)|firefox\.com|mozaws\.net|mozgcp\.net|mozilla\.fastly-edge\.com|getpocket\.com|cdn\.mozilla\.net|prod\.webservices\.mozgcp\.net)$|mozilla.*\.(fastly|fastly-edge|global\.ssl\.fastly)\.(com|net)$/;
/* Extensions are Mozilla's to hand out. These are used only once you install one. */
const ADDONS = new Set(["addons.mozilla.org", "versioncheck.addons.mozilla.org", "versioncheck-bg.addons.mozilla.org", "addons.cdn.mozilla.net"]);

export const WayfarerGuard = {
  level: 2, list: new Map(), hits: new WeakMap(), days: {}, turned: 0, _t: null,

  async start() {
    if (this.on) return;
    this.on = true;
    WayfarerAds.start();
    for (const t of ["http-on-opening-request", "http-on-modify-request"]) Services.obs.addObserver(this, t);
    const read = () => { this.level = Services.prefs.getIntPref("wayfarer.level", 2); };
    read(); Services.prefs.addObserver("wayfarer.level", read);
    const [plain, strict] = (await (await fetch("chrome://browser/content/wayfarer/trackers.txt")).text()).split("# strict");
    for (const d of plain.split(/\s+/)) if (d) this.list.set(d, false);
    for (const d of strict.split(/\s+/)) if (d) this.list.set(d, true);
    this.file = PathUtils.join(PathUtils.profileDir, "wayfarer-report.json");
    try { this.days = await IOUtils.readJSON(this.file); } catch {}
  },
  who(host) {
    for (let h = host; h; h = h.slice(h.indexOf(".") + 1)) {
      if (this.list.has(h)) return [h, this.list.get(h)];
      if (!h.includes(".")) return null;
    }
    return null;
  },
  observe(s) {
    try {
      const ch = s.QueryInterface(Ci.nsIHttpChannel), host = ch.URI.host, li = ch.loadInfo;
      const own = !li.browsingContextID && li.triggeringPrincipal?.isSystemPrincipal && !li.loadingPrincipal?.isContentPrincipal;
      if (own && MOZ.test(host) && !ADDONS.has(host)) { this.turned++; (this.log ||= []).push(ch.URI.prePath + ch.URI.filePath); return ch.cancel(Cr.NS_ERROR_ABORT); }
      if (li.externalContentPolicyType === Ci.nsIContentPolicy.TYPE_DOCUMENT) return;
      const bc = li.browsingContextID ? BrowsingContext.get(li.browsingContextID)?.top : null;
      const at = bc?.currentURI?.schemeIs?.("http") || bc?.currentURI?.schemeIs?.("https") ? bc.currentURI.host.replace(/^www\./, "") : "";
      const w = this.level ? this.who(host) : null;
      // a tracker's own website is left alone
      let who = w && !(w[1] && this.level < 2) && !(at && this.who(at)?.[0] === w[0]) ? w[0] : null;
      if (!who && at) who = WayfarerAds.match(ch.URI.spec, bc.currentURI.spec, at, li.externalContentPolicyType);
      if (!who) return;
      ch.cancel(Cr.NS_ERROR_TRACKING_URI);
      this.count(who, at, bc);
    } catch {}
  },
  count(who, at, bc) {
    const br = bc?.embedderElement;
    if (br) {
      const m = this.hits.get(br) || { url: at, n: {} };
      if (m.url !== at) { m.url = at; m.n = {}; }
      m.n[who] = (m.n[who] || 0) + 1; this.hits.set(br, m);
    }
    if (!bc?.usePrivateBrowsing) {
      const k = new Date().toLocaleDateString("en-CA"), d = (this.days[k] ||= { who: {}, sites: [] });
      d.who[who] = (d.who[who] || 0) + 1;
      if (at && !d.sites.includes(at)) d.sites.push(at);
      this._t ||= Services.tm.dispatchToMainThread.bind(Services.tm) && this.later();
    }
    if (br) br.ownerGlobal?.dispatchEvent?.(new br.ownerGlobal.CustomEvent("WayfarerBlocked", { detail: br }));
  },
  later() {
    const t = Cc["@mozilla.org/timer;1"].createInstance(Ci.nsITimer);
    t.initWithCallback(() => { this._t = null; IOUtils.writeJSON(this.file, this.days, { tmpPath: this.file + ".new" }).catch(() => {}); }, 4000, Ci.nsITimer.TYPE_ONE_SHOT);
    return t;
  },
  week() {
    const from = new Date(Date.now() - 6 * 864e5).toLocaleDateString("en-CA"), all = {}, sites = new Set();
    for (const [k, d] of Object.entries(this.days)) {
      if (k < from) { delete this.days[k]; continue; }
      for (const [w, n] of Object.entries(d.who)) all[w] = (all[w] || 0) + n;
      d.sites.forEach(s => sites.add(s));
    }
    const list = Object.entries(all).sort((a, b) => b[1] - a[1]);
    return { list, total: list.reduce((n, x) => n + x[1], 0), sites: sites.size };
  },
  here(br) { const m = this.hits.get(br); let h = ""; try { h = br.currentURI.host.replace(/^www\./, ""); } catch {} return m && m.url === h ? Object.entries(m.n).sort((a, b) => b[1] - a[1]) : []; },

  /* Simple Shell's look, whether it runs in lite mode, and null where it isn't installed. */
  async shell() {
    try {
      const mac = Services.appinfo.OS === "Darwin";
      const p = mac ? PathUtils.join(Services.dirsvc.get("Home", Ci.nsIFile).path, "Library", "Application Support", "SimpleShell", "config.json")
        : PathUtils.join(Services.env.get("APPDATA"), "SimpleShell", "config.json");
      const c = await IOUtils.readJSON(p);
      return { look: c.look || "GoldenGate", lite: !!c.lite };
    } catch { return null; }
  },
  QueryInterface: ChromeUtils.generateQI(["nsIObserver"]),
};
