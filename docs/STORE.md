# Microsoft Store packaging

Use the reserved ZestDeck Windows app in Partner Center. Copy the Name and Publisher from Package/Identity and the PublisherDisplayName from Package/Properties under Product identity. Use the exact values, including the CN= prefix.

On x64 Windows with the Windows SDK and PowerShell 7, run `./Package-Store.ps1` and enter the three values. Pass `-MakeAppx` to use a specific SDK executable. The script builds the desktop app, collects notices, packs it, unpacks it and checks the executable hash. Use `-TestOnly` for a temporary build. Never submit a test identity.

## Submission checklist

- Confirm the package version is newer than prior submissions. The fourth component is reserved for the Store.
- Test installation, update, pairing, transfers, cancellation, downloads and removal with a locally trusted test build or a private flight. Run the Windows App Certification Kit. Packing alone does not establish compatibility.
- Upload the x64 MSIX from dist to the matching submission. [Microsoft signs Store packages](https://learn.microsoft.com/en-us/windows/msix/package/sign-msix-package-guide). The separate ZIP installer and its Explorer shortcut setup are excluded.
- Explain runFullTrust for review. ZestDeck is a native Rust Win32 desktop app. It reads user-selected files and folders, writes received files and uses local network sockets for peer discovery and file transfers.
- Complete ratings, availability, support contact and privacy disclosures. Review [the privacy notice](https://github.com/zeelvaghasiya89-1/Zestdeck/blob/main/PRIVACY.md) and supply screenshots with sample data and expired pairing codes. Use artwork/store/Logo1024.png for listing artwork.
- Suggested summary — Share files and folders between Windows and Android devices on your local network.
- Reviewer instructions — Open ZestDeck on two devices sharing a private network. Enter the other device's four-digit code or scan its QR code on Android. Select a test file, send it and accept on the peer. Verify the downloaded file and repeat in reverse.
