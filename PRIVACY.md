# Privacy Notice

Wallpapers is a local-first desktop application with **no accounts, no telemetry, no analytics, no advertising, and no third-party tracking SDKs**.

## What Data Stays Local

All application state lives locally in your user profile directory:
- **Linux:** `$XDG_DATA_HOME/BingWallpapers` (default `~/.local/share/BingWallpapers`)
- **Windows:** `%LOCALAPPDATA%\BingWallpapers`

Stored files contain only your preferences, optional schedule configuration, favorites/exclusions, downloaded wallpaper ledger (paths, dates, sizes, SHA-256 hashes), rotation cursor, small date-to-ID caches for collection picks (up to 400 dates per channel), staged desktop copies, and local error logs (`last-error.txt`, `schedule-error.txt`).

Wallpapers never uploads your downloaded images, local folders, favorites, profile files, or logs to any server.

## External Services Contacted

Network requests occur only when you browse/download photos, when you explicitly enable Daily downloads, or when you check for app updates. Standard HTTP metadata (your IP address, `Wallpapers/<version>` User-Agent, requested dates, region code, or public search terms) is sent directly to the selected providers:

| Service | Hostnames | Purpose |
| --- | --- | --- |
| Bing | `www.bing.com` | Live regional daily wallpaper feeds and image downloads |
| Bing Wallpaper Archive | `bing.npanuhin.me` | Historical Bing metadata indexes (dates older than 8 days) |
| NASA APOD & Earth Observatory | `science.nasa.gov`, `apod.nasa.gov`, `assets.science.nasa.gov` | Official NASA daily astronomy and Earth imagery |
| Wikimedia Commons & Wikipedia | `en.wikipedia.org`, `commons.wikimedia.org`, `upload.wikimedia.org`, `thumb.wikimedia.org` | Picture of the Day feeds, license verification, and images |
| AAPOD2 | `www.aapod2.com`, `images.squarespace-cdn.com`, `static1.squarespace.com` | Amateur Astronomy Picture of the Day feed and images |
| Openverse | `api.openverse.org` | Public-domain / CC0 Wikimedia image index queries |
| iNaturalist | `api.inaturalist.org`, `inaturalist-open-data.s3.amazonaws.com` | CC0 research-grade wildlife observations and photos |
| Library of Congress | `tile.loc.gov` | IIIF delivery of Carol M. Highsmith Free to Use images |
| The Metropolitan Museum of Art | `collectionapi.metmuseum.org`, `images.metmuseum.org` | Public-domain open-access artwork records and images |
| Cleveland Museum of Art | `openaccess-api.clevelandart.org`, `openaccess-cdn.clevelandart.org` | CC0 open-access artwork records and images |
| Open Art Archive | `openartarchive.com` | Daily artwork selection (resolved to Wikimedia Commons) |
| GitHub Releases | `api.github.com`, `github.com` (+ GitHub asset CDN redirects) | Explicit or opt-in update checks and package downloads |

Clicking **Source & credits** opens the provider's HTTPS attribution page in your default web browser.

## Proxy settings

Wallpapers reads proxy settings from the process environment. A configured HTTP CONNECT proxy sees the destination host and port. Proxy credentials are supplied to that proxy. Wallpapers does not store them in preferences or schedule arguments. See [connection settings](docs/troubleshooting.md#connections-and-image-sizes).
