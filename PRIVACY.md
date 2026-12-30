# Privacy

geosetter-rs has no accounts, no advertising and no usage statistics, and it does not look for updates. The project receives no data from you. Photos and track files are read and changed on your computer only and are never uploaded.

The desktop app does need the internet for the map and the place search. This page lists every connection. The command line tool makes none.

## Map background

The app loads the map from the internet as soon as it starts, and again whenever you move or zoom the map or choose another map style.

- The provider sees which part of the map you look at, your internet address, and the technical details that a web browser sends.
- When you open a folder, or the app opens the last one again at the start, the map moves to your photos. **The provider can therefore tell roughly where the photos were taken.** File names, pictures and exact coordinates are not sent.
- Without a connection, the app still shows and saves photo positions, only without a background.

| Map style | Provider |
| --- | --- |
| Streets (default), Streets bright, Light, Dark | [OpenFreeMap](https://openfreemap.org) ([privacy policy](https://openfreemap.org/privacy/)) |
| Topographic | [OpenTopoMap](https://opentopomap.org) |
| Satellite | [EOxCloudless](https://cloudless.eox.at) by EOX IT Services GmbH |
| Own map | The address you entered |

## Place search

When you search for a place or an address, the text you typed and the name and version of the app go to Nominatim, a service of the OpenStreetMap Foundation ([privacy policy](https://osmfoundation.org/wiki/Privacy_Policy)), or to the search service you entered. It also sees your internet address. This happens only when you choose **Search** or press Enter. Coordinates are worked out on your computer and not sent.

## Place names

When you add place names to photos, the app looks them up in a list that is part of the app. Nothing is sent.

## Links in the About window

A link there opens the web page in your browser, only when you click it. The app itself sends nothing.

## Microsoft WebView2 on Windows

The app shows its window with Microsoft Edge WebView2, a part of Windows. If it is missing, the installer downloads it from Microsoft. WebView2 can send diagnostic data to Microsoft; what it collects, and the Windows setting for optional data, are described in [Data and privacy in WebView2](https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy). The app does not use its SmartScreen check, which would send addresses to Microsoft.

## What stays on your computer

Favorites, the path of the last folder, the filter, the size and place of the windows, the layout, the language, the map style, the search service you entered, and the columns and time zone you chose for CSV track files are stored in the app's data folder, unencrypted. An own map address can contain a key.
