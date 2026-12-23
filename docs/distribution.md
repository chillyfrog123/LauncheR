# Maintainer guide

The two application repositories stay private. The distribution repository is chillyfrog123/LauncheR-Plugins. Only the files explicitly listed by tools/Publish-Private.ps1 and its release assets go there. The script refuses to upload to a public repository. No visibility changes are automatic.

## Build and validate

Run PowerShell 7 from a Visual Studio developer shell with the x64 Windows SDK, stable Rust MSVC, Node.js, Git and GitHub CLI. Build TaskE from its 0.6.2 integration branch or a subsequent compatible release. Use the same version numbers in source.json, the release metadata and packaging scripts.

```powershell
cargo test --locked --release
cargo build --locked --release
node catalog/verify.mjs
./tools/Package-Store.ps1 -TaskEExe C:\path\to\TaskE.exe
./tools/Publish-Private.ps1 -VerifyOnly
```

With the repository owner signed into GitHub CLI, run `./tools/Publish-Private.ps1`. It creates or reuses the private repository, commits the catalog, uploads versioned assets and compares each download to its original. It does not replace existing release assets. Reuse an existing ZIP file for retries, since packaging again can change ZIP metadata. Update the version list when publishing new downloads.

## Review a plugin

1. Review the contributor's manifest, aliases, app dependency and minimum versions. Copy approved entries into catalog/source.json and their matching JSON files into catalog. Increment the revision and the plugin version for changes.
2. Run `./tools/Sign-Catalog.ps1` on the original Windows account and machine. The signing key in .signing/catalog.dpapi is protected by Windows DPAPI. Keep that folder private and backed up with your Windows profile. The public verification key is pinned in the launcher. Loss of the signing key requires a new trust key and launcher release. Never send the key to CI or include it in a release.
3. Run `node catalog/verify.mjs`, rebuild the packages and check the resulting ZIPs. The app verifies the catalog signature, minimum versions, manifest hash and allowed fields. It accepts no commands or paths from plugin manifests.
4. Version each plugin separately. The URL pattern for a manifest is `releases/download/AppName-v1.2.3/AppName.json`. Upload the asset before announcing an updated public catalog. Keep old versions available.

## Private testing

The online endpoint is anonymous. While private, use the signed plugin ZIP as described in the user guide. The store remembers the location of that catalog. No GitHub token is stored in LauncheR. Review all distribution history and release files before changing the distribution repository's visibility in the future.
