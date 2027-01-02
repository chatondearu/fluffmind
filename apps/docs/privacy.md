---
outline: 2
---

# FluffMind for Android: privacy policy

[Version française](/fr/privacy)

Publisher: **NEO MATIX LIMITED**. Contact: [contact@neomatix.ltd](mailto:contact@neomatix.ltd).
Last updated: 2 January 2027.

This policy covers the FluffMind app for Android (`net.neomatix.fluffmind`), from Google Play or
as an APK from GitHub. It does not cover a FluffMind server or storage service that you or someone
else runs.

## In short

- Your notes are stored on your phone. You need no account to use the app.
- The app sends us nothing. It has no analytics, no advertising and no tracking, and we run no
  server that receives your data.
- Your data leaves the phone only as described below, mostly to places you choose.

## What is kept on your phone

In the app's private storage, which other apps cannot read on a phone that has not been modified:

- your vaults: notes, images, PDF files and other files, as plain files;
- earlier versions of your notes, and deleted items until they are removed;
- settings;
- if you add a sync target: its address, user name or key ID, password or secret key, and the
  encryption key if you use encryption;
- if you add a FluffMind server: its address, your email on it if it asks for one, the list of its
  vaults, and a sign-in credential for this phone. Your password on that server is not stored;
- temporary copies, such as files you opened in another app or viewed in the app.

FluffMind does not encrypt this storage itself: it relies on Android and your screen lock. The app
has no lock of its own.

Photos and files are stored exactly as you add them. A photo may contain where and when it was
taken; that information goes wherever the file goes.

Android's cloud backup and device-to-device transfer are turned off for this app.

## What leaves your phone, and who receives it

**Your sync target (WebDAV or S3), if you add one.** The app connects to the address you enter,
with the credentials you enter, and exchanges the files of the vault with it: notes and
attachments, their names and folders. Hidden files, note history and deleted items are not sent.
With encryption turned on, file contents are encrypted before they are sent; file names are not.
Sync runs while the app is open and when you leave it, not while it is closed.

**Your FluffMind server, if you add one.** Your password or PIN on that server is sent to it once,
to sign in, with a name for the device ("FluffMind app on …" followed by the phone's host name).
After that the app sends the sign-in credential it received, and exchanges with the server what
you read and write in its vaults: notes, attachments, searches. The app keeps no offline copy of a
server's notes. The text of an edit that the server has not saved stays on your phone until it is
saved, you discard it, or the app is closed.

Whoever runs that server or storage receives this data and your IP address, and applies their own
rules to it.

**Content that points elsewhere.**

- A note can show an image from a web address. Showing it loads the image from that site, which
  sees your IP address.
- An HTML page stored in a vault can run its own scripts, and those can connect to web sites over
  HTTPS.
- A link you tap opens in your browser or mail app.

**What you send yourself.** Exporting a vault, "Save to…" and "Open in…" give files to the place or
app you pick. "Copy logs", shown when the app cannot start, puts a technical report on the
clipboard: app and Android versions, phone maker and model, and the app's recent log lines, which
can include file and folder names and addresses you configured. Nothing is sent unless you paste it
somewhere.

## Android, Google and GitHub

- The app shows its screens with Android's System WebView, provided by your phone (usually by
  Google). The app turns off WebView's usage statistics. WebView's Safe Browsing stays on: to warn
  you about dangerous sites, it may send information about web addresses to its provider.
  Depending on your phone's settings, crash reports may also be sent.
- To check a site's certificate, Android may contact the certificate's issuer.
- If you install from Google Play, Google's own policy applies to the download, and Google may
  show us crash and performance statistics that your phone agreed to share.
- The APK and this website are served by GitHub, under GitHub's own policy.

## Permissions

- **Internet**: the app runs a server on the phone itself, reachable only from the phone and closed
  to other apps without the app's session; and it is needed for sync and servers.
- **Foreground service**: to finish a sync for a short moment after you leave the app.

The app asks for no camera, location, contacts or storage permission. "Take a photo" uses your
camera app.

## Deleting your data

- A deleted note goes to **Recently deleted**; remove it there with **Delete permanently** or
  **Empty Recently deleted**.
- Removing a sync target makes the app forget its credentials. Files already on the target stay:
  delete them there.
  The encryption key, if you have one, stays on the phone until you delete it in the vault's sync settings.
- Removing a server deletes the credential from the phone and asks the server to end the session. If
  the server cannot be reached, end it there (below). No note changes on the server.
- Removing a vault takes it off the list only: its files, their history and any sync password and
  encryption key stay in the app's storage. To forget them, remove its sync targets and the key
  first.
- **Uninstalling the app**, or clearing its storage in Android's settings, deletes everything the
  app keeps on the phone. Export what you want to keep first.

Files you exported or saved outside the app, and copies on your targets and servers, are not
touched.

## If you lose your phone

- **FluffMind server**: on the server, end the phone's session (Settings → Security: **Signed-in apps**, or
  **Your sessions** on a team server), or change your password.
- **WebDAV**: change or revoke the password (an app password is best).
- **S3**: delete or rotate the access key.

This stops further access to your server and storage. It does not erase what is on the phone: use
your phone's remote erase for that.

## Writing to us

We hold no data about you from the app. If you write to
[contact@neomatix.ltd](mailto:contact@neomatix.ltd), we receive your address and message and use
them to answer you; you can ask us to delete them.

FluffMind is not aimed at children.

## Changes

A change to this policy is published on this page with a new date.
