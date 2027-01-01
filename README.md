# geosetter-rs

Cross-platform photo geotagging in Rust: a desktop app, a command line tool and a core library.

An independent project, not affiliated with or endorsed by GeoSetter. See [Acknowledgements](#acknowledgements).

## Features

**Place photos on the map** (desktop app)

- Open a folder of JPEG, TIFF or RAW photos (DNG, CR2, CR3, NEF, ARW, ORF, RW2, RAF), or drop it on the window, and see them as upright thumbnails and as dots on the map.
- Set a marker on the map, or take it from another photo, and assign it to all selected photos. Step back and forth through earlier marker positions.
- Drag photos from the list onto the map, or drag a photo on the map to move it.
- Stop reading a large folder at any time, work with the photos read so far, and read the others later.
- Select a range of photos in the list with a click and a Shift-click.
- Save the marker as a named favorite, and use it again in any folder. Favorites stay on your computer.
- Search the map for a place, an address or coordinates, and set the marker there.
- Click a photo on the map to select it and scroll the list to it. Select photos in the list and the map zooms to them.
- List only the photos without a location.
- See details under each photo in the list, such as date taken, city and country, and choose which ones. Icons on the thumbnail show whether a photo has a position, place names and a direction.
- See the last selected photo in a large preview with its metadata, and choose which fields appear.
- Double-click the preview to open the photo in its own window, for example on a second screen, and zoom and pan in full detail.
- Edit capture time, time zone, title, description, keywords, artist, copyright, city, region, country and country code by double-clicking them. A pencil marks these fields; the others are only shown.
- Choose the map style: streets, light, dark, topographic, satellite, or an own style or tile address. The choice is remembered.
- One slim bar holds all buttons and leaves the space to the map. Icons are grouped by marker and photo location, direction and quick zoom, and show their name under the mouse. The menus **Tracks and times** and **View** hold the rest.
- Resize the photo list, the map, the preview and the metadata; hide or move the last two. The layout is remembered.
- Continue where you left off: the app starts with the last folder, filter, map buttons and window size. This is stored on your computer only.

**Match photos to a GPS track** (desktop app and command line)

- Read GPX, KML, GeoJSON and CSV tracks and place photos by their capture time, with positions and altitudes worked out between track points.
- In the desktop app, choose a folder with tracks: the app picks those from the days of the photos and places each photo by the track that covers its capture time. Tracks that overlap are kept apart, and you can leave out any of them.
- Also in the desktop app: load several track files at once, choose the columns of a CSV file that the app does not recognise, choose the camera time zone, and correct a wrong camera clock with a slider or a reference photo.

**Correct the capture times** (desktop app)

- Move the times of many photos by the same amount, convert them to another time zone, or store a missing time zone. A list shows the old and new times first.

**Record where the camera pointed** (desktop app)

- Click what was photographed to store direction, view point and distance. The map shows what each photo covers. You can remove the direction again without touching the position.

**Add place names** (desktop app)

- Work out city, region and country from the position and store them in the selected photos, in English or German. A box shows the names found, and you confirm them or choose another place nearby. When photos get a position, the app offers the names of that place right away in the same box; a switch turns this off for photos that have no place names yet. The names are part of the app, so no position is sent anywhere.

**Remove the location** (desktop app)

- Take position, altitude, direction and, if you like, place names such as city and country out of the selected photos. You can review and undo this before saving. After saving, the app names the files that still hold the location, such as the kept originals.

**Save safely**

- The desktop app lists every change for review before it writes, can undo unsaved changes, asks before you exit or open another folder with unsaved changes, and shows progress and a busy mouse cursor while it reads or saves. The command line tool only previews unless told to write.
- JPEG and TIFF are changed through a checked copy, and the first original is kept. Saving waits briefly if another program has the photo open. RAW files are never written; their data goes to an XMP sidecar. See [How files are written](#how-files-are-written).

**English and German** (desktop app)

- The app starts in the language of your system, and you can change it in the **View** menu. This covers buttons, messages, the built-in help and the names on the street, light and dark maps. Metadata names and values from ExifTool stay as they are. The command line tool speaks English.

**Built-in help** (desktop app)

- Choose **Help** or press F1 for searchable help that opens at the topic for the current step. It works without a network connection.

**About** (desktop app)

- **About geosetter-rs** at the top of the help shows the version of the app and of ExifTool, the licence, credits, and links to the project page and the issue list.

**Privacy**

- No account and no usage statistics; photos never leave your computer. The map and the place search use the internet: see the [privacy statement](PRIVACY.md).

**Platforms**

- Windows: an installer. Linux: a deb package and an AppImage. All include ExifTool. macOS: build from source.

Not possible yet: exporting tracks or maps.

## Command line

Requires Rust 1.89 or newer and [ExifTool](https://exiftool.org) (12.58 or newer, preferably the current production release).

    cargo test
    cargo run -- --track walk.gpx --offset +02:00 photo.jpg           # preview
    cargo run -- --track walk.gpx --offset +02:00 --write photo.jpg   # write
    cargo run -- --track log.csv --delimiter ";" --time-col Zeit --lat-col Breite --lon-col Laenge photo.jpg

- Track times need `Z` or a UTC offset.
- KML: only timed `gx:Track` data. GeoJSON: `properties.time` (Point) or `properties.coordTimes` (LineString).
- JPEG and TIFF receive the position themselves; other files get an XMP sidecar and are never written.

## Desktop app

Open a folder, click the map to set the red marker, select photos, choose **Assign** and then **Review and save**.

You can also place photos without the marker: drag them from the list and drop them on the map. If you drag one of several selected photos, all of them move. A photo on the map can be dragged to another place; the app asks before it moves.

Choose **Favorites** to save the marker under a name. Clicking a favorite moves the marker and the map there, ready for **Assign**. A favorite keeps the altitude if the marker came from a photo that has one.

Or place photos by their capture time: open the menu **Tracks and times**, choose **Match all to a track** (or select some photos first) and pick GPX, KML, GeoJSON or CSV files, or drop the files on the window. To let the app find the right tracks, choose **Match to a track folder** instead.

- Set the camera time zone if the photos did not store one. It is never guessed.
- If the camera clock was wrong, slide until the photos sit right, or use a reference photo: click where it was taken, or enter the time a clock in it shows.
- Photos outside the track, in long gaps or already placed stay as they are, unless you choose to replace positions.
- CSV files need a header. Common English and German names of columns are recognised; for others, the app shows the first lines and asks which column is which. It also asks for the time zone if the times do not have one. The choice is remembered.
- Only position and altitude are written, and the place names if you accept them. The capture time in the photo is not corrected.

If the camera clock was wrong, select photos (or none for all) and choose **Correct times** in the menu **Tracks and times**:

- Move the times by days, hours, minutes and seconds, or enter the correct time of one photo.
- Convert them from the time zone of the camera to the one where you took the photos. Summer time counts by date, and the new time zone is stored.
- Or store only the time zone and keep the times.
- Every copy of the capture time in the photo changes along. Positions that are already set do not move.

To record where the camera pointed, select placed photos, choose **Set direction** and click what you photographed. Each photo gets its own angle to that point.

- The map shows what each photo covers, and **Selected direction** and **Other directions** show or hide it: pink for the photo selected last, blue for the others. The width follows the focal length, or a 50 mm lens if it is unknown.
- Drag the round view point to correct the direction. Hold Alt to keep the angle and change only the distance.
- If a photo with a view point is moved, its direction follows. A direction without a view point, as phones store it, stays as it is.
- Directions are written relative to true north, with the view point and its distance.
- **Remove direction** takes only the direction, view point and distance out of the selected photos. A direction stored in a RAW file itself stays.

To store place names, select photos with a position, choose **Add place names**, confirm the names or choose others, and then choose **Review and save**.

- City, region, country and the three-letter country code go to XMP, and to IPTC where the photo already has the field. For RAW files they go to the XMP sidecar.
- The app takes the closest place, allowing for the size of larger cities. It does not know borders, so near the edge of a city or country it can suggest the neighbor. Choose another place from the list, or edit the names in **Metadata**.
- A photo with no place within about 30 km gets no names.
- When photos get a position, by hand or from a track, the same box offers the names of that place. **Undo last change** takes back both together. Switch off **Place names too** to set only the position; then the box opens only for photos that already have place names, which you can update or keep.
- The data is from [GeoNames](https://www.geonames.org) and part of the app: places with more than 500 people, and seats of local government.

To take the location out of photos, select them and choose **Remove location**, then **Review and save**. This removes all GPS data and the place names in IPTC and XMP; untick the box in the review to keep the names.

- The kept `_original` files still hold the location. Delete them before you pass on the folder.
- RAW files are never written, so a location that the camera stored in them stays. Only their XMP sidecar is changed.
- Sidecars that other programs put next to a JPEG or TIFF are not changed, but the app checks them and names those with a location.
- Titles, descriptions, keywords and file names are neither changed nor checked.

To select several photos in the list, click the first and Shift-click the last. Ctrl-click (Cmd on a Mac) adds or removes one photo; Ctrl+Shift-click adds a range. On the map, Ctrl-click or Shift-click adds or removes one photo.

The map zooms to the photos you select in the list, as far as they have a location. Switch off **Follow photo** to keep the map where it is.

Choose **Only without location** above the photo list to hide photos that already have a position. Selected photos stay listed.

Choose **Details under the photos** at the top of the list to pick what stands under each photo: file name, date and time taken, city, region, country, position, altitude and direction. The icons on a thumbnail stand for a position (pin), place names (signpost) and a direction (compass). Both include unsaved changes.

At the next start, the app opens the last folder again, with the same filter, map buttons, photo details, layout and window size. If the folder is not available, for example because its drive is not connected, the app starts without photos and says so. Unsaved changes, the selection and the marker are not kept.

The switches **Preview** and **Metadata** in the **View** menu show the last selected photo. Hide them, move them beside or below the map, swap them or drag their edges; **Fields** chooses the metadata. The layout is remembered. RAW and TIFF files show the JPEG that the camera embedded, if there is one.

Double-click a metadata field with a pencil to edit it for the photo shown, or click the pencil. Enter or a click elsewhere keeps the text, Esc drops it. Like a new position, it is written with **Review and save**.

- A photo can hold the same text several times. XMP is always written, and EXIF where it has such a field. IPTC and the fields of Windows are updated if the photo has them; a copy that cannot hold the new text is removed.
- Date, time and time zone have pickers. A place as time zone is stored as its UTC offset on the date of the photo. A new capture time keeps the offset. Copies change along. Matching to a track uses the new time at once.
- For RAW files, the text goes to the XMP sidecar. A text stored in the RAW file itself can be replaced there, but not removed.
- Keyword hierarchies of other programs are not changed.

Double-click the preview to open the photo in its own window. Zoom with the mouse wheel or the buttons, drag to pan, and double-click to switch between the whole photo and its actual size. JPEG and TIFF photos show every detail; RAW files show the largest JPEG embedded in them. The window does not keep the file in use, so saving still works.

To find a spot, type a place, an address or coordinates into the field on the map. Choosing a result moves the map and sets the marker.

- Places and addresses are looked up by [Nominatim](https://nominatim.org) on OpenStreetMap's server, under its [usage policy](https://operations.osmfoundation.org/policies/nominatim/). It receives the text you typed and the name and version of the app, only when you choose **Search**. **Search service** below the field sets another Nominatim server.
- Coordinates, as decimal degrees or as degrees, minutes and seconds, are worked out on your computer and not sent.
- Results are © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors.

**Map style** changes the map background, which needs a network connection. No built-in style needs a key:

| Style | Provider | Terms |
| --- | --- | --- |
| Streets (default), Streets bright, Light, Dark | [OpenFreeMap](https://openfreemap.org) | [Free, also commercially](https://openfreemap.org/tos/) |
| Topographic | [OpenTopoMap](https://opentopomap.org) | CC BY-SA 3.0; the project asks bigger users to get in touch |
| Satellite | [EOxCloudless 2025](https://cloudless.eox.at) | [CC BY-NC-SA 4.0](https://cloudless.eox.at/license-non-commercial), non-commercial use only |

**Own map** takes the `https://` address of a MapLibre style, or of raster tiles with `{z}`, `{x}` and `{y}`. If a provider needs a key, it is part of that address and is stored unencrypted in the app's data on your computer. The window may therefore load data from any `https://` server, but runs only its own scripts.

### Windows installer

It installs for the current user, needs no administrator rights and brings its own ExifTool. Remove it under **Settings > Apps** in Windows.

Download it from the [releases](../../releases). For a test build, open the newest [Windows installer run](../../actions/workflows/installer.yml) and download the artifact (needs a GitHub login). The installer is not code-signed, so Windows warns before it starts: choose **More info**, then **Run anyway**. You can [check the download](#checking-a-download) first.

To build it on Windows:

    cd apps/desktop
    npm ci
    npm run installer

The ExifTool version and the checksums for Windows and Linux are pinned in `apps/desktop/get-exiftool.mjs`. The download site removes old versions after a while; then update all of them.

### Linux packages

Both are for 64-bit PCs (x86-64) and bring their own ExifTool. They are built on Debian 12 and tried on Ubuntu 24.04 and 26.04; older systems are not supported.

- **deb**, for Debian, Ubuntu, Linux Mint and other systems based on them: `sudo apt install ./geosetter-rs-<version>-x86_64-unknown-linux-gnu.deb`. The app is then in the menu. Remove it with `sudo apt remove geosetter-rs`.
- **AppImage**, for other distributions or to try the app without installing it: make the file executable (`chmod +x <file>`) and start it. It is larger, because it contains the parts of the system that the app needs. If it says that FUSE is missing, start it with `--appimage-extract-and-run`.

Neither updates itself. Security fixes for the web view that shows the window come with your system for the deb package, but only with a new release for the AppImage.

Download them from the [releases](../../releases) after 0.5.0, or for a test build from the newest [Linux packages run](../../actions/workflows/linux.yml) (needs a GitHub login).

To build them on Debian or Ubuntu, install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). The packages then need that version of the system or a newer one.

    cd apps/desktop
    npm ci
    npm run linux

### From source

Needs Node 22 or newer, ExifTool on the `PATH` and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

    cd apps/desktop
    npm ci
    npm run tauri dev

The built-in help is `src/help.html`, and `src/help.de.html` in German. The German texts of the app are in `src/de.ts`, by their English ones. `npm run check` fails if a text is not translated, if a button or field is missing from the help, or if the help names one that no longer exists.

The place names are in `src-tauri/places.tsv.gz`. `node get-places.mjs` makes that file from the current data of GeoNames.

Run `npm run build` here once before using `cargo` on the whole workspace.

## How files are written

The original is not opened for writing, with one exception described below:

1. Copy the file within its folder and let ExifTool edit the copy.
2. Check the copy: new values read back, image data unchanged (hash), no other tag lost or altered.
3. Carry over dates, permissions, owner and extended attributes; flush to disk.
4. Keep the first original as `<name>_original`. Later writes never replace it.
5. Stop if another program changed the photo meanwhile; otherwise swap the copy in.

ExifTool keeps running while the app is open, because starting it takes longer than most of its work. It ends together with the app.

Any error or ExifTool warning stops the write and leaves the photo as it was. On Windows, a file that another program has open is tried again for up to 10 seconds before that.

- Creation date: Windows and macOS can give it to the copy. Linux and some network drives cannot. Only there, the app writes the checked content into the original file instead of swapping the copy in. The photo keeps its creation date, and the `_original` file gets a new one.
- If such a save is cut off, for example by a power cut, the photo can be damaged. The complete new photo is then next to it as `<name>_saved`. The app says so when the folder is opened, and does not save that photo again until the `_saved` file is gone.
- Photos that are write-protected or have a second name (hard link), as some backup programs make them, are swapped, so that the other file stays as it is. Some network drives do not tell that a file has a second name. Where the creation date is lost that way, the app says so.
- WebDAV drives connected with Windows itself: Windows uploads a changed file only when it is closed, and does not report a failure. The app therefore asks for the upload and waits for its result. The server decides which dates it keeps.
- Programs such as RaiDrive say that a file is saved before they upload it. The app cannot see whether that works, and a cut-off upload can lose the new changes. RaiDrive keeps the modification date only with its option *Maintain "Date modified"*.
- A few network drives store no creation date and show one that changes with every write. Nothing can keep that, so the app swaps the copy in as usual and names the loss.
- The modification date is kept too, to within 2 seconds. Backup tools that compare only dates and not sizes may miss the change.
- Some network drives refuse to keep dates, the owner, the mark "hidden" or extended attributes. The photo is then saved anyway, and the app names what was lost.
- The save stops, and the photo stays as it was, if the drive cannot keep who may open the file and more people than before could open the new one. It also stops if the photo is write-protected on Windows.
- After a crash or power cut, or if another program kept it open, a `.geosetter-rs-<number>-new-<name>` or `-backup-` file may remain. If the photo is there, delete it.

## Releasing

Every push to `main` and every pull request is checked for formatting, linted and tested on Windows, Ubuntu and macOS. If GitHub has no macOS machine, a pull request can be merged without that test, and its checks show a warning. A release still needs it.

1. Set the version in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and merge to `main`.
2. Tag that commit: `git tag v0.5.0 && git push origin v0.5.0`
3. The release workflow repeats all checks, builds the command line tool for each system, the Windows installer and the Linux packages, and creates a **draft** release with checksums and build provenance.
4. Try the files, then publish the draft on GitHub.

## Checking a download

No file is code-signed, so Windows and macOS cannot name a publisher and show a warning. What you can check instead is that a file was built from this repository by GitHub Actions:

- With the [GitHub command line tool](https://cli.github.com): `gh attestation verify <file> --repo SpamReceiver/geosetter-rs`
- Or compare the file's SHA-256 checksum with `SHA256SUMS` in the release. In PowerShell: `Get-FileHash <file>`. This finds a damaged download, but not a release that was tampered with.

ExifTool in the installer and the Linux packages comes unchanged from its author. Report a file that looks wrong as described in [SECURITY.md](SECURITY.md).

Privacy: the app loads maps and looks up places on the internet, and sends no photos. The [privacy statement](PRIVACY.md) lists every connection.

## Acknowledgements

This project is inspired by [GeoSetter](https://geosetter.de), the Windows freeware for geotagging photos created by Friedemann Schmidt. Its features and workflows are the model for this one. Thank you, Friedemann, for creating GeoSetter and making it freely available.

geosetter-rs is written from scratch and contains no GeoSetter code. GeoSetter is © Friedemann Schmidt.

The place names in the desktop app are from [GeoNames](https://www.geonames.org), under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). They were selected and shortened for this app.

The icons in the desktop app are from [Lucide](https://lucide.dev), under the [ISC and MIT licences](https://github.com/lucide-icons/lucide/blob/main/LICENSE).

## Licence

Apache 2.0. ExifTool is a separate program under its own licence; the Windows installer and the Linux packages include it unchanged, with its licence. The AppImage also contains Perl and system libraries from Debian, with their licence files.
