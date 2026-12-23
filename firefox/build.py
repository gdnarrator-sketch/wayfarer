#!/usr/bin/env python3
"""Turns an official Firefox ESR into Wayfarer: build.py <firefox folder> <output folder> [--os win|mac|linux]

Everything that carries Mozilla's name or talks to its servers is taken out or emptied, Wayfarer's
interface goes in, and the result runs under its own name with its own profile. The engine itself
(xul and friends) is Mozilla's, unchanged, and stays under the MPL 2.0.
"""
import json, os, re, shutil, subprocess, sys, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
VERSION = "1.1.0-beta.1"
KEEP_HOSTS = re.compile(r"https://(addons\.mozilla\.org|versioncheck(-bg)?\.addons\.mozilla\.org|developer\.mozilla\.org)/")
MOZ_URL = re.compile(r"(https?|wss)://[^\"'\s]*(mozilla\.(org|com|net)|firefox\.com|mozgcp\.net|mozilla[a-z0-9.-]*\.fastly[a-z.-]*|mozilla\.global\.ssl\.fastly\.net|getpocket\.com|cdn\.mozilla\.net)[^\"'\s]*")


def unpack(jar, to):
    # the engine's archives keep their index in front, which Python's zipfile won't read
    subprocess.run(["unzip", "-qqo", str(jar), "-d", str(to)], check=False)
    assert (to / "chrome.manifest").exists(), jar


def pack(folder, jar):
    jar.unlink(missing_ok=True)
    with zipfile.ZipFile(jar, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
        for f in sorted(folder.rglob("*")):
            if f.is_file():
                i = zipfile.ZipInfo(str(f.relative_to(folder)).replace(os.sep, "/"), (2026, 1, 1, 0, 0, 0))
                i.compress_type = zipfile.ZIP_DEFLATED
                i.external_attr = 0o644 << 16
                z.writestr(i, f.read_bytes())


def edit(path, *pairs, need=True):
    s = path.read_text(encoding="utf-8")
    for a, b in pairs:
        n = re.sub(a, b, s, flags=re.S | re.M)
        if n == s and need:
            sys.exit(f"build: {path.name} has changed upstream, nothing matches {a!r}")
        s = n
    path.write_text(s, encoding="utf-8")


def prefs(root, browser):
    """Empties every Mozilla address in the defaults, then adds Wayfarer's own."""
    n = 0
    for f in [root / "greprefs.js", *sorted((browser / "defaults/preferences").glob("*.js")), *sorted((root / "defaults/pref").glob("*.js"))]:
        out = []
        for line in f.read_text(encoding="utf-8").split("\n"):
            m = re.match(r'(\s*(?:sticky_)?pref\(\s*"([^"]+)"\s*,\s*)(.*)$', line)
            if m and MOZ_URL.search(m[3]) and not KEEP_HOSTS.search(m[3]):
                tail = re.search(r"\)\s*;.*$", line)
                line = m[1] + '""' + (tail[0] if tail else "")
                n += 1
            out.append(line)
        # addresses on a line of their own, below the pref's name
        s = re.sub(r'(pref\(\s*"[^"]+"\s*,\s*\n\s*)"' + MOZ_URL.pattern + r'"', r'\1""', "\n".join(out))
        f.write_text(s, encoding="utf-8")
    p = browser / "defaults/preferences/firefox.js"
    p.write_text(p.read_text(encoding="utf-8") + "\n" + (HERE / "prefs.js").read_text(encoding="utf-8"), encoding="utf-8")
    return n


def words(root, browser):
    """The name, wherever a person can read it. The licence page keeps every credit."""
    n = 0
    for base in (root, browser):
        for f in base.rglob("*"):
            if f.suffix not in (".ftl", ".properties", ".dtd") or "license" in f.name:
                continue
            s = f.read_text(encoding="utf-8")
            t = re.sub(r"(?m)^(-?[\w-]+(?:\s*=)?)", lambda m: m[0], s)
            t = re.sub(r"\bMozilla Firefox\b|\bFirefox\b(?!Relay)", "Wayfarer", t)
            t = re.sub(r"(?<![./@:\w-])Mozilla(?![./\w-]|’s Public| Public)", "Wayfarer", t)
            if t != s:
                f.write_text(t, encoding="utf-8")
                n += 1
    for f in browser.rglob("brand.ftl"):
        f.write_text("-brand-shorter-name = Wayfarer\n-brand-short-name = Wayfarer\n-brand-shortcut-name = Wayfarer\n-brand-full-name = Wayfarer\n-brand-product-name = Wayfarer\n-vendor-short-name = Wayfarer\ntrademarkInfo = Wayfarer is built on Firefox and isn’t made or endorsed by Mozilla. Firefox and Mozilla are trademarks of the Mozilla Foundation.\n")
    for f in browser.rglob("brand.properties"):
        f.write_text("brandShorterName=Wayfarer\nbrandShortName=Wayfarer\nbrandFullName=Wayfarer\n")
    return n


def code(root, browser):
    C = root / "modules/AppConstants.sys.mjs"
    s = C.read_text(encoding="utf-8")
    for k in ("MOZ_TELEMETRY_REPORTING", "MOZ_DATA_REPORTING", "MOZ_SERVICES_HEALTHREPORT", "MOZ_NORMANDY", "MOZ_UPDATER", "MOZ_CRASHREPORTER", "MOZ_REQUIRE_SIGNING_OFF", "MOZ_BACKGROUNDTASKS_OFF"):
        s = re.sub(rf"(\b{k}:\s*)(//[^\n]*\n\s*)?true", r"\1\2false", s)
    s = re.sub(r'(REMOTE_SETTINGS_SERVER_URL:\s*(?://[^\n]*\n\s*)?)"[^"]*"', r'\1"data:,#remote-settings-dummy/v1"', s)
    s = re.sub(r'(REMOTE_SETTINGS_SERVER_URLS:.*?)\[[^\]]*\]', r'\1["data:,#remote-settings-dummy/v1"]', s, count=1, flags=re.S)
    s = re.sub(r'(TELEMETRY_SERVER[^:]*:\s*)"[^"]*"', r'\1""', s)
    s = re.sub(r'(HELPER_SHA_URL|SOURCE_REVISION_URL|SHA512_FILE_URL)(:\s*)"[^"]*"', r'\1\2""', s)
    C.write_text(s, encoding="utf-8")
    assert "mozilla.com/v1" not in s
    edit(root / "modules/services-settings/Utils.sys.mjs", (r"get shouldSkipRemoteActivity\(\) \{", "get shouldSkipRemoteActivity() {\n    return true;"))
    search(browser)
    # parts nobody asked for
    j = browser / "chrome/browser/content/browser/built_in_addons.json"
    d = json.loads(j.read_text())
    d["builtins"] = [b for b in d["builtins"] if not re.search("ipp-activator|search-detection", b["addon_id"])]
    j.write_text(json.dumps(d))
    for n in ("ipp-activator", "search-detection"):
        shutil.rmtree(browser / "chrome/browser/builtin-addons" / n, ignore_errors=True)
    # the toolbar
    U = root / "moz-src/browser/components/customizableui/CustomizableUI.sys.mjs"
    edit(U,
         (r"let navbarPlacements = \[.*?\]\.filter\(name => name\);", 'let navbarPlacements = ["back-button", "forward-button", "spring", "urlbar-container", "stop-reload-button", "spring", "downloads-button"];'),
         (r'(AREA_TABSTRIP,\s*\{\s*type: CustomizableUI\.TYPE_TOOLBAR,\s*defaultPlacements: )\[.*?\]', r'\1["tabbrowser-tabs"]'))
    # Wayfarer's own files, and the two lines that bring them in
    W = browser / "chrome/browser/content/browser/wayfarer"
    shutil.copytree(HERE / "chrome", W, dirs_exist_ok=True)
    for n in ("settings.js", "WayfarerFresh.sys.mjs"):
        (W / n).write_text((W / n).read_text().replace("%WF%", VERSION))
    x = browser / "chrome/browser/content/browser/browser.xhtml"
    edit(x, (r"</head>", '  <link rel="stylesheet" href="chrome://browser/content/wayfarer/wayfarer.css"/>\n  <script src="chrome://browser/content/wayfarer/wayfarer.js"></script>\n</head>'))
    # an ordinary Firefox is one more browser to bring things over from
    edit(browser / "modules/MigrationUtils.sys.mjs", (r"(const MIGRATOR_MODULES = Object\.freeze\(\{)", r'\1\n  MozillaFirefoxMigrator: { moduleURI: "chrome://browser/content/wayfarer/MozillaFirefoxMigrator.sys.mjs", platforms: ["linux", "macosx", "win"] },'))
    for f in browser.rglob("migrationWizard.ftl"):
        edit(f, (r"^(migration-wizard-migrator-display-name-firefox = )[^\n]*", r"\1Firefox"), need=False)
    # what is left of accounts, experiments, AI and advertising in the engine's settings, and links to a help site that isn't ours
    edit(browser / "chrome/browser/content/browser/preferences/preferences.xhtml", (r"</head>", """  <link rel="stylesheet" href="chrome://browser/content/wayfarer/engine.css"/>\n</head>"""))
    for c in (root / "chrome/toolkit/skin/classic/global/in-content/common.css", root / "chrome/toolkit/skin/classic/global/in-content/common-shared.css"):
        if c.exists():
            c.write_text(c.read_text(encoding="utf-8") + '\na[is="moz-support-link"], .learnMore, .learn-more-link { display: none !important; }\n', encoding="utf-8")
    for f in browser.rglob("preferences.ftl"):
        edit(f, (r"^(pane-sync-title3 = )[^\n]*", r"\1Import"), (r"Account and sync", "Import"), need=False)
    blank(root, browser)
    # its start page wherever the engine's would open, with an empty address field
    b = browser / "chrome/browser/content/browser/browser.js"
    edit(b, (r"(gInitialPages = \[)", r'\1"chrome://browser/content/wayfarer/start.html", '), need=False)
    a = browser / "modules/AboutNewTab.sys.mjs"
    edit(a, (r'const ABOUT_URL = "[^"]*";', 'const ABOUT_URL = "chrome://browser/content/wayfarer/start.html";'))
    f = browser / "defaults/preferences/firefox.js"
    f.write_text(f.read_text() + 'pref("browser.startup.homepage", "chrome://browser/content/wayfarer/start.html");\n')
    # first bookmarks
    (browser / "chrome/browser/content/browser/default-bookmarks.html").write_text('<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n<DT><H3 PERSONAL_TOOLBAR_FOLDER="true">Favorites</H3>\n<DL><p>\n' + "".join(f'<DT><A HREF="{u}">{n}</A>\n' for u, n in (("https://www.wikipedia.org/", "Wikipedia"), ("https://www.youtube.com/", "YouTube"), ("https://github.com/", "GitHub"), ("https://www.reddit.com/", "Reddit"))) + "</DL><p>\n</DL><p>\n")


def blank(root, browser):
    """The mascot, the promotional pictures and the logos go: an empty picture stands where each was."""
    from PIL import Image
    n = 0
    for base in (root, browser):
        for f in base.rglob("*"):
            r = str(f.relative_to(base))
            if f.suffix not in (".svg", ".png", ".webp", ".webm", ".avif", ".gif", ".jpg") or "wayfarer/" in r or "branding/" in r:
                continue
            if re.search(r"(^|[/-])(fox|firefox|kit|mascot|foxy)[-._]|-fox[-.]|firefox-logo|asrouter/assets|activity-stream/data/content/assets|newtab/data/data/content/assets|aiwindow/assets|mozilla-logo|/moz-?logo|default-?browser", r) and "devtools" not in r:
                if f.suffix == ".svg":
                    f.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>')
                elif f.suffix in (".png", ".webp", ".gif", ".jpg"):
                    Image.new("RGBA" if f.suffix != ".jpg" else "RGB", (1, 1)).save(f)
                else:
                    f.write_bytes(b"")
                n += 1
    print("emptied", n, "pictures")


def search(browser):
    """Search engines without the codes by which they pay for the traffic, and a private one first."""
    p = browser / "defaults/settings/main/search-config-v2.json"
    d = json.loads(p.read_text())
    want = {"ddg": "DuckDuckGo", "startpage": "Startpage", "qwant": "Qwant", "ecosia": "Ecosia", "google": "Google", "bing": "Bing", "wikipedia": "Wikipedia (en)"}
    out = []
    for r in d["data"]:
        k = r["recordType"]
        if k == "engine":
            if r["identifier"] not in want:
                continue
            b = r["base"]
            b.pop("partnerCode", None)
            for n, u in list(b["urls"].items()):
                if n not in ("search", "suggestions"):
                    del b["urls"][n]
                    continue
                if n == "search":
                    u["params"] = []
                u["params"] = [x for x in u.get("params", []) if "partnerCode" not in json.dumps(x)]
            b["urls"].get("suggestions", {}).update(base=b["urls"]["suggestions"]["base"].replace("partner=apex&", "")) if "suggestions" in b["urls"] else None
            r["variants"] = [{"environment": {"allRegionsAndLocales": True}}]
        elif k == "defaultEngines":
            r["globalDefault"], r["specificDefaults"] = "ddg", []
        elif k == "engineOrders":
            r["orders"] = [{"environment": {"allRegionsAndLocales": True}, "order": list(want)}]
        out.append(r)
    d["data"] = out
    p.write_text(json.dumps(d))
    o = p.with_name("search-config-overrides-v2.json")
    x = json.loads(o.read_text()); x["data"] = []; o.write_text(json.dumps(x))
    e = p.with_name("moz-essential-domain-fallbacks.json")
    if e.exists():
        x = json.loads(e.read_text()); x["data"] = []; e.write_text(json.dumps(x))


def art(browser):
    from PIL import Image
    logo = Image.open(HERE / "chrome/logo.png").convert("RGBA")
    d = browser / "chrome/browser/content/branding"
    for f in d.iterdir():
        if f.suffix == ".png":
            with Image.open(f) as i:
                logo.resize(i.size, Image.LANCZOS).save(f)
        elif f.suffix == ".ico":
            logo.save(f, sizes=[(16, 16), (32, 32), (48, 48), (256, 256)])
        elif f.suffix == ".svg":
            word = "wordmark" in f.name
            f.write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 172 40"><text x="0" y="31" font-family="Inter,Segoe UI,sans-serif" font-size="34" font-weight="700" fill="context-fill">Wayfarer</text></svg>' if word
                         else '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><defs><linearGradient id="a" x2="0" y2="1"><stop stop-color="#3b6cf5"/><stop offset=".3" stop-color="#8f7bf2"/><stop offset=".52" stop-color="#ff8f86"/><stop offset=".7" stop-color="#ffc27a"/></linearGradient><linearGradient id="b" x2="0" y2="1"><stop stop-color="#5a37b4"/><stop offset="1" stop-color="#24195f"/></linearGradient><clipPath id="c"><rect x="6" y="5" width="88" height="88" rx="21"/></clipPath></defs><g clip-path="url(#c)"><path fill="url(#a)" d="M0 0h100v100H0z"/><circle cx="50" cy="47" r="14.500" fill="#fff3d6"/><path fill="#c0579a" d="M0 52q26 10 50 9t50-14v60H0z"/><path fill="url(#b)" d="M0 62q28 8 52 4t48-6v45H0z"/><path fill="#ffc89a" d="M50 66c8 5-10 9-13 14s-3 9-8 14h48c-12-6-24-8-24-14s6-10-1-14z"/></g></svg>')


def main():
    src, out = Path(sys.argv[1]), Path(sys.argv[2])
    kind = sys.argv[sys.argv.index("--os") + 1] if "--os" in sys.argv else "linux"
    shutil.rmtree(out, ignore_errors=True)
    shutil.copytree(src, out, symlinks=True)
    res = out / "Contents/Resources" if kind == "mac" else out
    tmp = out.parent / (out.name + ".tmp")
    shutil.rmtree(tmp, ignore_errors=True)
    root, browser = tmp / "root", tmp / "browser"
    root.mkdir(parents=True); browser.mkdir()
    unpack(res / "omni.ja", root); unpack(res / "browser/omni.ja", browser)
    print("emptied", prefs(root, browser), "addresses")
    print("renamed in", words(root, browser), "files")
    code(root, browser); art(browser)
    pack(root, res / "omni.ja"); pack(browser, res / "browser/omni.ja")
    shutil.rmtree(tmp)
    # its own name and profile; without a crash server or an update server
    ini = (res / "application.ini").read_text()
    for a, b in ((r"^Vendor=.*", "Vendor=Wayfarer"), (r"^Name=.*", "Name=Wayfarer"), (r"^RemotingName=.*", "RemotingName=wayfarer"), (r"^ID=.*", "ID={ec8030f7-c20a-464f-9b0e-13a3a9e97384}"), (r"^Enabled=1", "Enabled=0"), (r"^ServerURL=.*\n?", ""), (r"^URL=.*\n?", ""), (r"^\[Gecko\]", "UAName=Firefox\n\n[Gecko]"), (r"^SourceRepository=.*\n?", ""), (r"^;.*\n", "")):
        ini = re.sub(a, b, ini, flags=re.M)
    (res / "browser/application.ini").write_text(ini)
    # helpers that exist to report, update or advertise
    gone = "crashreporter* crashhelper* pingsender* updater* default-browser-agent.exe maintenanceservice* private_browsing* update-settings.ini precomplete removed-files install.log installation_telemetry.json *.sig desktop-launcher uninstall firefox.VisualElementsManifest.xml distribution installation_dir_layout onnxruntime* mozinference* libonnxruntime* libmozinference* minidump-analyzer* icons vulkantest vaapitest_".split()
    for base in {out, res, out / "Contents/MacOS"}:
        for g in gone:
            for f in base.glob(g):
                shutil.rmtree(f) if f.is_dir() else f.unlink()
    if kind == "win":
        from PIL import Image
        import winexe
        logo = Image.open(HERE / "chrome/logo.png").convert("RGBA")
        winexe.patch(out / "firefox.exe", out / "Wayfarer.exe", VERSION, logo)
        (out / "firefox.exe").unlink(); (res / "browser/application.ini").unlink()
        (out / "application.ini").write_text(ini)
        # Microsoft's C++ runtime, which a fresh Windows lacks. Its terms let programs carry these files.
        rt = Path(sys.argv[sys.argv.index("--runtime") + 1])
        shutil.copy(sys.argv[sys.argv.index("--freshen") + 1], out / "freshen.exe")
        for f in "vcruntime140.dll vcruntime140_1.dll msvcp140.dll".split():
            shutil.copy(rt / f, out / f)
    (out / "WHAT-THIS-IS.txt" if kind != "mac" else res / "WHAT-THIS-IS.txt").write_text(
        f"Wayfarer {VERSION}, Firefox edition.\n\nBuilt from Firefox {re.search(r'^Version=(.*)', ini, re.M)[1]} ESR, whose source is at\n{re.search(r'^SourceStamp=(.*)', ini, re.M)[1] and 'https://hg.mozilla.org/releases/mozilla-esr' + re.search(r'^Version=(\d+)', ini, re.M)[1] + '/rev/' + re.search(r'^SourceStamp=(.*)', ini, re.M)[1]}\nunder the Mozilla Public License 2.0 (https://mozilla.org/MPL/2.0/). Wayfarer's changes are scripts, styles\nand pictures under the same licence; they are inside the omni.ja files as readable source. Ads are matched by Ghostery's\nadblocker (MPL 2.0) against EasyList, which is fetched from easylist.to. The program file\ncarries Wayfarer's name and icon. msvcp140.dll and vcruntime140*.dll are Microsoft's C++ runtime.\n\nWayfarer isn't made or endorsed by Mozilla.\n")


main()
