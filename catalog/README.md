# LauncheR Plugins

Optional integrations for Windows. Each plugin describes which tabs its application accepts. Downloads contain no plugin code or background service.

## Install

1. Download and extract [LauncheR 0.2.0](https://github.com/chillyfrog123/LauncheR-Plugins/releases/tag/LauncheR-0.2.0). Exit older copies from the tray, then launch LauncheR.exe.
2. Install or open [TaskE 0.6.3](https://github.com/chillyfrog123/LauncheR-Plugins/releases/tag/TaskE-0.6.3). Close any older TaskE window first.
3. For private testing, extract the signed catalog ZIP from the [TaskE plugin release](https://github.com/chillyfrog123/LauncheR-Plugins/releases/tag/TaskE-v1.0.0). In LauncheR, open **@options → Plugins → Open file** and choose **catalog.json**. Keep the JSON files together.
4. Choose **Install**, or **Locate app** to select a portable TaskE.exe, then **Save**.
5. Search for **resources**, **processes**, **services**, **autostart**, **power**, **internet**, or **settings**. Type **@taske** for all seven.

While the repo is private, downloads require an account with read access. LauncheR uses anonymous HTTPS for its online store. It never needs a GitHub access token. Once the catalog is public, opening Plugins will fetch it automatically. Install and Update download only the selected manifest. The app checks installed store plugins every six hours. Changes require Save.

Click Enabled to disable an integration. Remove forgets its registration and leaves the application installed.

## Submit a plugin

Open a pull request with your proposed manifest and source.json entry. Follow [CONTRIBUTING.md](CONTRIBUTING.md). Maintainers review changes and sign the catalog locally.
