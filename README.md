# Vana Crystal World

**[Read the step-by-step Mac setup guide →](https://bredfrown.github.io/Vana-Crystal-Server/)**

Play on a local [Project Crystal](https://github.com/Project-Crystal-Server) server from an Apple Silicon Mac. This unofficial launcher adds Crystal sign-in, character selection and world entry to [Vana Client](https://github.com/lenonk/vana-client). The client runs natively on Metal. No PCSX2 or Wine is needed.

**Experimental.** Live testing on an M5 Max reached Qufim Island with an existing linked character, rendered the player and terrain, and completed server-confirmed logout. Combat, zoning, long sessions and returning to a physical PS2 still need testing. A live test can save changes even if you stand still. Use a disposable character or verify a restorable server backup first.

## Requirements

- Apple Silicon Mac, macOS 13 or later, recent Xcode or Apple Command Line Tools with Swift, Git and Python 3. Run `xcode-select --install` if needed.
- [Rust via rustup](https://rustup.rs/) with Cargo. The tested compiler was Rust 1.101.0.
- A complete, up-to-date FFXI **PC** installation from the official installer, including expansions. The build includes no game data. PS2 files alone are insufficient.
- Your own running Project Crystal services on this Mac and an existing Crystal PlayOnline account with a linked character. This repository does not install the server or create accounts.

## Build

Run these commands in Terminal. The first build downloads the pinned Vana source and Cargo dependencies and can take several minutes.

```sh
git clone https://github.com/bredfrown/Vana-Crystal-Server.git
cd Vana-Crystal-Server
bash build.sh
```

The script builds Vana [1.0.17](https://github.com/lenonk/vana-client/tree/ab8de010c8f0f95a57ec4c6fc1f2f133661909a7) with its locked dependencies. The locally signed app appears in `dist/`. No Apple developer account is required.

## Set up game files

Choose **one** method from the repository directory.

- **Existing Vana installation** — run `bash setup.sh "/path/to/FINAL FANTASY XI"`. Use the folder containing VTABLE.DAT and Vana's completed patch data. You can drag that folder into Terminal after typing `bash setup.sh `.
- **Fresh installation** — run `bash setup.sh install`. Use Vana's installation window to install the official PC files. Let patching finish and close the ordinary login screen without signing in there.

The separate config lives in `~/Library/Application Support/Vana Crystal World/config.json`. If you need a different game folder, quit the app and move that config aside before rerunning setup. Keep your game data and backups outside the repository.

## Check rendering first

```sh
bash setup.sh preview
```

A synthetic character should appear in Qufim Island. The window closes after capturing `dist/preview.png`. This uses a temporary local UDP peer and never signs in. A “Downloading data” banner can remain visible in the preview.

## Connect to Crystal

1. Start the local server. Sign out on PS2 and other devices. Concurrent sign-ins can disconnect a session.
2. Run `open "dist/Vana Crystal World.app"`. Enter your **local Crystal** ID and password and click **View characters**. Never use Square Enix credentials.
3. Check the character, world and zone. If a row is disabled, resolve the profile or data mismatch before proceeding. Do not recreate the character.
4. Select the character, re-enter the password and choose **Test entry**. This logs in for real. Stay still and keep both windows open. After the player model initializes, Vana waits six seconds before requesting normal logout outside events. Wait for confirmation. If interrupted, confirm the character is offline on the server before retrying.
5. **Play** becomes available after a successful test. Use `/logout` and wait for the server to finish before switching devices. The test repeats after reopening the launcher.

For larger classic menus, choose **Config → Settings → Screen → Menu Size** and select a smaller resolution.

## Compatibility and support

The launcher uses loopback TCP 51240 (chat), 51220 (profile), 54001 (lobby), 54002 (search) and UDP 54230 (map). Remote deployments and custom ports are outside this build. Starting zones are limited to IDs 1–255. Entry checks game data, expansion tables, a PC version stamp of at least 30260904_1 and a unique linked character. The tested PC version was 30261204_0.

The launcher passes credentials to the helper over a pipe and clears its password field. The server can still record login and session activity. Never attach credentials, config files, raw logs, game files or database backups to an issue. Report the macOS and server versions, the step that failed and a redacted error message.

## Development

- [Crystal.swift](Crystal.swift) implements the launcher. [crystal.rs](crystal.rs) handles roster validation, world entry and the synthetic preview. [client.patch](client.patch) connects these to upstream Vana.
- Run `bash build.sh` after edits. The generated checkout is under `.build/vana-client`. Edit the source files in this repository to keep changes across builds.
- For the upstream checks, install rustfmt and Clippy with `rustup component add rustfmt clippy`, then run `(cd .build/vana-client && bash scripts/agent/check.sh)`. Some optional tests require local resources. No account is required for the default suite.

MIT licensed. See [LICENSE](LICENSE) for the upstream copyright notice. Thanks to Lenon Kitchens and the Vana and Project Crystal contributors. This project is independent of Square Enix and both upstream projects.
