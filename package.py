"""package.py <system> <dist dir>: packs the plugin as Mendy CAD installs it, one folder in a ZIP."""
import json, os, sys, zipfile

system, dist = sys.argv[1:3]
exe = "cad-import" + (".exe" if system == "windows" else "")
version = json.load(open("plugin.json", encoding="utf-8"))["version"]
os.makedirs(dist, exist_ok=True)
with zipfile.ZipFile(f"{dist}/cad-import-{version}-{system}.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for f in ("plugin.json", "converters.json", "README.md", "LICENSE"):
        z.write(f, "cad-import/" + f)
    info = zipfile.ZipInfo("cad-import/" + exe)
    info.compress_type, info.external_attr = zipfile.ZIP_DEFLATED, 0o755 << 16
    z.writestr(info, open("target/release/" + exe, "rb").read())
