# ZestDeck beta privacy notice

This notice covers the Windows and Android sharing apps in 0.5.0. They connect devices locally without a ZestDeck account or hosted file relay. No advertising or analytics service is integrated in the sharing flow.

Devices on your network can see discovery information, including the advertised device name and service address. Anyone with a visible code or saved QR may attempt to pair while it is valid. Wi-Fi Direct invitations can include network credentials. Confirm the peer before sharing. The connected recipient gets the items you approve for sending, including file names, sizes and embedded metadata.

Windows stores its local identity and transfer records under %APPDATA%\ZestDeck or the local application data fallback. Folder sharing creates temporary ZIP files. Android uses app storage for transfer state and cache, with session history in memory. Both platforms can retain connection tuning and incomplete files. Android backup is disabled in the beta manifest. Received files normally remain in Downloads/ZestDeck. Android 8 and 9 use app-specific storage, which may be removed on uninstall. Back up important files first.

To remove local records, close the app, then clear Android app storage or remove the Windows app data directory. This resets local state and may prevent resuming a transfer. Review downloads, interrupted files and any copies shared with another app separately. The Windows cloud-folder action copies to a directory you select. Your sync provider may upload that copy according to its own settings.

The camera reads QR codes. Nearby Wi-Fi or location permissions support direct network setup. Optional power controls can keep devices awake during transfers. You can revoke permissions in system settings and use the four-digit code on a shared network.

When reporting bugs, omit codes, QR images, device identifiers, addresses and file contents. Follow SECURITY.md for private reports.
