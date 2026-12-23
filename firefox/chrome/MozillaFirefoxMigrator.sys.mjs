/* Part of Wayfarer. MPL 2.0.
 * Brings bookmarks, history and form entries over from an ordinary Firefox on this computer. The databases are copied
 * first and only the copies are opened, so Firefox may stay running and nothing of its own is touched. Saved passwords
 * are locked with a key only Firefox holds; the wizard takes the file that Firefox exports instead. */
import { MigrationUtils } from "resource:///modules/MigrationUtils.sys.mjs";
import { MigratorBase } from "resource:///modules/MigratorBase.sys.mjs";
import { PlacesUtils } from "resource://gre/modules/PlacesUtils.sys.mjs";
import { Sqlite } from "resource://gre/modules/Sqlite.sys.mjs";
const lazy = {};
ChromeUtils.defineESModuleGetters(lazy, { FormHistory: "resource://gre/modules/FormHistory.sys.mjs" });

const base = () => {
  if (Services.appinfo.OS === "WINNT") return [PathUtils.join(Services.dirsvc.get("AppData", Ci.nsIFile).path, "Mozilla", "Firefox")];
  const home = Services.dirsvc.get("Home", Ci.nsIFile).path;
  if (Services.appinfo.OS === "Darwin") return [PathUtils.join(home, "Library", "Application Support", "Firefox")];
  return [PathUtils.join(home, ".mozilla", "firefox"), PathUtils.join(home, ".config", "mozilla", "firefox")];
};

/* Runs `use` on a private copy of one of the profile's databases. */
async function copyOf(dir, name, use) {
  const to = PathUtils.join(PathUtils.tempDir, `wayfarer-${Services.uuid.generateUUID().toString().slice(1, 9)}`);
  await IOUtils.makeDirectory(to, { permissions: 0o700 });
  let db;
  try {
    for (const s of ["", "-wal"]) if (await IOUtils.exists(PathUtils.join(dir, name + s))) await IOUtils.copy(PathUtils.join(dir, name + s), PathUtils.join(to, name + s));
    db = await Sqlite.openConnection({ path: PathUtils.join(to, name) });
    return await use(db);
  } finally {
    await db?.close();
    await IOUtils.remove(to, { recursive: true, ignoreAbsent: true });
  }
}
const step = work => done => work().then(() => done(true), e => { console.error(e); done(false); });

export class MozillaFirefoxMigrator extends MigratorBase {
  static get key() { return "mozilla-firefox"; }
  static get displayNameL10nID() { return "migration-wizard-migrator-display-name-firefox"; }
  get enabled() { return true; }
  get showsManualPasswordImport() { return true; }

  async getSourceProfiles() {
    const all = [];
    for (const root of base()) {
      const ini = PathUtils.join(root, "profiles.ini");
      if (!(await IOUtils.exists(ini))) continue;
      const p = Cc["@mozilla.org/xpcom/ini-parser-factory;1"].getService(Ci.nsIINIParserFactory).createINIParser(await IOUtils.getFile(ini));
      const get = (s, k) => { try { return p.getString(s, k); } catch { return ""; } };
      for (const s of p.getSections()) {
        if (!/^Profile\d/.test(s) || !get(s, "Path")) continue;
        const dir = get(s, "IsRelative") === "0" ? get(s, "Path") : PathUtils.join(root, ...get(s, "Path").split("/"));
        const st = await IOUtils.stat(PathUtils.join(dir, "places.sqlite")).catch(() => null);
        if (st && dir !== PathUtils.profileDir) all.push({ id: dir, name: get(s, "Name") || "Firefox", used: st.lastModified });
      }
    }
    return all.sort((a, b) => b.used - a.used);
  }
  async getLastUsedDate() { return new Date((await this.getSourceProfiles())[0]?.used ?? 0); }

  async getResources(profile) {
    if (!profile) return [];
    const T = MigrationUtils.resourceTypes, dir = profile.id;
    return [
      { type: T.BOOKMARKS, migrate: step(() => copyOf(dir, "places.sqlite", async db => {
        const kids = new Map();
        for (const r of await db.execute("SELECT b.id, b.type, b.parent, b.title, b.guid, b.dateAdded, p.url FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id = b.fk ORDER BY b.parent, b.position")) {
          const g = n => r.getResultByName(n), l = kids.get(g("parent")) ?? []; kids.set(g("parent"), l);
          l.push({ id: g("id"), type: g("type"), title: g("title") ?? "", guid: g("guid"), url: g("url"), added: PlacesUtils.toDate(g("dateAdded") ?? 0) });
        }
        const B = PlacesUtils.bookmarks, tree = id => (kids.get(id) ?? []).map(b => b.type === 2 ? { type: B.TYPE_FOLDER, title: b.title, dateAdded: b.added, children: tree(b.id) } : b.type === 1 && b.url && !/^(place|about|chrome):/.test(b.url) && URL.canParse(b.url) ? { url: b.url, title: b.title, dateAdded: b.added } : null).filter(Boolean);
        for (const root of [...kids.values()].flat()) if (["toolbar_____", "menu________", "unfiled_____"].includes(root.guid)) { const t = tree(root.id); if (t.length) await MigrationUtils.insertManyBookmarksWrapper(t, root.guid); }
      })) },
      { type: T.HISTORY, migrate: step(() => copyOf(dir, "places.sqlite", async db => {
        const pages = new Map(), since = (Date.now() - MigrationUtils.HISTORY_MAX_AGE_IN_DAYS * 864e5) * 1000;
        for (const r of await db.execute("SELECT p.url, p.title, v.visit_date FROM moz_historyvisits v JOIN moz_places p ON p.id = v.place_id WHERE p.hidden = 0 AND v.visit_date > :since ORDER BY v.visit_date DESC LIMIT 20000", { since })) {
          const url = r.getResultByIndex(0); if (!/^https?:/.test(url) || !URL.canParse(url)) continue;
          if (!pages.has(url)) pages.set(url, { url: new URL(url), title: r.getResultByIndex(1) ?? undefined, visits: [] });
          pages.get(url).visits.push({ transition: PlacesUtils.history.TRANSITIONS.LINK, date: PlacesUtils.toDate(r.getResultByIndex(2)) });
        }
        const l = [...pages.values()]; if (l.length) await MigrationUtils.insertVisitsWrapper(l);
      })) },
      (await IOUtils.exists(PathUtils.join(dir, "formhistory.sqlite"))) && { type: T.FORMDATA, migrate: step(() => copyOf(dir, "formhistory.sqlite", async db => {
        const add = (await db.execute("SELECT fieldname, value, timesUsed, firstUsed, lastUsed FROM moz_formhistory ORDER BY lastUsed DESC LIMIT 5000")).map(r => ({ op: "add", fieldname: r.getResultByIndex(0), value: r.getResultByIndex(1), timesUsed: r.getResultByIndex(2), firstUsed: r.getResultByIndex(3), lastUsed: r.getResultByIndex(4) }));
        if (add.length) await lazy.FormHistory.update(add);
      })) },
    ].filter(Boolean);
  }
}
