# Contributing

Submit a small JSON file named after your application, such as TaskE.json. Include its name, stable tab IDs, display labels and search aliases. Use alphanumeric names with optional hyphens. Each app must expose a Windows file version. Its main instance must listen for auto-reset events of the form `Local\LauncheR.AppName.tab-id` and activate the requested tab. Events carry no arguments.

Add the app name, version, minimum versions, icon, short description and application release tag to source.json. Bump the plugin version when changing its manifest. Document how to exercise each tab and confirm that the app handles both a cold start and an existing instance. Include a link to the companion application's source for review.

Keep executable files, command lines, scripts, credentials and private keys out of submissions. The maintainer increments the catalog revision, signs reviewed changes and verifies the result with `node verify.mjs` before release. Each version has its own release tag, such as TaskE-v1.0.0. Published asset names and bytes must remain unchanged.
