# Farfile for phones

The phone side of Farfile: the connections and settings synchronised with
the computer, and the alerts of the watched servers as they happen, as the
phone's own notifications. Android and iOS, from one Flutter app.

What it does today:

- **Pairing**: the computer shows a QR code (Farfile, *Sync and phone*);
  the phone scans it, or opens it as a `farfile://pair#…` link from the
  camera app, or takes it pasted. The code carries where the settings are
  kept (a bucket or folder of the user's own), the key they are encrypted
  with, and the ntfy server alerts come through. It is kept in the system's
  secure storage (Keychain, Android Keystore).
- **Alerts**: newest first, each with its level in words and an icon
  (critical, warning, recovered, info), its server, when, and who saw it;
  pull down to ask for what was missed.
- **Servers**: the servers watched on the desktop's dashboard, each with its
  state from the last alerts about it (the worst of the latest level of
  each measure), and their alerts.
- **Connections**: the synchronised connections by folder, with a search,
  read-only (protocol, host, user, path, tags, whether the secret came
  along), each value with a copy button.
- **Settings**: the pairing, the last synchronisation and *Sync now*, the
  paired devices, background alerts on or off, a test alert, unpairing.

The interface is written in French (`lib/l10n/app_fr.arb`) and translated
in English, German and Spanish, like the desktop; it follows the phone's
language, English for any other.

## How it is built

```
mobile/
  lib/                Flutter (Dart): screens, the ntfy stream, notifications,
                      the Android service and the iOS background refresh
  rust/               the Rust side, called through flutter_rust_bridge:
                      pairing, synchronisation, opening alerts
  rust_builder/       cargokit: builds rust/ for each phone ABI from Gradle
                      and Xcode
../core/              farfile-core, shared with the desktop: the encrypted
                      document, the merge between devices, the S3 store,
                      the pairing code, the alerts' envelope
```

`lib/src/bridge.dart` puts the Rust functions behind an interface, so that
the widgets and the background code are tested with a fake
(`test/fakes.dart`), without the native library. `lib/src/engine.dart` is
what runs without a screen (synchronise, poll, take in an alert); the app,
the Android service and the iOS background task each build one in their
own isolate, after `ensureRust()`.

What the phone keeps, in its application support folder:

| file | what |
| --- | --- |
| `items.bin` | the synchronised items, secrets included, sealed with the pairing's key (written by `rust/`) |
| `sync-state.json` | the device id and what it last agreed on with the store: hashes and dates only |
| `alerts.json` | the last 500 alerts and the id of the last ntfy message seen |
| `app-prefs.json` | background alerts on or off, how the last synchronisation went |

## Alerts in the background

Alerts are sent to a topic of an ntfy server (`ntfy.sh` or the user's own),
named after the pairing's key and sealed with it: the server only sees
opaque text. The desktop sends those of its dashboard while it runs.

- **Android**: a foreground service (`flutter_foreground_task`) keeps the
  topic's JSON stream open in an isolate of its own, shows each alert at
  once, comes back after every cut asking for what came since the last
  message, and synchronises every few hours. Android shows its permanent
  notification ("Farfile is watching your servers"). Its type is
  `specialUse` (see `AndroidManifest.xml`): `dataSync` may only run six
  hours a day from Android 15 on and may not start at boot. The app asks to
  be left out of battery saving when background alerts are turned on, since
  Doze would otherwise hold the connection back. Three channels: critical
  (high importance), warnings (default), recoveries and information (low).
- **iOS**: no app may keep a connection open in the background. While the
  app is open it listens live; closed, iOS wakes it now and then for a
  background refresh (`BGTaskScheduler` through `workmanager`, identifier
  `io.github.moulmandev.farfile.refresh`), when it sees fit (often every
  few hours, less on a phone rarely used), and it then polls ntfy and shows
  what came. Live alerts on a closed iPhone need Apple's push service
  (APNs): an Apple Developer account and a relay holding its key. Not done
  yet.

## Build

Android, on this Windows machine (Flutter 3.44, Android SDK 36, NDK 28, the
Rust targets `aarch64-linux-android`, `armv7-linux-androideabi`,
`x86_64-linux-android`):

```sh
cd mobile
flutter build apk --debug --target-platform android-arm64   # a phone
flutter build apk --debug --target-platform android-x64     # the emulator
```

`android/gradle.properties` turns Kotlin's incremental compilation off:
with the pub cache on `C:` and the project on `E:`, its caches fail the build
("different roots").

iOS needs a Mac with Xcode (or a macOS CI runner): `flutter build ios
--no-codesign` checks that it builds; running on an iPhone needs signing.
The deployment target is iOS 14 (the `workmanager` plugin's minimum).

Tests:

```sh
flutter analyze
flutter test                                  # Dart: store, ntfy, engine, screens
cd rust && CARGO_TARGET_DIR=target-host cargo test   # Rust side
```

After changing a function under `rust/src/api/`, regenerate the Dart
bindings (`lib/src/rust/`) from `mobile/`:

```sh
flutter_rust_bridge_codegen generate
```

The icons come from the desktop's (the 256 px frame of `assets/farfile.ico`,
saved as `assets/icon-256.png`): `dart run flutter_launcher_icons`. The
notification icon (`ic_stat_farfile`, white on transparent) is the folder of
that icon.

## Trying it without the desktop

Two ignored tests of `rust/src/api/alerts.rs` stand in for the computer,
against throwaway containers (an emulator reaches this computer at
`10.0.2.2`):

```sh
docker run -d --name ff-ntfy -p 127.0.0.1:19411:80 binwiederhier/ntfy serve
docker run -d --name ff-s3 -p 127.0.0.1:19410:9000 -e RUSTFS_ACCESS_KEY=dev \
  -e RUSTFS_SECRET_KEY=devsecret123 -e RUSTFS_VOLUMES=/data rustfs/rustfs /data
curl --aws-sigv4 "aws:amz:us-east-1:s3" --user dev:devsecret123 -X PUT http://127.0.0.1:19410/farfile-mobile

cd rust
# Two connections and a watched server in the store; the pairing code in code.txt.
S3V_DEV_MOBILE="http://127.0.0.1:19410,http://10.0.2.2:19410,dev,devsecret123,farfile-mobile,http://10.0.2.2:19411,code.txt" \
  CARGO_TARGET_DIR=target-host cargo test dev_seed_store -- --ignored
# Pair the emulator through the link, as the camera app would.
adb shell "am start -a android.intent.action.VIEW -d '$(cat code.txt)' io.github.moulmandev.farfile"
# An alert about the watched server (critical, warning, ok or info).
S3V_DEV_ALERT="code.txt,http://127.0.0.1:19411,critical" \
  CARGO_TARGET_DIR=target-host cargo test dev_publish_alert -- --ignored
```
