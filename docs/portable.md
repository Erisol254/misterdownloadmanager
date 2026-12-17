# Portable mode

[← Back to docs index](README.md)

The portable copy of MDM runs from any folder, including a USB stick, without installing anything.

## How it works

`MisterDownloadManager-<version>-portable.zip` holds the same programs as the setup, plus a folder named `data` next to `misterdownloadmanager.exe`. When that folder is there and MDM can write to it, MDM is in portable mode:

- The download list, settings, helpers for video and galleries (yt-dlp, ffmpeg, gallery-dl; the zip's own ffmpeg, in its `ffmpeg` folder, is put there at the first start), torrent data, your [theme files](themes.md) (`data\themes`) and the logs are kept in `data`, not in your Windows profile.
- Passwords (Sites Logins, the proxy's, debrid accounts) stay in `data` too, instead of in Windows Credential Manager. They are sealed for your Windows account: on another computer, or another account, type them again (and sign in to a debrid account again).
- Nothing is written to the registry, unless you ask: connecting the copy to your browsers (below) and opening torrents with MDM each write a little for your Windows account.

Delete the `data` folder (or make it read-only) and the same copy behaves like the plain zip: it keeps its data in `%APPDATA%\misterdownloadmanager`.

## Set it up

1. Download `MisterDownloadManager-<version>-portable.zip` from [Releases](https://github.com/anefzaoui/misterdownloadmanager/releases).
2. Unzip it where you want MDM to live, for example `E:\MDM` on a USB stick.
3. Run `misterdownloadmanager.exe` from there.

On the first start MDM asks for the language; see [Languages](languages.md).

## What is different

- **Downloads still go to the computer's Downloads folder** unless you change it. To keep them with MDM, set each category's folder in **Options → Save to**. [Carry MDM on a USB stick](guide-usb-stick.md) shows how.
- **Launch Mister Download Manager on startup** in **Options → General** is greyed: starting with Windows needs the registry.
- **Browser integration is your choice.** The browser finds MDM's helper through the registry, so a portable copy takes downloads from the browser only once you connect it (see [Use the browser extension](#browser-extension) below). Until then, use **Add URL**, the clipboard or the drop target (see [Adding downloads](adding-downloads.md)).
- **Tasks → Torrent settings → Open magnet links and .torrent files with Mister Download Manager** does write to the registry, for your Windows account only. Leave it off to keep the portable copy registry-free.

## Use the browser extension {#browser-extension}

The portable copy can take downloads from your browsers as the installed one does:

1. In MDM, open **Options → General** and click **Test browser integration...**.
2. Next to **This portable copy is connected to the browsers**, click **Set it up**.
3. Add the extension to your browsers, as in [Browser integration](browser-integration.md), and restart them.

**Set it up** registers the copy's helper program (`misterdownloadmanager-nmhost.exe`, next to `misterdownloadmanager.exe`) with Chrome, Edge, Brave, Firefox and the other browsers, for your Windows account only: a few entries under `HKEY_CURRENT_USER`, and nothing that needs administrator rights. It remembers that you asked in a file in `data` (`browser-integration`), so when the copy moves (another folder, or a USB stick that gets another drive letter), its next start points the browsers at it again. On another computer, click **Set it up** there too: each computer's browsers are connected on their own.

To disconnect it, run `misterdownloadmanager-nmhost.exe --unregister` from the copy's folder (in a command prompt opened there): it removes the browsers' entries and the file in `data`. An installed MDM, if you have one, takes the browsers back at its next start by itself.

## Moving between computers

The list keeps each download's full folder path. If Windows gives the USB stick a different drive letter on another computer, check **Options → Save to**, and expect downloads saved under the old letter to be missing until the letter matches again. When MDM is about to save into a folder that doesn't exist, it asks whether to create it.

Quit MDM with **Tasks → Exit** before you unplug the stick, so it saves the list.

## Next steps

- [Tutorial: carry MDM on a USB stick →](guide-usb-stick.md)
- [Getting started →](getting-started.md)
- [Options → Save to →](options-save-to.md)
