# Changelog

All notable changes to Capture Words are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-16

### Added
- **Sessions and capture.** Create reading sessions, capture phrases as you type (saved after a short pause), and browse past sessions. Sessions and phrases are stored in a local SQLite database.
- **AI translation with Gemini or Claude.** Each phrase is translated automatically. Choose the provider in Settings or directly on the capture screen with the new "With:" selector.
- **Session review.** "Finish Session" opens a review screen:
  - Reading: re-read your phrases in an order you can rearrange by dragging.
  - Cards: flip cards with the phrase on the front and the translation on the back, in order or shuffled.
  - Study guide: on demand, the AI suggests ways to use each phrase and topics to study, in the language you choose. The guide is saved with the session.
- **Continue With the Last Session** button on the home screen.
- **Favorite sessions**, kept at the top of the list.
- **Translation errors are shown** next to the phrase, with a Retry button. Translations interrupted by closing the app are marked so they can be retried.
- **Settings are saved** between runs: capture delay, provider, and the last session.
- **API keys are stored in the system keyring** (GNOME Keyring, KWallet, macOS Keychain or Windows Credential Manager), with a fallback to the app database when no keyring is available.
- **"Open Logs Folder"** in Settings, to find the log file quickly.
- Purple visual style.
- Unit tests for the backend (Rust) and the frontend (Vitest), run on every push and pull request with GitHub Actions.

### Fixed
- A phrase could be saved twice, or the text you were typing could be cleared, when a save finished while you kept writing.
- Sessions now move to the top of "recent" when you capture into them, not only when created.
- Tauri JavaScript packages now match the Rust crate versions, avoiding version-mismatch errors at build time.

## [0.1.0]

- First version from the Tauri + SvelteKit template.

[0.2.0]: https://github.com/alfredoramirez985/capture-words/releases/tag/v0.2.0
