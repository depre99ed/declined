# Protections du PC sur le téléphone

Une ligne par protection et par réglage. **Identique** : même code, même effet. **Adapté** : même but, autre moyen. **Absent** : sans objet ou impossible, et pourquoi ; le réglage n'est alors pas affiché. Les limites sont dans `THREAT-MODEL.md` §9.

## 1. Les 79 réglages

| Réglage | Sur téléphone | Détail |
|---|---|---|
| `sendTyping`, `sendReadReceipts`, `sharePresence`, `allowMessageRequests` | Identique | |
| `defaultEphemeralSeconds`, `leaseDays`, `myMessagesExpire`, `disguiseFiles`, `delayMessages`, `autoDownloadMaxMb` | Identique | Appli au repos : ce qui expire s'efface dans les 5 minutes au lieu de 5 secondes, et tout de suite au retour à l'écran |
| `decoyEnabled`, `decoyLevel` | Adapté | Faux messages seulement quand l'appli est à l'écran (batterie). Écrit sous le réglage |
| `torEnabled`, `relayCalls`, `relays`, `shareRelay`, `udpPort`, `offlineFileMaxMb`, `parallelDownloads` | Identique | |
| `mailboxSeconds` | Adapté | Au repos, une relève toutes les 5 minutes au plus ; les messages directs arrivent toujours tout de suite |
| `hideTor` | Identique | Le même programme de l'équipe Tor, lancé depuis le dossier des bibliothèques (seul endroit permis par Android). Copie compilée sans lui : l'écran le dit et bloque l'interrupteur, sur PC comme sur téléphone |
| `constantCallRate`, `voiceChange`, `callVolumes`, `voiceBitrate`, `voiceCopies`, `voiceDelayMin`, `autoGain`, `noiseSuppression`, `echoCancellation`, `inputVolume`, `outputVolume`, `soundboardVolume`, `entranceSound`, `hearEntrySounds`, `screenPreviews`, `micMuted`, `deafened` | Identique | `screenPreviews` : un téléphone partage son écran depuis la 1.1.3, sans aperçu avant « Regarder » |
| `inputDeviceId`, `videoDeviceId`, `videoCodec`, `videoHardware`, `cameraHeight`, `cameraFps` | Identique | |
| `outputDeviceId` | Adapté | Pendant un appel, la sortie se choisit dans l'appel : écouteur, haut-parleur, casque, Bluetooth |
| `autoLockMinutes` | Adapté | Verrouille l'écran de l'appli, messages et appels arrivent encore : les clés restent en mémoire. Un mauvais mot de passe ferme vraiment le coffre. Fermeture complète à la place si « Rester joignable » est coupé ou en mode fantôme |
| `lockWithWindows` | Adapté | « Tout fermer avec l'écran » : coffre fermé et processus arrêté dès que l'écran s'éteint. Éteint par défaut (sinon rien n'arrive), allumé en mode fantôme |
| `vibrations` | Adapté | Téléphone seulement (le PC ne l'affiche pas). Gestes, appel entrant, messages ; Android garde le dernier mot. Jamais pour un message reçu en mode fantôme |
| `discreetNotifications`, `showMessagePreviewInNotifications`, `desktopNotifications`, `notificationSounds`, `launchSound` | Identique | Sur l'écran verrouillé du téléphone : jamais de texte ni de nom pour un message. Un appel entrant y montre le nom de qui appelle, sauf avec « Notifications discrètes » |
| `clipboardGuard` | Adapté | Marqué sensible (Android ne l'affiche pas), effacé après une minute |
| `remoteControlAlert` | Adapté | Services d'accessibilité inconnus au lieu de TeamViewer ou AnyDesk ; même voile |
| `wipeAfterErrors`, `ghostMode`, `setupDone` | Identique | |
| `closeToTray` | Adapté | « Rester joignable » : service au premier plan |
| `autostart` | Adapté | « Reprendre après un redémarrage » |
| `autoUpdate` | Adapté | Même annonce signée, partie Android ; Android vérifie aussi le certificat et demande l'accord |
| `theme`, `fontScale`, `compactMode`, `colorTheme`, `hideNameStyles`, `animations`, `recentEmojis` | Identique | |
| `communityRelay` | Identique | Au premier lancement, ou dans Relais et réseau |
| `openPort` | Absent | Passage sur la box de la maison : un téléphone change de réseau sans cesse, et l'opérateur mobile n'en ouvre pas |
| `panicHotkey` | Absent | Pas de clavier : bouton « Tout effacer maintenant » dans Sécurité |
| `pushToTalk`, `pushToTalkKey` | Absent | Pas de touche ; visible seulement s'il est déjà allumé, pour en sortir |
| `micShareDeviceId` | Absent | Android n'a pas de câble audio virtuel |
| `restInBackground` | Absent | Propre à WebView2 ; sur Android la page dort toujours en arrière-plan |
| `overlayEnabled`, `overlayCorner`, `overlaySize`, `overlaySpeakingOnly`, `overlayOpacity` | Absent | Affichage en jeu |

## 2. Protections sans réglage

| Protection du PC | Sur téléphone | Détail |
|---|---|---|
| Fenêtre exclue des captures | Identique | `FLAG_SECURE` : captures, enregistrement, partage, aperçu des applis récentes |
| Page sans aucun accès au réseau | Adapté | Quatre barrières au lieu d'arguments du moteur : chargements bloqués, proxy sans issue, WebRTC retiré, cadres interdits |
| Rien vers l'éditeur du moteur d'affichage | Identique | Mesuré : aucun paquet, coffre fermé |
| Coffre, Argon2id 256 Mio, délais après erreurs, mot de passe de contrainte, conversations cachées, fichier de secours, identités séparées | Identique | Même code |
| Ouverture sans mot de passe (DPAPI) | Adapté | Clé du Keystore, dans le matériel si le téléphone le permet |
| Clé USB | Absent | Un port USB de téléphone ne garde pas une clé branchée ; l'empreinte ne la remplace pas |
| Logiciels d'enregistrement détectés (OBS…) | Adapté | Enregistrement de l'écran signalé, Android 15 et plus |
| Rapports de plantage effacés | Identique | Au lancement |
| Une seule instance | Identique | Android le garantit |
| Pare-feu Windows | Absent | Android n'en a pas |
| Version officielle signée | Identique | Signature hybride de la bibliothèque installée |
| — | En plus | Empreinte, tuile « Verrouiller Declined », clavier sans apprentissage, son non captable, état du téléphone dans Sécurité |
