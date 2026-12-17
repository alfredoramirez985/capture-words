# Capture Words

A desktop app for capturing and translating phrases while you read or study in another language. Think of it as a translation history, but organized by what you're reading and saved on your own computer.

<!-- Screenshots: add images to docs/ and reference them here, e.g. ![Capture screen](docs/capture.png) -->

## Features

- **Sessions.** Group phrases by book, course or class instead of one long history.
- **Hands-free capture.** Stop typing for a few seconds and the phrase is saved on its own, or press Enter to save it right away. The delay is configurable.
- **AI translation.** Translate with Claude (Claude Haiku 5.5) or Gemini (Gemini 2.5 Flash), using your own API key.
- **Context for better translations.** Optionally add the sentence a phrase comes from (up to 500 characters), and the AI uses it to pick the right meaning. The context is shown with the phrase when you review.
- **Review after reading.** Finish a session to re-read your phrases in an order you can rearrange, practice them as flip cards, and generate an AI study guide with ways to use each phrase and topics to study.
- **Spaced repetition.** Phrases come back on the day you are about to forget them (SM-2, the classic Anki scheduler). Grade each card Again, Hard, Good or Easy, from the session's "Spaced review" tab or from "Review now" on the home screen, which gathers what is due in every session.
- **Favorites.** Star the sessions you come back to so they stay at the top.
- **Your data stays local.** Phrases and translations are stored in a SQLite database on your machine.
- **API keys in the system keyring.** Keys are kept in GNOME Keyring / KWallet, macOS Keychain or Windows Credential Manager. If no keyring is available they fall back to the local database, and Settings tells you so.

Supported languages: Spanish, English, French, Italian and Portuguese.

## Getting started

### Requirements

- [Node.js](https://nodejs.org/) 22
- [Rust](https://rustup.rs/) (stable)
- The [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system. On Debian/Ubuntu:

  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libdbus-1-dev
  ```

### Run it

```bash
npm install
make run      # same as: npm run tauri dev
```

To build a release bundle: `make build`.

### Add an API key

Open **Settings**, choose a provider and paste its key:

- **Claude:** create a key in the [Claude Console](https://console.anthropic.com/) (it starts with `sk-ant-api`). A claude.ai subscription can't be used here.
- **Gemini:** create a key in [Google AI Studio](https://aistudio.google.com/apikey).

Translation requests are billed to your own account. With Claude Haiku 5.5, a short phrase costs a small fraction of a cent.

## How it works

```
SvelteKit UI  ──invoke──▶  Rust commands (Tauri)  ──▶  SQLite (sqlx, migrations)
                                    │
                                    ├──▶  Claude Messages API / Gemini API
                                    └──▶  OS keyring (API keys)
```

- **Frontend:** SvelteKit with Svelte 5 runes, built as a static site (`src/`).
- **Backend:** Rust (`src-tauri/src/`):
  - `lib.rs`: Tauri commands and the translation providers.
  - `repository.rs`: database queries.
  - `secrets.rs`: settings and API key storage.
  - `spaced.rs`: the spaced repetition scheduler (SM-2), as pure functions.
- **Database:** migrations in `src-tauri/migrations/` run automatically at startup.
- **Translation:** runs in the background after a phrase is saved. The UI is notified through a `translations-ready` event, whether the translation succeeds or fails.

## Tests

```bash
npm test             # frontend (Vitest)
npm run test:rust    # backend (cargo test)
```

The Rust tests run against an in-memory SQLite database with all migrations applied, and check the Claude and Gemini response handling without network calls. One test talks to the real system keyring and is skipped by default:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features -- --ignored
```

GitHub Actions runs the type check and both test suites on every push and pull request to `main` and `develop`.

## Copyright and fair use

Capture Words is meant for personal study. It keeps **brief excerpts** of what you read: a phrase and, if you want, the sentence around it. That is why the context is limited to 500 characters (a sentence or two), and why everything stays in a local database on your machine; the app has no sharing or syncing.

Please respect the copyright of what you read: use the app for short quotes for your own study, not to copy or share whole passages of a book. Phrases and contexts are sent to the AI provider you choose (Claude or Gemini) to be translated, under that provider's terms.

## Contributing

The project follows git flow: create `feature/*` branches from `develop` and open pull requests back into `develop`.

## License

[Apache License 2.0](LICENSE)
