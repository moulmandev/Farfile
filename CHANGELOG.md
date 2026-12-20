# Changelog

Each release's section here becomes its notes on GitHub, and what the update
dialog shows. Add a `## x.y.z` section before tagging `vx.y.z`.

## 0.6.3

- **Synchronisation recovers when its server stops taking the password.**
  A synchronisation kept in a folder of an SFTP server logs in with what
  its connection had when it was set up. If that server later refuses it
  (password logins for root switched off, say) while the connection still
  gets in with a key of `~/.ssh`, Farfile now takes that key for the
  synchronisation and tries again at once. A phone that uses the
  synchronisation then needs the pairing code scanned again. New set-ups
  take that key from the start.
- **The warning is clearer, and shown once.** When the server refuses the
  login, the message names it and says what to do, instead of an
  untranslated "the server refused the login" coming back every minute.

## 0.6.2

- **Copying in the terminal works the same everywhere.** In vim, nano, mc
  and the other programs that take the mouse, dragging now selects text and
  the right button opens the menu (Copy, Paste…), as at the prompt: no need
  to hold Shift any more. The programs keep clicks, double clicks and the
  wheel. A right click that slips a few pixels or lasts a moment opens the
  menu too, where it used to wipe the selection.
- **Safer mirror synchronisation.** Mirror mode deletes nothing unless every
  listing was read in full and every selected transfer succeeded. A folder
  that cannot be listed completely, a special file, or two names that would
  clash stop the comparison with a message, instead of passing for missing
  files. After a failed or cancelled transfer, compare again to review the
  deletions still pending.

## 0.6.1

- **Databases imported from the other clients.** The import of connections
  now also finds the database connections of HeidiSQL, MySQL Workbench,
  MongoDB Compass, DBeaver, Navicat, pgAdmin 4, DataGrip (and the database
  tool of the other JetBrains IDEs), TablePlus, Beekeeper Studio, Robo 3T,
  DbGate, Sequel Ace and Sequel Pro, VS Code's SQLTools, and in the
  database tools' own files (PostgreSQL's `pgpass` and `pg_service.conf`,
  MySQL's `.mylogin.cnf` and `.my.cnf`), with their folders, colours and
  passwords wherever the client keeps them where they can be read (on
  Windows, those Windows protects for you too). A database reached through
  an SSH tunnel brings the SSH server along as a connection of its own,
  listed once however many databases use it, and is linked to it.
  `pgpass` also gives the passwords the clients left out, as PostgreSQL
  itself would. Passwords kept in the macOS Keychain, behind a master
  password or by the client itself are named in the list, to be typed
  again

## 0.6.0

- **A database client.** MySQL and MariaDB, PostgreSQL and MongoDB
  connections open in a tab of their own: the tree of the server's
  databases (with schemas for PostgreSQL), their tables, views and
  collections with sizes and row estimates; the rows of a table, paged,
  sorted and filtered, edited in place (cells, NULL, new and deleted rows,
  found by primary key) or a collection's documents edited as JSON; the
  structure of a table and forms to change it (columns, primary key,
  indexes, foreign keys, rename, empty, drop); a query editor in colours
  that runs everything or the selection with Ctrl+Enter, shows each
  statement's result, can stop a long query and exports to CSV or JSON;
  and the server's databases, users and privileges (MongoDB roles).
  Nothing changes behind your back: every change is first shown as the
  statements that will run, which you can copy, and runs in a transaction
  when the server allows it. A database that only listens on its own
  server is reached through the tunnel of a saved SSH connection, which
  logs in exactly as its terminal does (agent, keys, jump hosts, known
  hosts)
- Phone: the same database client, synchronised from the computer:
  databases, tables and collections; rows in a grid, edited in a form
  (value, NULL or default), added and deleted; the structure and its
  changes; MongoDB documents as JSON; a console for SQL and MongoDB
  commands with its history, shared as CSV or JSON; databases, users and
  privileges. Every change is reviewed as its statements first. Through
  the tunnel of an SSH connection that logs in with a password, a key file
  or an identity (not the agent, which a phone does not have)
- Phone: files on S3, SFTP and FTP connections: buckets and folders,
  preview of small text files and pictures, download, open or share,
  upload from the phone, rename, delete, new folder, S3 sharing links,
  and the transfers with their progress
- Phone: SSH terminals: a full terminal sized to the screen, with a row of
  the keys a phone keyboard lacks (Esc, Tab, Ctrl, Alt, arrows), several
  sessions, copy and paste, and the screen kept on

## 0.5.2

- Phone: the dashboard draws, as the computer's does. Each server's card
  shows its processor, memory and fullest disk as rings, its load and
  uptime, and the processor's last half hour as a curve. A server's page
  has charts of the processor, memory, load per core, network (received
  and sent) and fullest disk over 30 minutes, 6 hours, 24 hours or 7 days,
  with the warning threshold as a line and the value under the finger;
  every disk as a gauge with its threshold. A server whose offline history
  is on has its charts filled at once, from what its collector kept;
  otherwise they draw as the phone reads it. A figure in alert keeps its
  word and icon, never its colour alone

## 0.5.1

- Phone: the servers this computer logs in to with a key of `~/.ssh`
  (`id_ed25519`, `id_ecdsa` or `id_rsa`, tried automatically when a
  connection names no key file and has no password) now show on the
  phone's dashboard too, instead of "no password nor key synchronised".
  The synchronisation sends the key the server accepted, end-to-end
  encrypted like the passwords; a key protected by a passphrase is never
  sent. Computers with different keys in `~/.ssh` keep the first one sent
  rather than overwriting each other's

## 0.5.0

- **The mobile app, for Android and iOS** (`farfile-android.apk`,
  `farfile-ios-unsigned.ipa`): paired with a computer by scanning a QR
  code, it gets the same connections and receives the alerts of the watched
  servers as notifications, live, even with the app closed (on Android; on
  iOS while the app is open or when iOS lets it look). The **Serveurs** tab
  is a live dashboard: each watched server read over SSH every few seconds
  while it shows (processor, memory, fullest disk, load, uptime, each level
  in words against your thresholds), with a page per server for every disk,
  the network and its last alerts. It logs in with the password, key file
  or keychain identity synchronised from the computer, checks the server's
  key against the one the computer trusts, and asks before trusting a key
  that changed. In English, French, German and Spanish. The APK installs
  over the previous one (every release is signed with the same key); the
  iOS file is unsigned, for sideloading with your own Apple ID
- **Synchronisation and phone** (**Synchronisation et téléphone…** in the ⓘ
  menu at the foot of the list): the connections, their passwords and
  secret keys, their private key files, the identities of the SSH keychain,
  the folders, the keys of the servers you trust, and the watched servers
  with their thresholds are kept the same on every computer and on the
  phone. Through one file in a bucket or in a folder of an SFTP server of
  yours, encrypted end to end with a random 256-bit key that only your
  devices hold. Another computer joins with the pairing code; a phone scans
  it as a QR code. Changes go both ways within a minute, the latest one
  winning; a deleted connection stays deleted. A key file missing on a
  computer is kept in Farfile's settings folder and used to connect.
  Connections that log in only through the SSH agent, or through a jump
  host, cannot hold the file
- **Alerts on the phone, with the computer off**: the dashboard's alerts go
  to the paired phones through ntfy (ntfy.sh or a server of your own),
  encrypted so that the server only sees opaque text, with **Envoyer une
  alerte de test**. A server whose offline history is on also sends its own
  alerts: each minute its script checks your thresholds (processor, memory,
  swap, load, and the disks every five minutes) and posts each alert that
  starts, gets worse or ends, encrypted with the `openssl` command and sent
  with curl or wget. While a computer watches the server, the computer
  tells the phone and the server keeps quiet, so nothing comes twice. The
  server's page says whether its alerts are active, or what is missing
- Offline history on a server without cron: **Installer cron et activer**
  installs it in one click (apt, dnf, yum, zypper or pacman), then the
  script. Offered when the account is root or has sudo; a sudo that asks
  for a password is told so, and nothing is changed
- Dialogs taller than the window, such as the form of an SFTP connection
  in a small window, scroll instead of being cut off at the top and the
  bottom; Tab scrolls to the field it reaches

## 0.4.0

- Monitoring: history kept while Farfile is closed, for the servers you
  choose (**Historique hors connexion…** in the menu of a server, or on its
  page). A short script, run by cron once a minute, writes one line on the
  processor, memory, load and network of the server, and its disks every
  quarter of an hour, in `~/.local/share/farfile` for eight days at most.
  Farfile reads them back when it connects again, and the charts have no
  gap. Nothing stays running and nothing is sent: about 2 ms of processor a
  minute, 100 KB a day. No administrator rights needed; the line it adds to
  the crontab goes with it when it is removed, the other lines untouched.
  Updated by itself when a new version or new disks need it

## 0.3.0

- Monitoring: five views of the dashboard, chosen at its top and kept for
  next time. Cards made of the widgets you pick, in the order and style you
  pick (gauge, curve, ring, figure), with ready-made sets; a sortable list,
  grouped by folder or state; a heat map of every server over time; every
  server on the same chart, with a small chart each underneath; and a wall
  of large tiles for a screen of its own, in full screen if wanted
- A click on a server shows it in full: processor, memory, network and
  load as charts with axes, every disk with when it will be full at the
  pace it fills, and its alerts
- Charts over 30 minutes, 6 hours, 24 hours or 7 days: what the watched
  servers did is kept on disk, so it survives a restart
- Folder sizes on demand: a button above the files measures every folder
  shown, its size filling in as it comes, and can be stopped; a folder that
  could not be read is said, as the real size may then be larger
- Folders deleted over SFTP go in one command on the server (`rm -rf`)
  instead of a request per file: a thousand files in a tenth of a second
  rather than forty seconds on a distant server. Accounts limited to SFTP
  still delete file by file
- Fixed: deleting a link to a folder over SFTP emptied the folder it
  points to. Now only the link goes

## 0.2.0

- The interface speaks English, French, German and Spanish: the system's
  language by default, or the one chosen from the globe at the foot of the
  list of connections; sizes, decimals and dates follow it. Copies already
  in use stay in French until another language is chosen
- The installer speaks them too
- Monitoring: a dashboard of several SSH servers at once (processor,
  memory, disks, load, network, the last half hour as curves), opened
  from **Surveillance** under "Cet ordinateur". Alerts when a disk, the
  memory, the processor, the swap or the load crosses its threshold
  (85 % to warn and 95 % critical by default, some only after lasting a
  few minutes), or when a server stops answering; thresholds for all
  servers or for one, told by a message in the window, a Windows
  notification and the taskbar button, as chosen. Closing the window can
  keep watching from the notification area. A login the server refuses
  pauses its watch rather than trying again

## 0.1.0

- First release: files on S3, SFTP and FTP (explicit FTPS too), SSH and local
  terminals, and this computer's own files, in tabs, with two views side
  by side
- S3: buckets and their settings (versioning, lifecycle, CORS, policy,
  public access), object versions, metadata, sharing links; path-style
  addressing for buckets with dots in their names (Wasabi, MinIO and the
  like)
- Transfers that resume, with speed limits, a number running at once,
  rules for files that exist already, pausing, and folder synchronisation
- Copies between the two views, from any connection to any other; drag
  and drop with the file manager, both ways
- A built-in text editor with syntax colours, encodings and line endings,
  saving straight back to the server; or any local program, the file sent
  back when it is saved there
- A quick preview of files without downloading them, a search below a
  folder by name, kind, size and date, and logs followed as they grow
- Rename, move and copy on the server, permissions and owner, folder sizes
  and bookmarks
- SSH: agents (Windows' OpenSSH agent, 1Password, Bitwarden, Pageant), key
  files, a keychain of identities shared by connections, new keys made and
  installed on servers, jump hosts, port forwarding (-L, -R, -D)
- Terminals with search, links, session logs, saved commands, typing into
  several at once, and a live overview of the server
- Connections in folders, with favourites, colours and tags, Ctrl+K to
  open one by name, an encrypted export, and an import from FileZilla,
  Windows Terminal and ~/.ssh/config; the tabs open at closing come back at
  the next start
- Windows installer that keeps Farfile up to date, and portable builds for
  Windows and Linux that ask before updating; downloads are checked against
  their SHA-256
