<div align="center">
  <img src="ui/assets/icon.svg" alt="" width="88" height="88" />
  <h1>Web Uploader for Cloudflare</h1>
  <p>Publish and monitor your Cloudflare Workers and Pages sites from one Windows panel.</p>
  <p>
    <a href="https://github.com/Nitoeus/WebUploaderForCloudflare/releases/latest"><strong>Download</strong></a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="LICENSE">GPL-3.0</a>
  </p>
  <p><strong>English</strong> · <a href="README.tr.md">Türkçe</a></p>
  <img src="docs/images/en.png" alt="Web Uploader for Cloudflare" width="860" />
</div>

> This is an independent project. It is not affiliated with or endorsed by Cloudflare, Inc.

## Features

- **Publish:** build, upload and check in one click, with a live log and a cancel button.
- **Monitor:** availability, response time and certificate expiry, checked automatically.
- **Unpublished changes:** counts the files changed since the last publish.
- **English and Turkish**, with a light, dark or system theme.

Sites hosted elsewhere can be monitored, but not published.

## Download

Needs Windows 10 or 11 (64-bit) with the WebView2 runtime, which the installer adds if it is missing. Get one of these from the [latest release](https://github.com/Nitoeus/WebUploaderForCloudflare/releases/latest):

| File | |
| --- | --- |
| `Web-Uploader-for-Cloudflare-Setup-*.exe` | Installer, no administrator rights |
| `Web-Uploader-for-Cloudflare-Portable-*.exe` | Portable, nothing to install |

The files are not signed, so Windows SmartScreen may warn you. To check a download, compare it with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\Web-Uploader-for-Cloudflare-Setup-*.exe
```

To publish you also need [Node.js](https://nodejs.org), because uploads use Cloudflare's own `wrangler`. Git is optional; without it, changes are found by file date.

## Getting started

1. Press **Settings** and enter a Cloudflare API token that may edit Workers or Pages.
2. Press **Add site**, enter its address and choose its folder.
3. Press **Build and publish** on the site's card.

## Updates

Web Uploader for Cloudflare looks for a newer version on GitHub at start and once a day, and only tells you about it. Nothing is downloaded until you press **Update**; the installer is then checked against its SHA-256 sum before it runs. The portable version opens the download page instead.

<p align="center"><img src="docs/images/update-en.png" alt="Update panel" width="860" /></p>

## Security and privacy

- The API token is encrypted with Windows DPAPI, so only your Windows account can read it, and it is masked in every log.
- Create a token with only the permissions you need, not the global API key.
- The build command you enter for a site runs on your computer with your rights. Add only folders you trust.
- No tracking. The program connects to Cloudflare, to the sites you add, and to GitHub to look for updates.

## Building

Needs [Rust](https://rustup.rs) with the MSVC build tools and [Inno Setup](https://jrsoftware.org/isdl.php) 6.7 or newer.

```powershell
cargo run --manifest-path src-tauri/Cargo.toml                 # run
cargo test --manifest-path src-tauri/Cargo.toml                # test
cargo test --manifest-path src-tauri/Cargo.toml -- --ignored   # tests that need the internet
./scripts/build-release.ps1                                    # packages in releases/
```

| Folder | Content |
| --- | --- |
| `ui/` | Interface: plain HTML, CSS and JavaScript modules, no build step |
| `ui/locales/` | Translations; a test keeps them complete |
| `src-tauri/src/commands/` | What the interface can call |
| `src-tauri/src/services/` | Cloudflare API, site checks, publishing, storage, updates |

Set `WEB_UPLOADER_DATA_DIR` to use another data folder, for example while testing.

## License

[GNU GPL v3.0](LICENSE) — © 2026 Nitoeus.
