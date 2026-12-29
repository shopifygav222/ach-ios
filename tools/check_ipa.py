#!/usr/bin/env python3
"""Is this .ipa one that a signer and a real iPhone will take?   check_ipa.py <app.ipa>

As far as a Mac can tell without a phone. Runs on a Mac: it asks Apple's own tools.
What the stores compare with source.json is checked by tools/source.py.
"""
import json
import pathlib
import plistlib
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = json.loads((ROOT / "app/app.json").read_text())

# Every key in the app's Info.plist and who needs it. A key that is not here is refused.
KEYS = {
    "CFBundleIdentifier": "iOS and the stores: which app this is; the store puts its own ending on it when signing",
    "CFBundleExecutable": "iOS and the signer: which file is the program",
    "CFBundleShortVersionString": "the stores: an update is offered when this rises",
    "CFBundleVersion": "the stores: must be the buildVersion in source.json",
    "CFBundleDisplayName": "iOS: the name under the icon",
    "CFBundleName": "iOS: the short name, in system texts",
    "CFBundlePackageType": "iOS: this is an app",
    "CFBundleInfoDictionaryVersion": "iOS: the format of this list",
    "CFBundleDevelopmentRegion": "iOS: the language of the texts",
    "CFBundleSupportedPlatforms": "iOS: made for real iPhones, not for the simulator",
    "CFBundleIcons": "iOS and the stores: the icon's files",
    "CFBundleIcons~ipad": "the same for an iPad, which can run iPhone apps; Apple's icon tool adds it",
    "MinimumOSVersion": "iOS and the stores: refuse an older iPhone",
    "LSRequiresIPhoneOS": "iOS: an iPhone app",
    "UIDeviceFamily": "iOS: iPhone only",
    "UIRequiredDeviceCapabilities": "iOS: 64-bit phones, which is every one with iOS 15",
    "UIApplicationSceneManifest": "iOS: how the app starts",
    "UILaunchScreen": "iOS: the first frame; without it the app runs letterboxed in an old size",
    "UIUserInterfaceStyle": "iOS: dark throughout",
    "UISupportedInterfaceOrientations": "iOS: starts upright",
    "UIApplicationShortcutItems": "iOS: the menu on the icon, \"Change server address\"",
    "NSUserActivityTypes": "iOS: gives the open page back after it ended the app in the background",
    "CADisableMinimumFrameDurationOnPhone": "iOS: allows 120 pictures a second",
    "NSCameraUsageDescription": "iOS ends an app that opens the camera without it",
    "NSMicrophoneUsageDescription": "the same for the microphone",
    "NSPhotoLibraryAddUsageDescription": "the same for saving to Photos",
    "DTPlatformName": "nobody we know of; Xcode writes these seven, so ours is not the odd one out",
    "DTPlatformVersion": "as above",
    "DTPlatformBuild": "as above",
    "DTSDKName": "as above",
    "DTSDKBuild": "as above",
    "DTXcode": "as above (SideStore takes it out again when it signs)",
    "DTXcodeBuild": "as above (SideStore takes it out again when it signs)",
}

bad = 0


def check(what, ok, found=""):
    global bad
    bad += not ok
    print(f"{'ok ' if ok else 'BAD'}  {what}{f': {found}' if found != '' else ''}")


def run(*command, **more):
    done = subprocess.run([str(c) for c in command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, **more)
    return done.returncode, done.stdout.strip()


def layout(ipa, folder):
    print("\nThe file")
    with zipfile.ZipFile(ipa) as z:
        names = z.namelist()
        check("no damage", z.testzip() is None)
        check("holds Payload/shell.app and nothing beside it", all(n.startswith("Payload/shell.app/") for n in names))
        modes = {n: z.getinfo(n).external_attr >> 16 for n in names}
        check("no links, only files and folders", all(m >> 12 in (0o10, 0o4) for m in modes.values()))
        # The stores restore each file's rights from the .ipa. A program without the "may run" right does not start.
        check("the program is marked as one", modes["Payload/shell.app/shell"] & 0o111 == 0o111)
        check("no old signature or profile", not any("_CodeSignature" in n or "mobileprovision" in n for n in names))
        z.extractall(folder)
    app = folder / "Payload/shell.app"
    (app / "shell").chmod(0o755)  # Python does not restore rights
    print("     " + "  ".join(sorted(str(p.relative_to(app)) for p in app.rglob("*") if p.is_file())))
    return app


def plist(app):
    print("\nInfo.plist")
    code, out = run("plutil", "-lint", app / "Info.plist")
    check("Apple's own check", code == 0, out.split(": ")[-1])
    info = plistlib.loads((app / "Info.plist").read_bytes())
    for key, why in KEYS.items():
        check(key, key in info, f"{json.dumps(info.get(key))}   ({why})")
    check("no key without a reason", not info.keys() - KEYS.keys(), ", ".join(info.keys() - KEYS.keys()))
    check("the identifier", info["CFBundleIdentifier"] == APP["id"])
    check("for iPhones, not the simulator", info["CFBundleSupportedPlatforms"] == ["iPhoneOS"])
    check("lowest iOS", info["MinimumOSVersion"] == APP["lowest_ios"], info["MinimumOSVersion"])
    check("the program it names is there", (app / info["CFBundleExecutable"]).is_file())
    return info


def program(app):
    print("\nThe program")
    file = app / "shell"
    _, archs = run("lipo", "-archs", file)
    check("made for", archs == "arm64", archs)
    _, build = run("xcrun", "vtool", "-show-build", file)
    facts = dict(line.split(None, 1) for line in build.splitlines() if len(line.split(None, 1)) == 2)
    check("platform", facts.get("platform") == "IOS", facts.get("platform"))
    check("lowest iOS", facts.get("minos") == APP["lowest_ios"], facts.get("minos"))
    print(f"     built with the iOS {facts.get('sdk')} kit")
    _, libraries = run("otool", "-L", file)
    used = [line.split()[0] for line in libraries.splitlines()[1:]]
    check("uses only what is on every iPhone", all(u.startswith(("/System/Library/Frameworks/", "/usr/lib/")) for u in used),
          " ".join(u.rsplit("/", 1)[-1] for u in used))

    # SideStore's signer writes 16 bytes behind the program's list of parts without looking whether
    # there is room; without room it would overwrite code (its MachOSigner.swift).
    data = file.read_bytes()
    magic, _, _, kind, count, size, flags, _ = struct.unpack_from("<8I", data)
    check("a program that iOS can load anywhere", (magic, kind) == (0xFEEDFACF, 2) and flags & 0x200000 != 0)
    at, first, commands, locked = 32, len(data), [], False
    for _ in range(count):
        command, length = struct.unpack_from("<2I", data, at)
        commands.append(command)
        if command == 0x19:  # a segment, with its sections
            for s in range(struct.unpack_from("<I", data, at + 64)[0]):
                offset = struct.unpack_from("<I", data, at + 72 + 80 * s + 48)[0]
                first = min(first, offset or first)
        if command == 0x2C:  # the place where Apple's own store notes its encryption
            locked = struct.unpack_from("<I", data, at + 16)[0] != 0
        at += length
    if 0x1D in commands:
        print("     carries a signature of the linker's, which the signer replaces")
    else:
        check("room for the signature", first - at >= 16 and not any(data[at:at + 16]), f"{first - at} bytes")
    check("not encrypted", not locked)


def pictures(app, info):
    print("\nIcon and launch color")
    icon = info["CFBundleIcons"]["CFBundlePrimaryIcon"]
    files = [f"{name}@{n}x.png" for name in icon["CFBundleIconFiles"] for n in (2, 3) if (app / f"{name}@{n}x.png").is_file()]
    check("the icon file that SideStore looks for", files != [], " ".join(files))
    _, out = run("xcrun", "assetutil", "--info", app / "Assets.car")
    assets = json.loads(out)
    icons = [a for a in assets if a.get("Name") == icon["CFBundleIconName"]]
    check("the icon in the catalog", icons != [], "; ".join(
        " ".join(f"{k}={a[k]}" for k in ("AssetType", "Idiom", "Scale", "PixelWidth", "Sizes") if k in a) for a in icons))
    name = info["UILaunchScreen"]["UIColorName"]
    colors = [a.get("Color components") for a in assets if a.get("Name") == name and a.get("AssetType") == "Color"]
    ok = bool(colors) and [round(c * 255) for c in colors[0][:3]] == [0x14, 0x14, 0x13]
    check("the launch color in the catalog", ok, colors)


def signing(app, folder):
    print("\nSigning a copy (with no one's name: the stores put the owner's own certificate there)")
    copy = folder / "signed.app"
    shutil.copytree(app, copy)
    code, out = run("codesign", "--force", "--sign", "-", copy)
    check("takes a signature", code == 0, out)
    code, out = run("codesign", "--verify", "--strict", "--deep", "--verbose=2", copy)
    check("the signature holds", code == 0, out.replace(str(folder), "").replace("\n", "; "))
    _, out = run("codesign", "--display", "--entitlements", "-", "--xml", app)
    check("asks for no entitlement", "<key>" not in out)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        app = layout(sys.argv[1], folder)
        info = plist(app)
        program(app)
        pictures(app, info)
        signing(app, folder)
    sys.exit(f"\n{bad} BAD" if bad else 0)
