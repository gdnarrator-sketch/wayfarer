/* Part of Wayfarer. MPL 2.0. The window's behaviour. */
"use strict";
{
  const { WayfarerGuard } = ChromeUtils.importESModule("chrome://browser/content/wayfarer/WayfarerGuard.sys.mjs");
  const { WayfarerAds } = ChromeUtils.importESModule("chrome://browser/content/wayfarer/WayfarerAds.sys.mjs"), { WayfarerFresh } = ChromeUtils.importESModule("chrome://browser/content/wayfarer/WayfarerFresh.sys.mjs");
  const root = document.documentElement, P = Services.prefs, HOME = "https://github.com/gdnarrator-sketch/simple-shell";
  const h = (t, p = {}, ...k) => { const [n, ...c] = t.split("."), e = document.createElementNS("http://www.w3.org/1999/xhtml", n || "div"); if (c.length) e.className = c.join(" "); for (const [a, v] of Object.entries(p)) if (a.length > 2 && a.startsWith("on")) e.addEventListener(a.slice(2), v); else if (v !== false && v != null) e.setAttribute(a, v === true ? "" : v); e.append(...k.flat(9).filter(x => x != null)); return e; };
  const private_ = root.hasAttribute("privatebrowsingmode") || PrivateBrowsingUtils.isWindowPrivate(window), mac = AppConstants.platform === "macosx";
  const STYLE = { GoldenGate: "goldengate", Tahoe: "tahoe", Sequoia: "sequoia", Sonoma: "sonoma", Ventura: "ventura", Win11: "win11", Default: "win11", Win10: "win10", Win7: "win10", Plasma: "win10", Gnome: "gnome", Cinnamon: "mint", Mate: "mint" };
  const W = window.Wayfarer = {
    shell: null,
    dress() {
      const s = P.getStringPref("wayfarer.style", "match"), look = P.getStringPref("wayfarer.look", "auto"), b = P.getStringPref("wayfarer.buttons", "auto"), S = this.shell;
      const style = s !== "match" ? s : S ? STYLE[S.look] || "goldengate" : "goldengate", win = /^(win|gnome|mint)/.test(style);
      root.setAttribute("wf-style", style); root.toggleAttribute("wf-mac", mac);
      root.setAttribute("wf-buttons", b === "auto" ? (win ? "right" : "left") : b);
      root.toggleAttribute("wf-lite", P.getBoolPref("wayfarer.lite", false) || !!S?.lite || matchMedia("(prefers-reduced-motion)").matches);
      const dark = look === "dark" || (look === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
      root.toggleAttribute("wf-dark", dark && !private_);
    },
    look() { // one switch for the window and for what websites are told
      const l = P.getStringPref("wayfarer.look", "auto");
      if (l === "auto") { P.clearUserPref("ui.systemUsesDarkTheme"); P.clearUserPref("layout.css.prefers-color-scheme.content-override"); }
      else { P.setIntPref("ui.systemUsesDarkTheme", l === "dark" ? 1 : 0); P.setIntPref("layout.css.prefers-color-scheme.content-override", l === "dark" ? 0 : 1); }
      this.dress();
    },
    async peek() { this.shell = await WayfarerGuard.shell(); this.dress(); },
    // at rest the address field shows only whose page this is
    place() {
      let t = "", c = ""; const u = gBrowser.currentURI, s = u.spec;
      if (s.endsWith("/wayfarer/settings.html")) t = "Settings"; else if (/^about:(preferences|settings)/.test(s)) t = "Engine Settings"; else if (/^https?$/.test(u.scheme)) { t = u.host.replace(/^www\./, ""); if (u.schemeIs("http") && !/^(localhost|127\.|192\.168\.|10\.|\[)|^[^.]+$/.test(u.host)) c = "Not Secure"; } else if (!/start\.html$|^about:(blank|newtab|home|privatebrowsing)/.test(s)) t = s.slice(0, 60);
      const e = document.getElementById("wf-place"); e.replaceChildren(...(c ? [h("i", {}, c)] : u.schemeIs("https") ? [h("img", { src: "chrome://browser/content/wayfarer/icons/lock.svg" })] : []), h("span", {}, t)); root.toggleAttribute("wf-named", !!t);
    },
    bring() { const { MigrationUtils: M } = ChromeUtils.importESModule("resource:///modules/MigrationUtils.sys.mjs"); M.showMigrationWizard(window, { entrypoint: M.MIGRATION_ENTRYPOINTS.PREFERENCES }); },
    fresh() { return WayfarerFresh.said; },
    tell(t) { const e = h("div", { id: "wf-tell" }, t); document.getElementById("wf-tell")?.remove(); document.body.append(e); setTimeout(() => e.remove(), 7000); },
    one() { root.toggleAttribute("wf-one", gBrowser.visibleTabs.length < 2); },
    shut() { document.querySelectorAll(".wf-pop").forEach(e => e.remove()); document.getElementById("wf-shield")?.removeAttribute("on"); },
    report() {
      const open = document.getElementById("wf-report"); this.shut(); if (open) return;
      const btn = document.getElementById("wf-shield"), r = btn.getBoundingClientRect(), w = WayfarerGuard.week(), here = WayfarerGuard.here(gBrowser.selectedBrowser), lvl = P.getIntPref("wayfarer.level", 2);
      const M = [["Light", "Nothing is stopped or counted."], ["Moderate", "Stops known trackers. Almost every site still works."], ["Strict", "Also stops embedded posts, comments and chat boxes that follow you."]], says = h("p", {}, M[lvl][1]);
      const seg = h("div.wf-seg", {}, M.map(([n], i) => h("button", { on: i === lvl, onclick: e => { P.setIntPref("wayfarer.level", i); [...seg.children].forEach((b, k) => b.toggleAttribute("on", k === i)); says.textContent = M[i][1]; } }, n)));
      const rows = l => l.slice(0, 6).map(([a, n]) => h("div.wf-row", {}, a, h("span", {}, n.toLocaleString())));
      let site = ""; try { site = gBrowser.currentURI.host.replace(/^www\./, ""); } catch {}
      const adRow = () => {
        const s = h("button.wf-sw", { role: "switch", "aria-label": "Block ads here", "aria-checked": String(!WayfarerAds.spared(site)), onclick: () => {
          const l = new Set(WayfarerAds.ok); l.has(site) ? l.delete(site) : l.add(site);
          P.setStringPref("wayfarer.adsOk", JSON.stringify([...l])); s.setAttribute("aria-checked", String(!l.has(site))); WayfarerGuard.hits.delete(gBrowser.selectedBrowser); gBrowser.reload();
        } });
        return h("div.wf-site", {}, h("div", {}, h("b", {}, `Block ads on ${site}`), h("span", {}, "Turn off for sites you want to support")), s);
      };
      const p = h("div.wf-pop", { id: "wf-report", style: `left:${Math.max(8, Math.min(r.left - 20, innerWidth - 408))}px;top:${r.bottom + 8}px` },
        h("div.big", {}, h("img", { src: "chrome://browser/content/wayfarer/icons/shield.svg" })), h("h2", {}, "Ads and Trackers"), seg, says,
        h("div.wf-nums", {}, h("div", {}, h("b", {}, w.total.toLocaleString()), h("span", {}, "stopped in seven days")), h("div", {}, h("b", {}, String(w.sites)), h("span", {}, w.sites === 1 ? "website tried" : "websites tried"))),
        site && WayfarerAds.on ? adRow() : null,
        site ? [h("h3", {}, `On ${site}`), here.length ? rows(here) : h("div.wf-row", {}, h("span", {}, "Nothing to stop here."))] : null, w.list.length ? [h("h3", {}, "Most seen this week"), rows(w.list)] : null);
      document.body.append(p); btn.setAttribute("on", "");
    },
    ask() {
      P.setBoolPref("wayfarer.askedShell", true);
      document.body.append(h("div.wf-pop", { id: "wf-ask" }, h("div.pic"), h("h2", {}, "This browser works best on Simple Shell"), h("p", {}, "Would you like to install it? It’s a free desktop for Windows and Mac, and Wayfarer takes on its look."),
        h("div.wf-two", {}, h("button", { onclick: () => this.shut() }, "Not Now"), h("button.main", { onclick: () => { this.shut(); gBrowser.selectedTab = gBrowser.addTrustedTab(HOME + "/releases/latest"); } }, "Install Simple Shell"))));
    },
    async grid() {
      const old = document.getElementById("wf-grid"), btn = document.getElementById("wf-overview"); if (old) { old.remove(); btn.removeAttribute("on"); return; }
      this.shut(); btn.setAttribute("on", ""); root.style.setProperty("--wf-top", document.getElementById("navigator-toolbox").getBoundingClientRect().bottom + "px");
      const close = () => { g.remove(); btn.removeAttribute("on"); }, g = h("div", { id: "wf-grid", tabindex: 0, onkeydown: e => { if (e.key === "Escape") close(); } });
      const { PageThumbs } = ChromeUtils.importESModule("resource://gre/modules/PageThumbs.sys.mjs");
      for (const t of gBrowser.visibleTabs) {
        const c = h("canvas", { width: 640, height: 400 }), card = h("div.wf-card", { on: t === gBrowser.selectedTab, onclick: () => { gBrowser.selectedTab = t; close(); }, onauxclick: e => { if (e.button === 1) { gBrowser.removeTab(t); card.remove(); } } }, c, h("button.x", { onclick: e => { e.stopPropagation(); gBrowser.removeTab(t); card.remove(); } }, "×"), h("div.n", {}, h("img", { src: t.image || "chrome://global/skin/icons/defaultFavicon.svg" }), h("span", {}, t.label)));
        g.append(card);
        const ctx = c.getContext("2d"); ctx.fillStyle = getComputedStyle(root).getPropertyValue("--wf-page"); ctx.fillRect(0, 0, 640, 400);
        if (t.linkedPanel) PageThumbs.captureToCanvas(t.linkedBrowser, c, { fullScale: false }).catch(() => {});
      }
      g.append(h("div.wf-card", { onclick: () => { close(); BrowserCommands.openTab(); } }, h("div.ph", {}, "+")));
      document.body.append(g); g.focus();
    },
    build() {
      const bar = document.getElementById("nav-bar"), X = 'M3 3l6 6M9 3l-6 6', svg = d => { const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"), p = document.createElementNS("http://www.w3.org/2000/svg", "path"); s.setAttribute("viewBox", "0 0 12 12"); p.setAttribute("d", d); s.append(p); return s; };
      bar.prepend(h("div", { id: "wf-lights" }, h("button.r", { title: "Close", onclick: () => window.close() }, svg(X)), h("button.y", { title: "Minimize", onclick: () => window.minimize() }, svg("M2.5 6h7")), h("button.g", { title: "Zoom", onclick: () => window.windowState === window.STATE_MAXIMIZED ? window.restore() : window.maximize() }, svg("M6 2.500v7M2.500 6h7"))));
      const b = (id, tip, f) => { const e = document.createXULElement("toolbarbutton"); e.id = id; e.className = "toolbarbutton-1 wf-btn"; e.setAttribute("tooltiptext", tip); e.addEventListener("command", f); return e; };
      const tgt = document.getElementById("nav-bar-customization-target");
      document.getElementById("wf-lights").after(b("wf-side", "Bookmarks", () => SidebarController.toggle("viewBookmarksSidebar")));
      document.getElementById("urlbar-container").before(b("wf-shield", "Privacy Report", () => this.report()));
      document.getElementById("urlbar").append(h("div", { id: "wf-place" }));
      tgt.after(b("wf-new", "New Tab", () => BrowserCommands.openTab()), b("wf-overview", "Tab Overview", () => this.grid()));
    },
    init() {
      this.build(); this.place(); gBrowser.addProgressListener({ onLocationChange: () => this.place(), QueryInterface: ChromeUtils.generateQI(["nsIWebProgressListener", "nsISupportsWeakReference"]) });
      // Settings means Wayfarer's; the engine's own are one click further
      const mine = e => { e.stopImmediatePropagation(); e.preventDefault(); PanelUI.hide?.(); switchToTabHavingURI("chrome://browser/content/wayfarer/settings.html", true, { triggeringPrincipal: Services.scriptSecurityManager.getSystemPrincipal() }); };
      addEventListener("command", e => { if (/^(appMenu-settings-button|menu_preferences|menu_mac_preferences|key_preferencesCmdMac)$/.test(e.target.id)) mine(e); }, true);
      this.dress(); this.look(); this.peek(); this.one();
      for (const e of ["TabOpen", "TabClose", "TabHide", "TabShow", "TabMove"]) gBrowser.tabContainer.addEventListener(e, () => setTimeout(() => this.one()));
      gBrowser.tabContainer.addEventListener("TabSelect", () => { this.shut(); const g = document.getElementById("wf-grid"); if (g) this.grid(); });
      const o = () => this.dress(); for (const p of ["wayfarer.style", "wayfarer.buttons", "wayfarer.lite"]) P.addObserver(p, o); const l = () => this.look(); P.addObserver("wayfarer.look", l);
      matchMedia("(prefers-color-scheme: dark)").addEventListener("change", o);
      addEventListener("unload", () => { for (const p of ["wayfarer.style", "wayfarer.buttons", "wayfarer.lite"]) P.removeObserver(p, o); P.removeObserver("wayfarer.look", l); });
      addEventListener("mousedown", e => { if (!e.target.closest?.(".wf-pop, #wf-shield")) this.shut(); }, true);
      addEventListener("keydown", e => { if (e.key === "Escape") this.shut(); if ((e.ctrlKey || e.metaKey) && e.key === ",") mine(e); if (e.ctrlKey && e.shiftKey && e.code === "KeyA") { e.preventDefault(); this.grid(); } }, true);
      addEventListener("focus", e => { if (e.target === document || e.target === window) this.peek(); }, true);
      setTimeout(() => { if (!this.shell && !private_ && !P.getBoolPref("wayfarer.askedShell", false)) this.ask(); }, 5000);
    },
  };
  WayfarerGuard.start(); WayfarerFresh.start();
  const go = s => { if (s === window) { Services.obs.removeObserver(go, "browser-delayed-startup-finished"); W.init(); } };
  Services.obs.addObserver(go, "browser-delayed-startup-finished");
  addEventListener("DOMContentLoaded", () => W.dress(), { once: true });
}
