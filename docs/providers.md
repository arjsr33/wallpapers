# Photo Providers & Licensing Guide

Wallpapers integrates 12 photo providers exposed as 14 selectable channels. Every provider is contacted directly over HTTPS without requiring user API keys.

## Distinction: Official Daily Picks vs. Date-Based Collection Picks

- **Provider daily pick:** The publisher officially selected that specific image for that calendar date.
- **Wallpapers date pick:** Wallpapers deterministically selects an open-access / public-domain / CC0 work from the provider's collection using the calendar date and remembers the ID locally (up to 400 dates per channel) so historical dates remain stable.

## Supported Providers Matrix

| Channel | Selection Type | Category | Source / API | Historical Support | Max Resolution | Rights / Attribution |
| --- | --- | --- | --- | --- | --- | --- |
| **Bing** (`bing`) | Provider daily pick | Daily feeds | `www.bing.com/HPImageArchive.aspx` + `bing.npanuhin.me` (>8d) | Live: 8 days (15 regions); Archive: years (13 regions) | 4K UHD + 18 named crops | Microsoft/Bing photographer credits; personal wallpaper use |
| **NASA APOD** (`nasa`) | Provider daily pick | Daily feeds | `science.nasa.gov/feed/apod-basic/` + `apod.nasa.gov` | Recent 30d via RSS; older dates via dated HTML | Native original (often 2K–4K+) | Individual APOD photographer credits (varies by work) |
| **Wikimedia Commons POTD** (`wikimedia`) | Provider daily pick | Daily feeds | `en.wikipedia.org/api/rest_v1/feed/featured/` | Multi-year archive | Native original (often 4K+) | Free licenses (CC BY, CC BY-SA, CC0, PD); credit & license preserved |
| **AAPOD2** (`aapod`) | Provider daily pick | Daily feeds | `www.aapod2.com/blog?format=json` | Dated blog offset pagination | Native original | Credited amateur astrophotographers; personal use |
| **NASA Earth Observatory** (`earth`) | Provider daily pick | Daily feeds | `science.nasa.gov/feed/earth-observatory/image-of-the-day` | Rolling recent RSS feed (~10–20 items) | Native `_lrg` original | NASA Earth Observatory (generally public domain; check source page) |
| **English Wikipedia POTD** (`wikipedia`) | Provider daily pick | Daily feeds | `en.wikipedia.org/w/api.php` (`Template:POTD/YYYY-MM-DD`) + Commons API | Multi-year archive | Native Commons original | Verified CC0 / PD / CC BY / CC BY-SA on Commons |
| **Open Art Archive** (`openart`) | Provider daily pick | Art | `openartarchive.com/werk-des-tages/` + Commons API | Published archive dates (404 treated cleanly as empty) | Native Commons original | Verified CC0 / Public Domain on Commons |
| **Openverse — Nature** (`ovnature`) | Wallpapers date pick | Nature | `api.openverse.org/v1/images/` + Commons API | Deterministic + 400-date local ID cache | Verified >= 3840 × 2160 | CC0 / Public Domain Mark verified on Commons |
| **Openverse — Wildlife** (`ovwildlife`) | Wallpapers date pick | Wildlife | `api.openverse.org/v1/images/` + Commons API | Deterministic + 400-date local ID cache | Verified >= 3840 × 2160 | CC0 / Public Domain Mark verified on Commons |
| **Openverse — Cities** (`ovcities`) | Wallpapers date pick | Cities | `api.openverse.org/v1/images/` + Commons API | Deterministic + 400-date local ID cache | Verified >= 3840 × 2160 | CC0 / Public Domain Mark verified on Commons |
| **iNaturalist** (`inaturalist`) | Wallpapers date pick | Wildlife | `api.inaturalist.org/v2/observations` (`locale=en`) | Preceding completed month + 400-date cache | Native original (>= 1280 × 720) | Strictly individual photo `cc0` license |
| **Library of Congress** (`loc`) | Wallpapers date pick | Cities | `tile.loc.gov` IIIF (`highsm` Carol M. Highsmith) | 28 curated Free to Use works (deterministic rotation) | Native IIIF full original (often 4K–6K+) | Free to Use and Reuse (no known copyright restrictions) |
| **The Met** (`met`) | Wallpapers date pick | Art | `collectionapi.metmuseum.org/public/collection/v1/objects` | ~2,651 European Paintings + 40-work reserve + 400-date cache | Native `primaryImage` | Verified `isPublicDomain == true` (CC0) |
| **Cleveland Museum of Art** (`cleveland`) | Wallpapers date pick | Art | `openaccess-api.clevelandart.org/api/artworks/` | ~3,900+ CC0 paintings + 50-work reserve + 400-date cache | Native `print` original | Verified `share_license_status == "CC0"` |

> Made using the Openverse API. Openverse does not endorse or certify Wallpapers.

## Evaluated Providers Not Integrated (and Why)

| Provider | Status | Reason |
| --- | --- | --- |
| **Unsplash** | Excluded | Standard API guidelines prohibit dedicated wallpaper apps and automated wallpaper experiences without direct written authorization. |
| **Pexels** | Excluded | Official API policy explicitly excludes wallpaper and image-gallery applications under standard API access. |
| **Art Institute of Chicago** | Deferred | Live requests to `api.artic.edu` returned HTTP `403 Forbidden` (WAF/bot challenge blocking non-browser clients). |
| **Library of Congress Search JSON** | Deferred | `www.loc.gov/collections/.../?fo=json` returned HTTP `403 Forbidden`; `tile.loc.gov` IIIF delivery remains reliable and is used directly. |
| **Geograph Britain & Ireland** | Deferred | Site terms restrict automated access without explicit API approval. |
| **Canadian Wildlife Federation** | Deferred | Daily web page serves 900 × 675 previews and lacks documented automated download permissions. |
