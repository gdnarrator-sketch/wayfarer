/* Part of Wayfarer. MPL 2.0. */
import { WayfarerAds } from "chrome://browser/content/wayfarer/WayfarerAds.sys.mjs";
export class WayfarerHideParent extends JSWindowActorParent {
  receiveMessage(m) {
    if (m.name !== "names") return "";
    // the address comes from the browser, not from the page
    const top = this.browsingContext.top?.currentWindowGlobal?.documentURI, me = this.manager.documentURI;
    try { if (top && WayfarerAds.spared(top.host)) return ""; } catch { return ""; }
    const l = k => (Array.isArray(m.data?.[k]) ? m.data[k] : []).filter(x => typeof x === "string").slice(0, 6000);
    return WayfarerAds.hide(me.spec, { classes: l("classes"), ids: l("ids"), hrefs: l("hrefs") });
  }
}
