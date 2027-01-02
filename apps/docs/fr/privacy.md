---
outline: 2
lang: fr
---

# FluffMind pour Android : politique de confidentialité

[English version](/privacy)

Éditeur : **NEO MATIX LIMITED**. Contact : [contact@neomatix.ltd](mailto:contact@neomatix.ltd).
Dernière mise à jour : 2 janvier 2027.

Cette politique concerne l'application FluffMind pour Android (`net.neomatix.fluffmind`),
installée depuis Google Play ou depuis un APK publié sur GitHub. Elle ne concerne pas un serveur
FluffMind ou un service de stockage que vous, ou quelqu'un d'autre, exploitez.

## En bref

- Vos notes sont stockées sur votre téléphone. Aucun compte n'est nécessaire.
- L'application ne nous envoie rien. Elle ne contient ni mesure d'audience, ni publicité, ni
  pistage, et nous n'exploitons aucun serveur qui reçoive vos données.
- Vos données ne quittent le téléphone que dans les cas décrits ci-dessous, surtout vers des
  destinations que vous choisissez.

## Ce qui est conservé sur votre téléphone

Dans le stockage privé de l'application, que les autres applications ne peuvent pas lire sur un
téléphone non modifié :

- vos coffres : notes, images, PDF et autres fichiers, sous forme de fichiers simples ;
- les versions précédentes de vos notes, et les éléments supprimés jusqu'à leur effacement ;
- les réglages ;
- si vous ajoutez une cible de synchronisation : son adresse, le nom d'utilisateur ou
  l'identifiant de clé, le mot de passe ou la clé secrète, et la clé de chiffrement si vous
  chiffrez ;
- si vous ajoutez un serveur FluffMind : son adresse, votre e-mail sur ce serveur s'il en demande
  un, la liste de ses coffres et un jeton de connexion propre à ce téléphone. Votre mot de passe
  sur ce serveur n'est pas conservé ;
- des copies temporaires, par exemple des fichiers ouverts dans une autre application ou
  consultés dans l'application.

FluffMind ne chiffre pas lui-même ce stockage : il s'appuie sur Android et sur le verrouillage de
votre écran. L'application n'a pas de verrou propre.

Les photos et les fichiers sont conservés tels que vous les ajoutez. Une photo peut contenir le
lieu et la date de prise de vue ; ces informations suivent le fichier.

La sauvegarde cloud d'Android et le transfert d'appareil à appareil sont désactivés pour cette
application.

## Ce qui quitte votre téléphone, et qui le reçoit

**Votre cible de synchronisation (WebDAV ou S3), si vous en ajoutez une.** L'application se
connecte à l'adresse que vous saisissez, avec les identifiants que vous saisissez, et y échange
les fichiers du coffre : notes et pièces jointes, leurs noms et leurs dossiers. Les fichiers
cachés, l'historique des notes et les éléments supprimés ne sont pas envoyés. Avec le
chiffrement activé, le contenu des fichiers est chiffré avant l'envoi ; leurs noms ne le sont pas.
La synchronisation a lieu quand l'application est ouverte et quand vous la quittez, pas quand elle
est fermée.

**Votre serveur FluffMind, si vous en ajoutez un.** Votre mot de passe ou code PIN sur ce serveur
lui est envoyé une fois, pour vous connecter, avec un nom d'appareil (« FluffMind app on … » suivi
du nom d'hôte du téléphone). Ensuite, l'application envoie le jeton reçu et échange avec le
serveur ce que vous lisez et écrivez dans ses coffres : notes, pièces jointes, recherches.
L'application ne garde aucune copie hors ligne des notes d'un serveur. Le texte d'une modification
que le serveur n'a pas enregistrée reste sur votre téléphone jusqu'à son enregistrement, son
abandon par vous ou la fermeture de l'application.

La personne ou la société qui exploite ce serveur ou ce stockage reçoit ces données et votre
adresse IP, et leur applique ses propres règles.

**Contenus qui pointent ailleurs.**

- Une note peut afficher une image depuis une adresse web. L'afficher charge l'image depuis ce
  site, qui voit votre adresse IP.
- Une page HTML conservée dans un coffre peut exécuter ses propres scripts, qui peuvent se
  connecter à des sites web en HTTPS.
- Un lien que vous touchez s'ouvre dans votre navigateur ou votre application de messagerie.

**Ce que vous envoyez vous-même.** L'export d'un coffre, « Enregistrer dans… » et « Ouvrir avec… »
remettent des fichiers à l'emplacement ou à l'application que vous choisissez. « Copier les
journaux », proposé quand l'application ne démarre pas, place un rapport technique dans le
presse-papiers : versions de l'application et d'Android, fabricant et modèle du téléphone, et les
dernières lignes du journal de l'application, qui peuvent contenir des noms de fichiers et de
dossiers et des adresses que vous avez configurées. Rien n'est envoyé tant que vous ne le collez
pas quelque part.

## Android, Google et GitHub

- L'application affiche ses écrans avec l'Android System WebView fourni par votre téléphone
  (généralement par Google). L’application désactive les statistiques d’utilisation de WebView. La
  navigation sécurisée (Safe Browsing) de WebView reste active : pour vous avertir des sites
  dangereux, elle peut envoyer à son fournisseur des informations sur des adresses web. Selon les
  réglages du téléphone, des rapports de plantage peuvent aussi être envoyés.
- Pour vérifier le certificat d'un site, Android peut contacter l'autorité qui l'a émis.
- Si vous installez depuis Google Play, la politique de Google s'applique au téléchargement, et
  Google peut nous présenter des statistiques de plantage et de performance que votre téléphone a
  accepté de partager.
- L'APK et ce site web sont servis par GitHub, selon la politique de GitHub.

## Autorisations

- **Internet** : l'application fait tourner un serveur sur le téléphone lui-même, joignable depuis
  le téléphone seulement et fermé aux autres applications sans la session de l'application ; elle
  sert aussi à la synchronisation et aux serveurs.
- **Service de premier plan** : pour terminer une synchronisation quelques instants après que vous
  avez quitté l'application.

L'application ne demande aucune autorisation pour l'appareil photo, la position, les contacts ou le
stockage. « Prendre une photo » passe par votre application photo.

## Supprimer vos données

- Une note supprimée va dans **Supprimés récemment** ; effacez-la de là pour de bon, ou videz
  la liste.
- Supprimer une cible de synchronisation fait oublier ses identifiants à l'application. Les
  fichiers déjà présents sur la cible y restent : supprimez-les là-bas.
  La clé de chiffrement, s'il y en a une, reste sur le téléphone jusqu'à sa suppression dans les
  réglages de synchronisation du coffre.
- Retirer un serveur supprime le jeton du téléphone et demande au serveur de fermer la session. Si
  le serveur est injoignable, fermez-la sur le serveur (ci-dessous). Aucune note n’y est modifiée.
- Retirer un coffre l’enlève seulement de la liste : ses fichiers, leur historique et les mots de
  passe de synchronisation et la clé de chiffrement restent dans le stockage de l’application. Pour
  les faire oublier, supprimez d’abord ses cibles de synchronisation et la clé.
- **Désinstaller l'application**, ou effacer son stockage dans les réglages d'Android, supprime
  tout ce que l'application conserve sur le téléphone. Exportez d'abord ce que vous voulez garder.

Les fichiers exportés ou enregistrés hors de l'application, et les copies sur vos cibles et
serveurs, ne sont pas touchés.

## Si vous perdez votre téléphone

- **Serveur FluffMind** : sur le serveur, mettez fin à la session du téléphone (Réglages →
  Sécurité : **Applications connectées**, ou **Vos sessions** sur un serveur d’équipe), ou changez votre mot de passe.
- **WebDAV** : changez ou révoquez le mot de passe (un mot de passe d'application est préférable).
- **S3** : supprimez ou renouvelez la clé d'accès.

Cela coupe l'accès à votre serveur et à votre stockage. Cela n'efface pas ce qui est sur le
téléphone : utilisez pour cela l'effacement à distance de votre téléphone.

## Nous écrire

L'application ne nous fournit aucune donnée sur vous. Si vous écrivez à
[contact@neomatix.ltd](mailto:contact@neomatix.ltd), nous recevons votre adresse et votre message
et les utilisons pour vous répondre ; vous pouvez nous demander de les supprimer.

FluffMind ne s'adresse pas aux enfants.

## Modifications

Toute modification de cette politique est publiée sur cette page avec une nouvelle date.
