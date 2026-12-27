# Monologue

Desktop control app for the **Google Chromecast with Google TV Voice Remote (G9N9N)** built with **Tauri v2**, **React**, and **Rust**.

## Features

- **BLE Voice Forwarding**: Routes G9N9N voice input to **Steam Streaming Microphone** (preferred) or **VB-CABLE**, with optional voice enhancement, gain control, sidetone monitor, and screen-edge glow.
- **Interactive Button Mapping**: Real-photo G9N9N diagram with per-button interception, shortcuts (with step-by-step key append and quick modifier toggles), media/mouse/cursor movement, launch app, URL, and command actions.
- **Long-Press Support**: Configure any button for auto-repeat (`Repeat`) or a separate long-press action (`Action`).
- **IME Hotkey Sync**: Hold or toggle-tap a voice input hotkey simultaneously with the remote's Voice button (supports `oblitum/Interception` hardware-level injection).
- **Internationalization**: Automatic system language detection with manual switching for `简体中文`, `繁體中文`, `English`, and `日本語`.
- **Two-Channel Updates**: Check and install updates from GitHub Releases on either the **Stable** (`latest`) or **Rolling** (`rolling` pre-release) channel.

## CI / Update Channels

- **Rolling Build** (`.github/workflows/rolling.yml`): Runs automatically on every push to `main`. Tests, builds Windows NSIS/MSI installers, and updates the `rolling` pre-release tag.
- **Release Build** (`.github/workflows/release.yml`): Triggered manually via `workflow_dispatch` with a semver version (e.g. `0.2.0`). Bumps manifests, pushes the version tag, and publishes an official GitHub Release marked as `latest`.

## Development

```bash
npm install
npm run tauri dev
```

### Build

```bash
npm run tauri build
```
