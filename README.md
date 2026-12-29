# An iPhone app around one web page

A full-screen web view that opens the server you tell it to, made to feel like an app of its own.
Written in Rust, straight on UIKit and WebKit through the [`objc2`](https://github.com/madsmtm/objc2)
crates: no Swift, no Objective-C, no Xcode project. iOS 15 or later. Test builds, for one person's use.

| Where | What |
| --- | --- |
| `src/` | the app |
| `app/` | its name, settings, icon and launch color, and what is new in the next release |
| `tools/` | makes the `.ipa`, examines it, writes `source.json`; and the check for private words |
| `test/` | a made-up server, the steps a robot finger takes in the app on three simulated iPhones, a comparison with what Xcode would make |
| `source.json` | what SideStore, FlareStore and AltStore read to offer the app and its updates |

**A release:** write `app/whats-new.txt`, push, start the `release` workflow. It runs every check, publishes
the `.ipa` those checks made, unsigned, and puts it on top of `source.json`. The version rises by itself.

**After cloning:** `git config core.hooksPath .githooks`. The hooks refuse a commit or a push that carries a
word from a private list kept outside this repository, or another name than this account's.

The bolt in the icon is from [Noto Emoji](https://github.com/googlefonts/noto-emoji), Copyright 2013
Google, Inc., under the Apache License 2.0 (`app/icon-LICENSE.txt`).
