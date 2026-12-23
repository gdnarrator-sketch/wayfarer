/* Part of Wayfarer. MPL 2.0.
 * New versions of Wayfarer, from its releases on GitHub. The download must match the fingerprint GitHub gives for it.
 * A small helper checks that once more and puts the files in place after the browser has closed. */
const API = "https://api.github.com/repos/gdnarrator-sketch/wayfarer/releases", NAME = "wayfarer-firefox-windows.zip";
const P = Services.prefs;
export const VERSION = "%WF%";
const order = v => { const [a, t] = v.replace(/^v/, "").split("-"), n = a.split(".").map(x => parseInt(x, 10) || 0); return [n[0] || 0, n[1] || 0, n[2] || 0, t === undefined ? Infinity : parseInt(t.split(".").pop(), 10) || 0]; };
export const newer = (a, b) => { const x = order(a), y = order(b); for (let i = 0; i < 4; i++) if (x[i] !== y[i]) return x[i] > y[i]; return false; };
export function pick(answer) {
  const l = (Array.isArray(answer) ? answer : [answer]).flatMap(r => {
    const a = r && !r.draft && r.assets?.find(a => a.name === NAME), sha = /^sha256:([0-9a-f]{64})$/i.exec(a?.digest || "")?.[1];
    return a && sha && a.browser_download_url?.startsWith("https://github.com/gdnarrator-sketch/wayfarer/") ? [{ version: r.tag_name.replace(/^v/, ""), url: a.browser_download_url, sha: sha.toLowerCase() }] : [];
  });
  return l.reduce((a, b) => (!a || newer(b.version, a.version) ? b : a), null);
}
export const WayfarerFresh = {
  said: "",
  get dir() { return Services.dirsvc.get("GreD", Ci.nsIFile).path; },
  start() {
    if (this.on || Services.appinfo.OS !== "WINNT") return;
    this.on = true;
    // what the last update left behind
    IOUtils.remove(PathUtils.join(this.dir, "old.tmp"), { recursive: true, ignoreAbsent: true }).catch(() => {});
    const t = Cc["@mozilla.org/timer;1"].createInstance(Ci.nsITimer), run = () => this.look().catch(() => {});
    t.initWithCallback(() => { run(); t.initWithCallback(run, 6 * 36e5, Ci.nsITimer.TYPE_REPEATING_SLACK); }, 25000, Ci.nsITimer.TYPE_ONE_SHOT); this._t = t;
    Services.obs.addObserver(() => this.finish(), "quit-application");
  },
  async look() {
    if (!P.getBoolPref("wayfarer.update", true) || this.ready) return;
    const r = pick(await (await fetch(API + (VERSION.includes("-") ? "?per_page=20" : "/latest"), { credentials: "omit", headers: { Accept: "application/vnd.github+json" } })).json());
    if (!r || !newer(r.version, VERSION)) return;
    const b = new Uint8Array(await (await fetch(r.url, { credentials: "omit" })).arrayBuffer());
    const sha = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", b)), x => x.toString(16).padStart(2, "0")).join("");
    if (sha !== r.sha) return;
    const zip = PathUtils.join(this.dir, "fresh.zip");
    try { await IOUtils.write(zip, b); } catch { this.said = `Version ${r.version} is out, but this folder can’t be changed. Get it from GitHub`; return; }
    this.ready = r;
    this.said = `Version ${r.version} is ready and goes in when you close Wayfarer`;
    for (const w of Services.wm.getEnumerator("navigator:browser")) w.Wayfarer?.tell(this.said);
  },
  finish() {
    if (!this.ready) return;
    const f = Cc["@mozilla.org/file/local;1"].createInstance(Ci.nsIFile), p = Cc["@mozilla.org/process/util;1"].createInstance(Ci.nsIProcess);
    f.initWithPath(PathUtils.join(this.dir, "freshen.exe"));
    if (!f.exists()) return;
    p.init(f); p.startHidden = true; p.noShell = true;
    p.runw(false, [String(Services.appinfo.processID), this.ready.sha], 2);
  },
};
