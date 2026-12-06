# Safe

**Password-locked folders for Windows: a tiny portable tray app that blocks access to the folders you choose, with an Arabic interface.**

Version: **2027.1.0.0**

![Safe](docs/banner-top.webp)

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-22d3ee?style=flat-square&labelColor=0b0f14) ![Offline](https://img.shields.io/badge/Offline-no%20network-3fb950?style=flat-square&labelColor=0b0f14) ![Rust](https://img.shields.io/badge/Language-Rust-ce412b?style=flat-square&labelColor=0b0f14) ![Size](https://img.shields.io/badge/Size-2.85%20MB%20zip-a78bfa?style=flat-square&labelColor=0b0f14) ![License](https://img.shields.io/badge/License-MIT-3fb950?style=flat-square&labelColor=0b0f14) ![Version](https://img.shields.io/badge/Version-2027.1.0.0-22d3ee?style=flat-square&labelColor=0b0f14) ![Portable](https://img.shields.io/badge/Portable-no%20installer-2dd4bf?style=flat-square&labelColor=0b0f14) ![Arabic](https://img.shields.io/badge/Interface-Arabic-a78bfa?style=flat-square&labelColor=0b0f14) ![NTFS ACL](https://img.shields.io/badge/Protection-NTFS%20ACL-2dd4bf?style=flat-square&labelColor=0b0f14) ![Crypto](https://img.shields.io/badge/Crypto-PBKDF2%20%2B%20AES--GCM-ce412b?style=flat-square&labelColor=0b0f14)

---

## About

Safe is a very small app that sits next to the clock in Windows and lets you lock any folder on your PC behind a password.
Nobody can open a locked folder, see what is inside, copy, move or delete it, until the password is entered.
No installer: a single `Safe.exe` that you put anywhere and run.

---

## Features

![Safe features](docs/banner-features.webp)

- **Any number of locked folders.** Drag a folder onto the window or paste its path.
- **A main password plus an optional per-folder password**, and a recovery code `RK-XXXX-XXXX` in case you forget.
- **Groups:** a set of folders that lock and unlock together, with a single admin prompt instead of one per folder, and one shared password per group.
- **Key file (ملف مفتاح):** a single file you keep on a flash drive. Drop it on the window and everything opens, and it lets you set a new main password even if you forgot the old one.
- **All passwords in one screen:** every folder and group password, behind the main password (the 🔑 button).
- **Ask before every lock:** main password or a custom password for these folders, whichever you pick.
- **Right-click in Explorer:** "فتح بـ Safe" on a locked folder asks for its password and opens it without opening the app.
- **Statistics with charts:** how many folders are locked, a donut and a 7-day bar chart of attempts, data size and uptime.
- **A normal window:** resizable, maximises from the title bar, and it reopens at the size you left it.
- **Enter confirms** in every dialog.
- **Hide the folder** while it is locked (optional), so it does not show up in Explorer at all.
- **Quick lock:** type a word on the main screen and press Enter, long-press the "safe run" button, or press `Ctrl+Alt+S` from anywhere.
- **Auto-lock** when the PC is left untouched (1 / 2 / 5 / 10 minutes, default 2).
- **Unlock from the tray:** right-click the icon, "Open locked folder", then the password.
- **Encrypted backup** of all settings, encrypted passwords and saved permissions, with restore at any time.
- **Health check** that verifies every folder is really locked (permissions, hiding, icon, name). Repair only ever locks; it never unlocks anything.
- **Attempt log:** every wrong password with its time. 5 wrong attempts means a one-minute lockout.
- **5 neon colors** on an AMOLED black background.
- **Standalone rescue tool `SafeRescue.exe`:** removes the lock without a password if you lose everything.
- Everything lives next to the exe in a `SafeData` folder. No registry entries and no hidden system folders.

---

## What is new in 2027.1

- **The password bugs are gone.** The lock/unlock dialog, changing the password and the tray exit used to accept the password and do nothing; the submit now runs after the dialog is drawn, and a password change is written to disk immediately.
- **Key file.** Settings → ملف المفتاح: make one with your main password, keep it somewhere safe, and drop it on the window whenever you need in. After it opens everything you can set a new main password on the spot.
- **Custom passwords per folder.** Locking a folder now asks whether to use the main password or a custom one, and every password (folders and groups) can be listed with the main password.
- **Groups have a password** of their own, set or removed from the 🔑 on the group chip.
- **Explorer right-click entry**, "فتح بـ Safe", on by default in settings.
- **Bigger, clearer statistics** with a donut and a 7-day chart.
- **Smoother interface:** a slower animation curve, one "⋯" menu per folder instead of a row of small buttons, and the window remembers its size.

---

## Getting started

1. Download `Safe-2027.1.0.0.zip` and extract it anywhere.
2. Run `Safe.exe`. The first time it asks for a **main password**, then shows a **recovery code**. Keep that code somewhere off this PC: it is the only way to get your password back if you forget it.
3. The icon appears next to the clock. Right-click it: **Open / Lock all / Exit**. Exit asks for the password.
4. Want it to start with Windows? Turn on "Start with Windows" in the settings.

Locking a folder you do not own needs administrator rights. Windows will show a UAC prompt: accept it.

---

## Screenshots

### Main screen

| | |
|---|---|
| ![Main screen](screenshots/main.png) | ![Violet theme](screenshots/main-violet.png) |
| *Folders, the state of each one, and lock all* | *The same screen in another of the five colors* |

### Settings and tools

| | |
|---|---|
| ![Settings](screenshots/settings.png) | ![Statistics](screenshots/stats.png) |
| *Settings: auto-lock, color, quick word, key file, backup* | *Statistics: folders, a donut and a 7-day chart of attempts, data size, uptime* |
| ![Health check](screenshots/health.png) | ![Groups](screenshots/groups.png) |
| *Health check: confirms every folder is really locked* | *A group of folders that lock and unlock at once* |

### Passwords and the key file

| | |
|---|---|
| ![All passwords](screenshots/allpw.png) | ![Folder password](screenshots/lockpw.png) |
| *Every folder and group password, behind the main password* | *Locking asks: main password, or a custom one for this folder* |
| ![Group password](screenshots/grouppw.png) | ![Key file](screenshots/keyfile.png) |
| *One shared password for a group of folders* | *A key file that opens everything and lets you set a new password* |
| ![Open with a key file](screenshots/keyimport.png) | ![Contact](screenshots/contact.png) |
| *Drop the key file on the window and everything opens* | *Contact card* |

### Backup

| | |
|---|---|
| ![Backup](screenshots/backup.png) | ![Restore](screenshots/restore.png) |
| *An encrypted backup in a single file* | *Restore, with a safety copy of the current data* |

### Rescue tool `SafeRescue.exe`

| | | |
|---|---|---|
| ![Step 1](screenshots/rescue-1.png) | ![Step 2](screenshots/rescue-2.png) | ![Step 3](screenshots/rescue-3.png) |
| *1. Choose what to open* | *2. Next step* | *3. Confirm* |

---

## How it protects

- Locking works at the Windows permission level (NTFS ACL): a **deny** entry for `Everyone` is added to the folder itself, so no user and no program can enter, read or modify it.
- The first time you lock a folder, the app saves a copy of its original permissions in `SafeData/acls` and restores them exactly as they were when you unlock.
- The folder stays locked even if the app is closed, the PC restarts, or someone kills the process from Task Manager.
- Hiding uses the Windows hidden + system attributes on the folder itself.

---

## Limits (please read)

- **This is access blocking, not encryption.** The folder contents are not encrypted: someone who removes the drive and attaches it to another system (Linux, for example) or boots another Windows may be able to reach the files.
- The PC owner or any Administrator account can take ownership of the folder (`takeown`) and get back in. Safe blocks normal access and programs; it does not stop a determined administrator.
- It is not protection against malware running with administrator rights on the same PC.
- Windows 10 and 11, 64-bit. Anything else is not supported.
- Locking folders you do not own (system folders, for example) needs administrator rights, and Windows may refuse some paths.

---

## Status and testing

- The code is covered by 47 automated tests (`cargo test`), and the interface was reviewed screen by screen (main, settings, statistics, health check, groups, backup, rescue tool).
- The locking paths themselves (ACL + UAC prompt) need an Administrator account on a real Windows machine, and some environments have not been tried yet: domain-joined PCs, PCs running backup or antivirus software that manages permissions, and Windows Server.
- If something does not work on your machine, open an Issue with your Windows version and the error message.

---

## Security

- Passwords are stored as PBKDF2-SHA256 with a salt, never as plain text.
- The password vault is encrypted with AES-GCM, and its key is also wrapped with the recovery code, which is why the code can bring your passwords back.
- 5 wrong attempts mean a one-minute lockout, doubling if it repeats.
- Every failed attempt is written to `SafeData/log.txt`, and opening the log from the app asks for the password.
- No network access at all. The app does not send or receive anything.

---

## Building from source

```bash
cargo build --release
```

- On Windows: regular MSVC, or `--target x86_64-pc-windows-gnu` if you use mingw.
- `build.rs` puts the version number in the exe's properties through `windres`. If it is not available, the build still completes without version info.
- Icons and fonts are in `assets/` (Tajawal, Noto Kufi Arabic, Amiri, all SIL OFL; details in `assets/README.md`).

---

![Safe](docs/banner-bottom.webp)

## License

MIT. See [LICENSE](LICENSE).

Made by **Ahmed Roza** · @ahmed_roza_
