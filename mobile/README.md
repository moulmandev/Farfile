# Farfile for phones

The phone side of Farfile: the connections and settings synchronised with
the computer, and the alerts of the watched servers as they happen, as the
phone's own notifications. Android and iOS, from one Flutter app.

What it does today:

- **Pairing**: the computer shows a QR code (Farfile, *Synchronisation et
  téléphone*); the phone scans it, or opens it as a `farfile://pair#…` link
  from the camera app, or takes it pasted. The code carries where the
  settings are kept (an S3 bucket, or a folder of an SFTP server, of the
  user's own), the key they are encrypted with, and the ntfy server alerts
  come through. It is kept in the system's secure storage (Keychain,
  Android Keystore).
- **Alerts**: newest first, each with its level in words and an icon
  (critical, warning, recovered, info), its server, when, and who saw it
  (a computer, or the server itself); pull down to ask for what was missed.
  A server's collector sends figures without words: the phone writes them
  in its language ("disque / à 96 % · seuil : 95 %"). The same news from a
  computer and from the server (same server, figure and level within ten
  minutes) is kept once.
- **Servers**: the dashboard. Each server watched on the desktop is read
  live over SSH every five seconds while the tab shows and the app is in
  front: processor, memory, fullest disk, load and uptime, each with its
  level against the desktop's thresholds, in words; a tap shows it in full
  (every disk, swap, load averages, network, system, its last alerts). It
  logs in with what the computer synchronised: the password, the key file
  and its passphrase, or the keychain identity. A server behind a jump
  host, or reached only through the computer's SSH agent, says so instead.
  The server's key is checked against the one the computer trusts, else
  learnt on first use; a key that changed is refused, both fingerprints
  shown, until the user trusts the new one.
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
                      pairing, synchronisation, opening alerts, reading
                      servers for the dashboard (SSH sessions kept between
                      readings, closed after a minute unused)
  rust_builder/       cargokit: builds rust/ for each phone ABI from Gradle
                      and Xcode
../core/              farfile-core, shared with the desktop: the encrypted
                      document, the merge between devices, the S3 and SFTP
                      stores, the pairing code, the alerts' envelopes, SSH
                      and the script that reads a server (feature ssh-ring)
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
| `host-keys.json` | the servers' keys trusted on this phone, by `host:port` (fingerprints) |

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

Ignored tests of `rust/src/api/alerts.rs` stand in for the computer,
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

For the dashboard, an SSH server is both the store (an SFTP folder) and the
watched server, reached by password, by key file and through a jump host
(which the phone cannot do, and says so). The emulator image is x86_64:
build with `--target-platform android-x64` for it.

```sh
ssh-keygen -t ed25519 -N "" -f id_test
docker run -d --name ff-ssh -p 127.0.0.1:19520:2222 -e PUID=1000 -e PGID=1000 \
  -e PASSWORD_ACCESS=true -e USER_NAME=dev -e USER_PASSWORD=devpass123 \
  -e "PUBLIC_KEY=$(cat id_test.pub)" linuxserver/openssh-server
S3V_DEV_DASHBOARD="127.0.0.1,10.0.2.2,19520,dev,devpass123,id_test,code.txt" \
  CARGO_TARGET_DIR=target-host cargo test dev_seed_dashboard -- --ignored
```

The same container runs the live tests of the dashboard and of SFTP stores:

```sh
S3V_TEST_MOBILE_SSH="dev:devpass123@127.0.0.1:19520" S3V_TEST_MOBILE_KEY=id_test \
  CARGO_TARGET_DIR=target-host cargo test -- --ignored a_live_server an_sftp_store
```

For the file browser and the terminal, an S3, an SSH and an FTP server
(passive ports published as they are; the phone connects back to the
address it dialled):

```sh
docker run -d --name ff-files-s3 -p 127.0.0.1:19700:9000 -e RUSTFS_ACCESS_KEY=devaccess \
  -e RUSTFS_SECRET_KEY=devsecret123 -e RUSTFS_VOLUMES=/data rustfs/rustfs /data
docker run -d --name ff-files-ssh -p 127.0.0.1:19701:2222 -e PUID=1000 -e PGID=1000 \
  -e PASSWORD_ACCESS=true -e USER_NAME=dev -e USER_PASSWORD=devpass123 linuxserver/openssh-server
docker run -d --name ff-files-ftp -p 127.0.0.1:19702:21 -p 127.0.0.1:19710-19719:19710-19719 \
  -e "USERS=dev|devpass123" -e ADDRESS=127.0.0.1 -e MIN_PORT=19710 -e MAX_PORT=19719 \
  delfer/alpine-ftp-server
# The three connections in an SFTP store on the SSH server; the pairing code in code.txt.
S3V_DEV_FILES="127.0.0.1,10.0.2.2,19700,devaccess,devsecret123,19701,19702,dev,devpass123,code.txt" \
  CARGO_TARGET_DIR=target-host cargo test dev_seed_files -- --ignored
```

The core's live tests of the same servers:
`S3V_TEST_S3_FILES=http://127.0.0.1:19700,devaccess,devsecret123`,
`S3V_TEST_SFTP=dev:devpass123@127.0.0.1:19701` and
`S3V_TEST_FTP=dev:devpass123@127.0.0.1:19702` with
`cargo test --features files-ring -- --ignored` in `core/`.

For the database client, a MySQL, a MariaDB, a PostgreSQL and a MongoDB
server, and an SSH server on the same Docker network to tunnel through
(its SFTP folder is the store; it forwards once `AllowTcpForwarding` is on):

```sh
docker network create --subnet 10.251.79.0/24 ffphone-db-net
docker run -d --name ffphone-db-mysql --network ffphone-db-net -p 127.0.0.1:19601:3306 \
  -e MYSQL_ROOT_PASSWORD=rootpw mysql:8
docker run -d --name ffphone-db-mariadb --network ffphone-db-net -p 127.0.0.1:19602:3306 \
  -e MARIADB_ROOT_PASSWORD=rootpw mariadb:11
docker run -d --name ffphone-db-postgres --network ffphone-db-net -p 127.0.0.1:19603:5432 \
  -e POSTGRES_PASSWORD=rootpw postgres:17
docker run -d --name ffphone-db-mongo --network ffphone-db-net -p 127.0.0.1:19604:27017 \
  -e MONGO_INITDB_ROOT_USERNAME=root -e MONGO_INITDB_ROOT_PASSWORD=rootpw mongo:8
docker run -d --name ffphone-db-ssh --network ffphone-db-net -p 127.0.0.1:19605:2222 \
  -e PUID=1000 -e PGID=1000 -e PASSWORD_ACCESS=true -e USER_NAME=dev \
  -e USER_PASSWORD=devpass123 linuxserver/openssh-server
docker exec ffphone-db-ssh sed -i 's/^AllowTcpForwarding no/AllowTcpForwarding yes/' /config/sshd/sshd_config
docker restart ffphone-db-ssh

cd rust
# Every call, on each server, directly and through the tunnel.
S3V_TEST_DB="mysql=root:rootpw@127.0.0.1:19601/ffphone-db-mysql:3306,mariadb=root:rootpw@127.0.0.1:19602/ffphone-db-mariadb:3306,postgres=postgres:rootpw@127.0.0.1:19603/ffphone-db-postgres:5432,mongo=root:rootpw@127.0.0.1:19604/ffphone-db-mongo:27017" \
  S3V_TEST_DB_SSH="dev:devpass123@127.0.0.1:19605" \
  CARGO_TARGET_DIR=target-host cargo test live_phone_database_calls -- --ignored
# The connections in the store (MySQL and MongoDB directly, MariaDB,
# PostgreSQL and MongoDB through the SSH server); the pairing code in code.txt.
S3V_DEV_DATABASES="127.0.0.1,10.0.2.2,19605,dev,devpass123,rootpw,code.txt" \
  CARGO_TARGET_DIR=target-host cargo test dev_seed_databases -- --ignored
```
