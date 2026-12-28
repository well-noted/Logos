# Open data with your own key

Some free data sources ask for an account and a key. Logos can keep those keys for you and use them to fetch elevation and rain into a model, while you author it. This page says what is kept, what is sent, and what happens when something goes wrong.

Nothing here runs while a model runs. A model reads the files in its own `data/` folder by relative path, so it still opens in NetLogo 7.0.4 and gives the same numbers for the same seed.

## Where the keys are

**Settings, Open data** lists each source that needs a key: what it gives, where to get a key on the provider's own site, and the provider's terms. For each source you can:

- **Add key** (or **Change**): paste the key. It goes to the operating system's credential store (Windows Credential Manager, the macOS keychain, or the secret service on Linux). Where there is no such store, Logos uses its passphrase-protected file, and asks you to unlock it in a project's Secrets document first.
- **Test**: asks the provider whether it accepts the key, with the smallest request that needs one. Nothing is downloaded.
- **Remove**: deletes the saved key.

Logos never shows a saved key, or any part of it, not even masked. It is never written to a model, a log, a run record, an error message, or a web address. A key that comes from the environment Logos was started in (for example `CDSAPI_KEY`) counts as saved and is marked so; remove it where you set it.

The sources, with the name each key is kept under:

| Source | Key name | Gives | Get live | Test |
| :--- | :--- | :--- | :--- | :--- |
| Copernicus Climate Data Store (ERA5) | `CDSAPI_KEY` | monthly rain from 1940 | yes | yes |
| OpenTopography | `OPENTOPOGRAPHY_API_KEY` | Copernicus 30 m elevation | not enabled (see below) | no |
| NASA Earthdata | `EARTHDATA_TOKEN` | coming soon | no | no |
| NOAA NCEI Climate Data Online | `NCEI_CDO_TOKEN` | coming soon | no | yes |

You accept each provider's terms on the provider's own page. Logos links to that page and never clicks accept for you. The Copernicus service also needs you to accept the dataset's licence on its page once; if you have not, Get live says the service refused the request and why.

## Get live

On a model's **Data** panel, below the rain sources, **Get live, with your own key** lists the sources whose key you can use now.

1. The first time Logos is about to connect to a source it asks once, naming the host and what it will send (the place's center point and the years for rain, the area's corners for elevation, and your key). Your answer is kept in Settings, not in the model. **Settings, Open data, Forget them all** makes Logos ask again.
2. Progress is in words: sending the request, waiting in the provider's queue (the Copernicus queue is free and shared, and can take several minutes), downloading, making the model's grid or series.
3. When it finishes, the files are in the model's folder, as plain files with a dictionary and a credit line:
   - **Rain** (ERA5): `data/series/rain-monthly.csv` and its `.dictionary.toml`, registered as the model's `rain` layer like the other rain sources. It replaces the rain series the model already has. ERA5 is a weather model on a 0.25 degree grid, so the place gets the one grid point nearest its center; the dictionary says so.
   - **Elevation**: `data/elevation.asc`, its dictionary and the `relief` layer, the same files the free Copernicus tiles make.
   - The credit goes to `data/ATTRIBUTION.md`. The dictionary holds the source, the exact request (never the key), the date retrieved, the SHA-256 of the download, the license, and the units.

**If it fails or you are offline**, nothing is changed. The message says what happened (the key was refused, the provider is busy, the computer cannot reach the host, the provider made no file) and what the model keeps: the elevation or rain it already had. **Stop** ends a fetch; nothing is written. The free sources (the rain list above, and **Get this area** for elevation) need no key and stay available.

## About OpenTopography

OpenTopography takes its key only as part of the web address of a request. Logos's rule is that a key never goes in an address (addresses end up in logs, histories and error messages), so for now the OpenTopography key can be saved but Get live and Test for it say they are not available, and nothing is sent. Copernicus 30 m elevation is also free without a key through **Get this area**.

## Checking a key by hand

The Copernicus and NOAA tests and the ERA5 download follow the providers' documented web interfaces. Their first run with a real key is the check that the documented addresses and file formats are what the services answer today; if one is not, the message says what the service said, with no key in it.
