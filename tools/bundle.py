#!/usr/bin/env python3
"""Makes the app out of the finished program, without an Xcode project.

  bundle.py iphoneos|iphonesimulator <program> <version> <build> <folder>

It leaves <folder>/shell.app, and for iphoneos also <folder>/app.ipa, unsigned.
Runs on a Mac: the icon and the launch color go through Apple's asset compiler.
"""
import json
import pathlib
import plistlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = json.loads((ROOT / "app/app.json").read_text())


def run(*command):
    done = subprocess.run([str(c) for c in command], stdout=subprocess.PIPE, text=True)
    if done.returncode:
        sys.exit(f"FAILED: {' '.join(map(str, command[:2]))}\n{done.stdout}")
    return done.stdout


def apple(platform):
    """What Xcode writes about itself into every app."""
    sdk = dict(
        line.split(": ", 1) for line in run("xcodebuild", "-version", "-sdk", platform).splitlines() if ": " in line
    )
    xcode, build = (line.split()[-1] for line in run("xcodebuild", "-version").splitlines()[:2])
    number = (xcode.split(".") + ["0", "0"])[:3]
    return {
        "DTPlatformName": platform,
        "DTPlatformVersion": sdk["PlatformVersion"],
        "DTPlatformBuild": sdk["ProductBuildVersion"],
        "DTSDKName": platform + sdk["SDKVersion"],
        "DTSDKBuild": sdk["ProductBuildVersion"],
        "DTXcode": "".join(number).zfill(4),
        "DTXcodeBuild": build,
        "CFBundleSupportedPlatforms": [{"iphoneos": "iPhoneOS", "iphonesimulator": "iPhoneSimulator"}[platform]],
    }


def bundle(platform, program, version, build, folder):
    app = folder / "shell.app"
    shutil.rmtree(app, ignore_errors=True)
    app.mkdir(parents=True)
    shutil.copy(program, app / "shell")
    (app / "shell").chmod(0o755)
    (app / "PkgInfo").write_bytes(b"APPL????")

    # Apple's asset compiler: the icon in every size, the launch color, and what to say about them.
    partial = folder / "icon.plist"
    print(run(
        "xcrun", "actool", ROOT / "app/Assets.xcassets", "--compile", app, "--platform", platform,
        "--minimum-deployment-target", APP["lowest_ios"], "--target-device", "iphone", "--app-icon", "AppIcon",
        "--output-partial-info-plist", partial, "--output-format", "human-readable-text",
        "--compress-pngs", "--errors", "--warnings", "--notices",
    ))
    info = plistlib.loads((ROOT / "app/Info.plist").read_bytes())
    info |= plistlib.loads(partial.read_bytes())
    info |= apple(platform)
    info |= {
        "CFBundleName": APP["name"],
        "CFBundleDisplayName": APP["name"],
        "CFBundleIdentifier": APP["id"],
        "CFBundleExecutable": "shell",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": build,
        "MinimumOSVersion": APP["lowest_ios"],
    }
    (app / "Info.plist").write_bytes(plistlib.dumps(info, fmt=plistlib.FMT_BINARY))

    if platform == "iphonesimulator":
        run("codesign", "--force", "--sign", "-", app)  # the simulator wants a signature; "-" is nobody's
        return
    with zipfile.ZipFile(folder / "app.ipa", "w", zipfile.ZIP_DEFLATED) as ipa:
        for path in [app, *sorted(app.rglob("*"))]:
            ipa.write(path, pathlib.Path("Payload") / path.relative_to(folder))


if __name__ == "__main__":
    if len(sys.argv) != 6:
        sys.exit(__doc__)
    platform, program, version, build, folder = sys.argv[1:]
    bundle(platform, program, version, build, pathlib.Path(folder).resolve())
