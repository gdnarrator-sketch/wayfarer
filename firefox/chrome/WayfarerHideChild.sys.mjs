/* Part of Wayfarer. MPL 2.0. */
export class WayfarerHideChild extends JSWindowActorChild {
  async handleEvent(e) {
    if (e.type === "load" && e.target !== this.document) return;
    const c = new Set(), i = new Set(), h = new Set();
    for (const n of this.document.querySelectorAll("[class],[id],a[href]")) {
      if (c.size + i.size > 6000) break;
      if (n.id && typeof n.id === "string") i.add(n.id);
      for (const x of n.classList) c.add(x);
      if (n.localName === "a" && n.href && h.size < 1500) h.add(n.href);
    }
    try {
      const css = await this.sendQuery("names", { classes: [...c], ids: [...i], hrefs: [...h] });
      if (!css || css === this.was) return;
      this.was = css;
      const w = this.contentWindow?.windowUtils;
      w?.loadSheetUsingURIString("data:text/css;charset=utf-8," + encodeURIComponent(css), w.USER_SHEET);
    } catch {} // the page is gone
  }
}
