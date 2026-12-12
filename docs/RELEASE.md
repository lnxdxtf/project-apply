# Release and auto-update

Project Apply uses GitHub Releases for updates. The app checks
`https://github.com/lnxdxtf/project-apply/releases/latest/download/latest.json`
from Settings or automatically after boot.

## Update signing keys

The updater signs artifacts with a minisign key pair. The public key is in
`src-tauri/tauri.conf.json`. The private key must never be committed.

A local key pair was generated at:

- `C:\Users\gabri\.tauri\project-apply-updater.key` (private)
- `C:\Users\gabri\.tauri\project-apply-updater.key.pub` (public)
- `C:\Users\gabri\.tauri\project-apply-updater.password` (password)

Add these GitHub Actions secrets in **Settings → Secrets and variables → Actions**:

| Secret | Value |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | contents of `project-apply-updater.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | contents of `project-apply-updater.password` |

If the private key or password is lost, existing installs cannot verify future
updates. Back them up outside the repository.

## Code signing (optional)

The app currently ships an **unsigned** Windows installer, so SmartScreen shows a
warning. When a Windows OV/EV certificate is available, add:

| Secret | Value |
| --- | --- |
| `WINDOWS_CERTIFICATE` | base64-encoded PFX |
| `WINDOWS_CERTIFICATE_PASSWORD` | PFX password |

The release workflow imports the PFX and patches the bundle with the certificate
thumbprint before building. Without these secrets, the workflow still builds an
unsigned release.

## Cut a release

1. Bump the version in:
   - `package.json`
   - `src-tauri/Cargo.toml`
   - `src-tauri/tauri.conf.json`
2. Commit the bump.
3. Tag and push:
   ```bash
   git tag v0.1.1
   git push origin v0.1.1
   ```
4. The `release` workflow builds NSIS/MSI, creates updater artifacts and
   `latest.json`, and publishes a GitHub Release.
5. Install the previous version, open **Settings → 07 MAINTENANCE → Updates**,
   click **CHECK FOR UPDATES**, install, and restart.

## Local build vs release build

`bun run app:build` builds a normal installer without updater artifacts, so it
does not need the signing key.

The release workflow uses:

```bash
tauri build --config src-tauri/tauri.release.conf.json
```

That overlay sets `bundle.createUpdaterArtifacts: true` and requires
`TAURI_SIGNING_PRIVATE_KEY` + password.

## Troubleshooting

- **"No update available"**: the latest release must contain `latest.json` and a
  newer version than the installed app.
- **Signature error**: the public key in `tauri.conf.json` must match the private
  key used by the release.
- **SmartScreen warning**: expected for unsigned installers; add the certificate
  secrets to sign.
- **404 on latest.json**: the release must be published (not a draft) and the
  repository must be public.
