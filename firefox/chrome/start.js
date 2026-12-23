/* Part of Wayfarer. MPL 2.0. */
"use strict";
const { WayfarerGuard } = ChromeUtils.importESModule("chrome://browser/content/wayfarer/WayfarerGuard.sys.mjs");
const { PlacesUtils } = ChromeUtils.importESModule("resource://gre/modules/PlacesUtils.sys.mjs");
const { PrivateBrowsingUtils } = ChromeUtils.importESModule("resource://gre/modules/PrivateBrowsingUtils.sys.mjs");
const h = (t, p = {}, ...k) => { const [n, ...c] = t.split("."), e = document.createElement(n || "div"); if (c.length) e.className = c.join(" "); for (const [a, v] of Object.entries(p)) if (a.length > 2 && a.startsWith("on")) e.addEventListener(a.slice(2), v); else if (a === "style") e.style.cssText = v; else if (v != null) e.setAttribute(a, v); e.append(...k.flat(9).filter(x => x != null)); return e; };
const SCENE = { goldengate: 0, tahoe: 1, sequoia: 2, sonoma: 3, ventura: 4, win11: 1, win10: 1, gnome: 2, mint: 3 };
const top_ = browsingContext.topChromeWindow, priv = PrivateBrowsingUtils.isContentWindowPrivate(window), dark = matchMedia("(prefers-color-scheme: dark)");
const hue = s => { let n = 7; for (const c of s) n = (n * 31 + c.charCodeAt(0)) % 360; return `linear-gradient(hsl(${n} 66% 62%), hsl(${n} 64% 47%))`; };
const scene = () => { const s = SCENE[top_?.document.documentElement.getAttribute("wf-style")] ?? 0; document.body.style.setProperty("--land", `url(land/${s}-${dark.matches || priv}.jpg)`); document.body.classList.toggle("lite", !!top_?.document.documentElement.hasAttribute("wf-lite")); };
const go = (e, u) => { if (e.button === 1 || e.ctrlKey || e.metaKey) top_.gBrowser.addTrustedTab(u); else location.href = u; };
const P = Services.prefs, done = () => { P.setBoolPref("wayfarer.asked.import", true); draw(); };
async function draw() {
  scene();
  const kids = (await PlacesUtils.promiseBookmarksTree(PlacesUtils.bookmarks.toolbarGuid)).children?.filter(b => b.uri && !b.uri.startsWith("place:")) ?? [], w = WayfarerGuard.week();
  const tile = f => { let host = f.uri; try { host = new URL(f.uri).host.replace(/^www\./, ""); } catch {} const b = h("b", { style: `background:${hue(host)}` }, (f.title || host)[0].toUpperCase()), e = h("button.fave", { title: f.uri, onclick: ev => go(ev, f.uri), onauxclick: ev => ev.button === 1 && go(ev, f.uri) }, b, h("span", {}, f.title || host));
    PlacesUtils.favicons.getFaviconForPage(Services.io.newURI(f.uri), 64).then(i => { if (!i) return; const m = h("img", { src: "page-icon:" + f.uri, alt: "" }); b.className = "icon"; b.style.background = ""; b.replaceChildren(m); }).catch(() => {}); return e; };
  document.querySelector("main").replaceChildren(...[
    priv ? h("div.priv", {}, h("img", { src: "icons/private.svg", alt: "" }), h("div", {}, h("b", {}, "Private window"), h("p", {}, "No history, cookies or site data stay behind once every private window is closed. Your provider and the sites you visit can still see you."))) : null,
    h("h2", {}, "Favorites"), h("div.faves", {}, kids.length ? kids.map(tile) : h("p", {}, "Press the star on any page to keep it here.")),
    h("button.report", { onclick: () => setTimeout(() => top_.Wayfarer.report()) }, h("i", {}, h("img", { src: "icons/shield.svg", alt: "" })), h("div", {}, h("b", {}, "Privacy Report"), h("span", {}, w.total ? `${w.total.toLocaleString()} request${w.total === 1 ? "" : "s"} from ${w.list.length} tracker${w.list.length === 1 ? "" : "s"} stopped in the last seven days.` : "Known trackers are stopped as you browse. What’s been stopped shows up here."))),
    priv || P.getBoolPref("wayfarer.asked.import", false) ? null : h("div.report.bring", {}, h("i", {}, h("img", { src: "icons/bring.svg", alt: "" })), h("div", {}, h("b", {}, "Bring your things over"), h("span", {}, "Bookmarks, history and more, from Chrome, Firefox, Edge and others.")), h("button", { onclick: () => { top_.Wayfarer.bring(); done(); } }, "Choose…"), h("button.x", { title: "Not now", onclick: () => done() }, "×")),
  ].filter(Boolean));
}
if (priv) document.documentElement.style.colorScheme = "dark";
draw(); dark.addEventListener("change", scene);
const seen = () => { if (!document.hidden) draw(); }; document.addEventListener("visibilitychange", seen);
const ob = PlacesUtils.observers; const L = () => draw(); ob.addListener(["bookmark-added", "bookmark-removed", "bookmark-moved", "bookmark-title-changed"], L); addEventListener("unload", () => ob.removeListener(["bookmark-added", "bookmark-removed", "bookmark-moved", "bookmark-title-changed"], L));
const O = () => setTimeout(scene, 50); for (const p of ["wayfarer.style", "wayfarer.lite", "wayfarer.look"]) Services.prefs.addObserver(p, O); addEventListener("unload", () => { for (const p of ["wayfarer.style", "wayfarer.lite", "wayfarer.look"]) Services.prefs.removeObserver(p, O); });
