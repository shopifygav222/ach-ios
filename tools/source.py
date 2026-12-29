#!/usr/bin/env python3
"""The file that SideStore, FlareStore and AltStore read to offer the app and its updates.

  source.py next                        the next version and build number
  source.py add <app.ipa> <notes.txt>   puts this .ipa on top of the list in source.json
  source.py check <app.ipa>             does the top entry say what the .ipa is? The stores refuse it otherwise

Everything in an entry is read from the finished .ipa. The version rises with every release because
SideStore offers an update only then; a higher build number alone does nothing.
"""
import datetime
import hashlib
import json
import pathlib
import plistlib
import re
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = json.loads((ROOT / "app/app.json").read_text())
SOURCE = ROOT / "source.json"
REPO = "https://github.com/" + APP["repository"]
RAW = f"https://raw.githubusercontent.com/{APP['repository']}/main"
ICON = f"{RAW}/app/Assets.xcassets/AppIcon.appiconset/icon-1024.png"


def versions():
    return json.loads(SOURCE.read_text())["apps"][0]["versions"] if SOURCE.exists() else []


def number(version):
    return [int(part) for part in version.split(".")]


def next_version():
    build = max((int(v["buildVersion"]) for v in versions()), default=0) + 1
    return f"{APP['version']}.{build}", str(build)


def read(ipa):
    """What the stores compare: from the file itself, never from what we meant to build."""
    with zipfile.ZipFile(ipa) as z:
        (name,) = [n for n in z.namelist() if re.fullmatch(r"Payload/[^/]+\.app/Info\.plist", n)]
        info = plistlib.loads(z.read(name))
    data = pathlib.Path(ipa).read_bytes()
    return info, {
        "version": info["CFBundleShortVersionString"],
        "buildVersion": info["CFBundleVersion"],
        "minOSVersion": info["MinimumOSVersion"],
        "size": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
    }


def privacy(info):
    return {key: text for key, text in sorted(info.items()) if key.endswith("UsageDescription")}


def add(ipa, notes):
    info, facts = read(ipa)
    old = versions()
    if old and number(facts["version"]) <= number(old[0]["version"]):
        sys.exit(f"REFUSED: {facts['version']} is not higher than {old[0]['version']}: no phone would see it")
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    entry = {
        **facts,
        "date": now,
        "localizedDescription": notes.strip(),
        "downloadURL": f"{REPO}/releases/download/v{facts['version']}/app.ipa",
    }
    SOURCE.write_text(json.dumps({
        "name": APP["name"],
        "identifier": APP["id"] + ".source",
        "iconURL": ICON,
        "website": REPO,
        "apps": [{
            "name": info["CFBundleDisplayName"],
            "bundleIdentifier": info["CFBundleIdentifier"],
            "developerName": APP["repository"].split("/")[0],
            "subtitle": "Test releases",
            "localizedDescription": "Opens your own server, full screen.",
            "iconURL": ICON,
            "tintColor": "#e0b058",
            "category": "utilities",
            "versions": [entry, *old],
            # Every permission the app names must be here, or the stores refuse it. No entitlements.
            "appPermissions": {"entitlements": [], "privacy": privacy(info)},
        }],
        "news": [],
    }, indent=2) + "\n")


def check(ipa):
    info, facts = read(ipa)
    source = json.loads(SOURCE.read_text())
    app = source["apps"][0]
    top = app["versions"][0]
    same = {key: (top.get(key), value) for key, value in facts.items()}
    same["bundleIdentifier"] = (app["bundleIdentifier"], info["CFBundleIdentifier"])
    same["privacy permissions"] = (app["appPermissions"]["privacy"], privacy(info))
    bad = [f"{key}: the list says {a!r}, the .ipa {b!r}" for key, (a, b) in same.items() if a != b]
    order = [number(v["version"]) for v in app["versions"]]
    if order != sorted(order, reverse=True) or len({tuple(o) for o in order}) != len(order):
        bad.append("the versions are not newest first, each once")
    # What SideStore's reader insists on; a source with a marketplaceID it refuses as a whole.
    for where, keys in ((source, ["name"]), (app, ["name", "developerName", "localizedDescription", "iconURL"]),
                        (top, ["date", "downloadURL"])):
        bad += [f"{key} is missing" for key in keys if not where.get(key)]
    if "marketplaceID" in json.dumps(source):
        bad.append("there is a marketplaceID")
    if not re.fullmatch(r"#?[0-9a-fA-F]{6}", app["tintColor"]):
        bad.append("tintColor is not a color")
    if bad:
        sys.exit("REFUSED: " + "\n".join(bad))
    print(f"source.json and the .ipa agree: {top['version']} ({top['buildVersion']}), {top['size']} bytes")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["next"]:
            print(*next_version())
        case ["add", ipa, notes]:
            add(ipa, pathlib.Path(notes).read_text())
        case ["check", ipa]:
            check(ipa)
        case _:
            sys.exit(__doc__)
