# Wayfarer, Firefox edition

`build.py` takes an official build of Firefox ESR, empties every address of Mozilla's, takes out telemetry, accounts and
sponsors, and puts Wayfarer's interface in. The engine itself is unchanged.

```
python3 build.py <folder with firefox.exe> <output folder> --os win --runtime <folder with vcruntime140.dll> --freshen <freshen.exe>
```

The Release workflow of this repository does the same with packages from conda-forge, checked against fixed fingerprints.

Wayfarer isn't made or endorsed by Mozilla. Everything in this folder is under the [Mozilla Public License 2.0](LICENSE.txt).
Inter.ttf is under the SIL Open Font License (`../assets/OFL.txt`), and the symbols under the ISC License (`../assets/LUCIDE.txt`).
`chrome/adblocker.sys.mjs` is Ghostery's [adblocker](https://github.com/ghostery/adblocker) 2.20.3 in one file, made with
`esbuild --bundle --format=esm --minify`.
