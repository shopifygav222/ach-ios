#!/usr/bin/env python3
"""What would Xcode have made of the same app?   xcode_compare.py <shell.app made by tools/bundle.py>

Builds an empty iPhone app in a throwaway Xcode project with our icon and settings, and compares its
Info.plist and files with ours. A difference without a reason below is an error.
"""
import json
import pathlib
import plistlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = json.loads((ROOT / "app/app.json").read_text())

REASONS = {
    "BuildMachineOSBuild": "names the Mac it was built on; nobody needs it",
    "DTCompiler": "names Apple's C compiler, which our program never met",
    "CFBundleName": "Xcode takes the program's name, ours is the app's",
}


def project(folder, version, build):
    settings = {
        "SDKROOT": "iphoneos",
        "ARCHS": "arm64",
        "IPHONEOS_DEPLOYMENT_TARGET": APP["lowest_ios"],
        "TARGETED_DEVICE_FAMILY": "1",
        "PRODUCT_NAME": "shell",
        "PRODUCT_BUNDLE_IDENTIFIER": APP["id"],
        "MARKETING_VERSION": version,
        "CURRENT_PROJECT_VERSION": build,
        "ASSETCATALOG_COMPILER_APPICON_NAME": "AppIcon",
        "INFOPLIST_FILE": str(ROOT / "app/Info.plist"),
        "GENERATE_INFOPLIST_FILE": "YES",
        "INFOPLIST_KEY_CFBundleDisplayName": APP["name"],
        "CODE_SIGNING_ALLOWED": "NO",
    }
    (folder / "main.c").write_text("int main(void) { return 0; }\n")
    refs = {
        "source": {"isa": "PBXFileReference", "path": "main.c", "sourceTree": "<group>", "lastKnownFileType": "sourcecode.c.c"},
        "assets": {"isa": "PBXFileReference", "path": str(ROOT / "app/Assets.xcassets"), "sourceTree": "<absolute>",
                   "lastKnownFileType": "folder.assetcatalog"},
        "app": {"isa": "PBXFileReference", "path": "shell.app", "sourceTree": "BUILT_PRODUCTS_DIR",
                "explicitFileType": "wrapper.application"},
    }
    objects = refs | {
        "group": {"isa": "PBXGroup", "children": list(refs), "sourceTree": "<group>"},
        "source in": {"isa": "PBXBuildFile", "fileRef": "source"},
        "assets in": {"isa": "PBXBuildFile", "fileRef": "assets"},
        "sources": {"isa": "PBXSourcesBuildPhase", "buildActionMask": "2147483647", "files": ["source in"]},
        "resources": {"isa": "PBXResourcesBuildPhase", "buildActionMask": "2147483647", "files": ["assets in"]},
        "release": {"isa": "XCBuildConfiguration", "name": "Release", "buildSettings": settings},
        "releases": {"isa": "XCConfigurationList", "buildConfigurations": ["release"], "defaultConfigurationName": "Release"},
        "empty": {"isa": "XCBuildConfiguration", "name": "Release", "buildSettings": {}},
        "empties": {"isa": "XCConfigurationList", "buildConfigurations": ["empty"], "defaultConfigurationName": "Release"},
        "target": {"isa": "PBXNativeTarget", "name": "shell", "productName": "shell", "productReference": "app",
                   "productType": "com.apple.product-type.application", "buildConfigurationList": "releases",
                   "buildPhases": ["sources", "resources"], "buildRules": [], "dependencies": []},
        "project": {"isa": "PBXProject", "buildConfigurationList": "empties", "compatibilityVersion": "Xcode 14.0",
                    "mainGroup": "group", "targets": ["target"], "projectDirPath": "", "projectRoot": ""},
    }
    # Xcode's own names for the parts are 24 hexadecimal digits.
    names = {name: f"{number:024X}" for number, name in enumerate(objects, 1)}
    links = ("fileRef", "productReference", "buildConfigurationList", "mainGroup")
    lists = ("children", "files", "buildConfigurations", "buildPhases", "targets")
    for part in objects.values():
        for key in links:
            if key in part:
                part[key] = names[part[key]]
        for key in lists:
            if key in part:
                part[key] = [names[v] for v in part[key]]
    path = folder / "shell.xcodeproj"
    path.mkdir()
    (path / "project.pbxproj").write_bytes(plistlib.dumps({
        "archiveVersion": "1", "classes": {}, "objectVersion": "56",
        "objects": {names[name]: part for name, part in objects.items()}, "rootObject": names["project"],
    }))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    app = pathlib.Path(sys.argv[1])
    ours = plistlib.loads((app / "Info.plist").read_bytes())
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder).resolve()
        project(folder, ours["CFBundleShortVersionString"], ours["CFBundleVersion"])
        done = subprocess.run(["xcodebuild", "-project", "shell.xcodeproj", "-target", "shell", "-configuration", "Release",
                               "build", f"SYMROOT={folder}/out", f"OBJROOT={folder}/tmp"],
                              cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        if done.returncode:
            sys.exit(done.stdout[-6000:])
        theirs_app = folder / "out/Release-iphoneos/shell.app"
        theirs = plistlib.loads((theirs_app / "Info.plist").read_bytes())
        files = [{str(p.relative_to(a)) for p in a.rglob("*") if p.is_file()} for a in (app, theirs_app)]

    bad = 0
    for key in sorted(ours.keys() | theirs.keys()):
        a, b = ours.get(key, "-"), theirs.get(key, "-")
        if a != b:
            bad += key not in REASONS
            print(f"{'BAD' if key not in REASONS else 'ok '}  {key}: ours {a!r}, Xcode's {b!r}. {REASONS.get(key, '')}")
    same = sum(ours.get(key) == value for key, value in theirs.items())
    print(f"{same} of Xcode's {len(theirs)} keys are the same in ours")
    print("files only in ours:", sorted(files[0] - files[1]) or "none", "| only in Xcode's:", sorted(files[1] - files[0]) or "none")
    bad += files[0] != files[1]
    sys.exit(1 if bad else 0)
