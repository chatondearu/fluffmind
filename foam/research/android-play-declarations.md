# Play declarations: data safety and listing drafts (card android-8)

- **Date**: 2027-01-02 · **Card**: [[../board/android-8-privacy-docs|android-8]] · **Build checked**: 2.0.0-rc.4
- **Status**: draft. The maintainer reads Play's definitions, then submits.

> Nothing here about Play's wording or limits was checked on a Play page: it comes from the
> author's own knowledge, **unverified**. The data safety form is a legal statement of
> NEO MATIX LIMITED.

## Data safety (O24)

| Question (wording unverified) | Draft answer | Reason |
| ----------------------------- | ------------ | ------ |
| Does the app collect or share any required user data type? | **No data collected, no data shared** | The publisher receives nothing: no account, analytics, advertising or crash SDK, no host of ours in the app. Data leaves the phone only to a destination the user enters (WebDAV, S3, their own FluffMind server) or through an action of theirs |
| Encrypted in transit (asked only if data is collected) | If asked: yes | Sync targets and servers are `https://`, or `http://` to a literal loopback address only |
| Can users ask for deletion (asked only if data is collected) | If asked: nothing is held by us | Uninstalling removes everything on the phone |
| Account creation | No account | The sign-in is to the user's own server (O32) |

### Read before submitting: what could contradict the answer

1. **Transfer off the device as such.** If Play's "collected" covers any transmission off the
   device by the app, whoever receives it, then sync and remote servers are collection (files,
   photos, notes as "other user content", credentials), and "No" is wrong. Check the definition
   and its exemptions (user-initiated transfer, end-to-end encryption, on-device processing).
   This is the main risk. Exemptions for **sharing** are not exemptions for **collection**.
   Sync encryption is optional, so it cannot be relied on for an end-to-end exemption.
2. **What is sent, if it counts**: the vault's files and names (sync); the server password once,
   a device label with the host name, notes, attachments and search queries (servers); email
   address on a team server.
3. **System WebView**: usage metrics are turned off (`android.webkit.WebView.MetricsOptOut` in the
   manifest; maintainer, 2027-01-02). Safe Browsing stays on and may send information about web
   addresses to its provider (Google): weigh it against "no data shared". What the opt-out covers
   (crash reports) is unverified.
4. **Content that names other hosts**: a web image in a note is loaded from its site
   (`packages/editor-blocks`); an HTML page's scripts may connect over HTTPS
   (`pages.rs`: `connect-src https:`). Both are the user's content, and reveal the IP address.
5. **Certificate checks**: Android's verifier may contact a certificate authority.
6. **Play vitals**: crash statistics Google shows the developer (O22). The app sends nothing.
7. **Copy logs**: a report on the clipboard, on the user's tap only.

### Hosts and dependencies checked (2026 code, rc.4 + this card)

- Network clients in the build: `reqwest` (sync targets, remote servers), the WebView, Android's
  certificate verifier. Gradle libraries: Kotlin standard library, JetBrains annotations,
  rustls-platform-verifier. No analytics, crash or advertising library among the crates or the web
  packages (the list is the app's Settings → About).
- Addresses written in the code that the phone could reach: the privacy policy on the docs site
  (on the user's tap) and `github.com` for GitHub vaults, which need `git`: the phone has none
  and shows no control for it.

## Listing (O25): EN and FR, true of 2.0.0-rc.4

Limits assumed (unverified): title 30, short description 80, full description 4000 characters.
Servers and extra vaults are in the app but not checked on a phone: not advertised here. Add them
once [[../board/android-10-vaults|android-10]] and
[[../board/android-11-remote-servers|android-11]] are done.

### English

**Title**: FluffMind

**Short description**: Markdown notes kept on your phone, linked together, that work offline.

**Full description**:

FluffMind is a notes app for people who want to keep their notes as plain Markdown files.

Your notes live on your phone. No account is needed, and they work with no network. We receive
nothing from the app: no advertising, no analytics.

Write
• A block editor with Markdown, and a source view
• Links between notes ([[like this]]), backlinks and a graph
• Tags, search, templates and kanban boards
• Images and PDF files: pick them, or take a photo with your camera app

Keep
• Earlier versions of your notes
• Deleted items wait in Recently deleted
• Export a vault as a .zip and import it back

Sync, if you want it
• With a WebDAV folder (Nextcloud, ownCloud, a NAS) or an S3 bucket that you choose
• When you open the app and when you leave it
• Optional encryption of file contents

Good to know
• Uninstalling the app deletes the notes stored in it: export or sync them first. Android's own
  backup does not copy them.
• No sync while the app is closed. No Git on the phone.

FluffMind is open source (MIT) and also runs on computers and servers. Available in English and
French.

### Français

**Titre** : FluffMind

**Description courte** : Des notes Markdown sur votre téléphone, reliées entre elles, hors ligne.

**Description complète** :

FluffMind est une application de notes pour qui veut garder ses notes en simples fichiers
Markdown.

Vos notes restent sur votre téléphone. Aucun compte n'est nécessaire, et elles fonctionnent sans
réseau. L'application ne nous envoie rien : ni publicité, ni mesure d'audience.

Écrire
• Un éditeur par blocs en Markdown, et une vue source
• Des liens entre notes ([[comme ceci]]), les rétroliens et un graphe
• Étiquettes, recherche, modèles et tableaux kanban
• Images et PDF : choisissez-les, ou prenez une photo avec votre application photo

Conserver
• Les versions précédentes de vos notes
• Les éléments supprimés attendent dans Supprimés récemment
• Exportez un coffre en .zip et importez-le à nouveau

Synchroniser, si vous le souhaitez
• Avec un dossier WebDAV (Nextcloud, ownCloud, un NAS) ou un compartiment S3 de votre choix
• À l'ouverture de l'application et quand vous la quittez
• Chiffrement du contenu des fichiers en option

À savoir
• Désinstaller l'application supprime les notes qu'elle contient : exportez-les ou
  synchronisez-les d'abord. La sauvegarde d'Android ne les copie pas.
• Pas de synchronisation quand l'application est fermée. Pas de Git sur le téléphone.

FluffMind est un logiciel libre (MIT) qui fonctionne aussi sur ordinateur et serveur. Disponible
en français et en anglais.
