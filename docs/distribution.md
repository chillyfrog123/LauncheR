# Maintainer guide

LauncheR and TaskE have public source repositories. The signed plugin catalog and integration downloads are in chillyfrog123/LauncheR-Plugins. Never publish local build paths, credentials, signing keys, or logs. No visibility changes are automatic.

## Build and validate

Run PowerShell 7 from a Visual Studio developer shell with the x64 Windows SDK, stable Rust MSVC, Node.js, Git and GitHub CLI. For a public standalone LauncheR release:

```powershell
./tools/Build-Public.ps1
```

This runs the release tests with build-path remapping, verifies the signed catalog, checks the executable for the build user's profile path, and creates a versioned ZIP and SHA256SUMS in dist/public. Review the package before uploading to LauncheR Releases. Verify its digest on GitHub before publishing. The ZIP is not Authenticode-signed; the plugin catalog has a separate signature.

The previous Package-Store.ps1 and Publish-Private.ps1 scripts are retained for the historical 0.2.0 private catalog distribution only; do not use them to publish public builds. Never replace an existing release asset silently; choose a new version.


## Review a plugin

1. Review the contributor's manifest, aliases, app dependency and minimum versions. Copy approved entries into catalog/source.json and their matching JSON files into catalog. Increment the revision and the plugin version for changes.
2. Run `./tools/Sign-Catalog.ps1` on the original Windows account and machine. The signing key in .signing/catalog.dpapi is protected by Windows DPAPI. Keep that folder private and backed up with your Windows profile. The public verification key is pinned in the launcher. Loss of the signing key requires a new trust key and launcher release. Never send the key to CI or include it in a release.
3. Run `node catalog/verify.mjs`, rebuild the packages and check the resulting ZIPs. The app verifies the catalog signature, minimum versions, manifest hash and allowed fields. It accepts no commands or paths from plugin manifests.
4. Version each plugin separately. The URL pattern for a manifest is `releases/download/AppName-v1.2.3/AppName.json`. Upload the asset before announcing an updated public catalog. Keep old versions available.

## Offline catalog testing

The public online endpoint is anonymous. For offline import, use the signed plugin ZIP as described in the user guide. The store remembers the location of that catalog. No GitHub token is stored in LauncheR. Review distribution history and release files before publishing.
