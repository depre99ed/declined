# Audit : réglages et méthodes du cœur → point d’entrée dans l’interface

Une méthode ou un réglage ajouté au contrat doit avoir une ligne ici.

## Réglages (`Settings`)

| Champ | Où on le règle | Qui l’applique |
|---|---|---|
| `theme` | Apparence > Thème | UI, immédiat |
| `fontScale` | Apparence > Taille du texte | UI : `--font-scale`, tailles et interlignes |
| `compactMode` | Apparence > Messages | UI : messages sur une ligne |
| `sendTyping` | Confidentialité | UI (n’appelle plus `setTyping`) et cœur |
| `sendReadReceipts` | Confidentialité | UI (masque les accusés) et cœur |
| `sharePresence` | Confidentialité | Cœur |
| `defaultEphemeralSeconds` | Confidentialité | Cœur : nouvelles conversations |
| `leaseDays` | Confidentialité | Cœur |
| `autoLockMinutes` | Sécurité > Verrouillage | UI : `state/autolock.ts` ; 0 = jamais |
| `panicHotkey` | Sécurité ; Raccourcis | Coque (raccourci global) |
| `allowMessageRequests` | Confidentialité | Cœur |
| `torEnabled` | Relais et réseau | Cœur |
| `relays` | Relais et réseau (addRelay / removeRelay) | Cœur |
| `autoDownloadMaxMb` | Confidentialité > Fichiers reçus ; 0 = jamais | Cœur, et bouton Télécharger dans l’UI |
| `inputDeviceId` | Voix et vidéo ; menu du micro | UI (appel, test du micro) |
| `outputDeviceId` | Voix et vidéo ; menu du micro | UI (appel, sons) |
| `videoDeviceId` | Voix et vidéo ; menu de la caméra | UI (appel, aperçu) |
| `inputVolume` | Voix et vidéo ; menu du micro | UI (appel, test du micro) |
| `outputVolume` | Voix et vidéo ; menu du micro | UI (appel, sons) |
| `noiseSuppression` | Voix et vidéo ; menu du micro | UI (appel, test) |
| `echoCancellation` | Voix et vidéo | UI (appel, test) |
| `pushToTalk` | Voix et vidéo ; menu du micro | UI (appel) |
| `pushToTalkKey` | Voix et vidéo ; Raccourcis | UI, fenêtre au premier plan |
| `desktopNotifications` | Notifications | Cœur |
| `notificationSounds` | Notifications | UI (`state/chime.ts`, sons d’appel) et cœur |
| `showMessagePreviewInNotifications` | Notifications | Cœur |

## Méthodes (`Backend`)

| Méthode | Déclenchée par |
|---|---|
| `getAppState` | Démarrage (`state/core.svelte.ts`) : choisit premier lancement, verrou ou appli |
| `createIdentity` | Premier lancement > Créer mon identité |
| `unlock` | Écran verrouillé |
| `lock` | Paramètres > Verrouiller ; Sécurité > Verrouiller maintenant ; inactivité (`state/autolock.ts`) |
| `changePassword` | Paramètres > Compte > Mot de passe |
| `exportBackup` | Premier lancement (étape 2) ; Compte > Fichier de secours |
| `importBackup` | Premier lancement > Restaurer un fichier de secours |
| `panic` | Sécurité > Tout effacer maintenant (confirmation) ; le raccourci global est géré par la coque |
| `getMe` | Chargement après déverrouillage |
| `updateProfile` | Éditeur de profil ; Compte > Modifier (nom affiché, nom de compte) |
| `listDecorations` | Lot décorations (`lib/decor`) |
| `importDecoration` | Lot décorations |
| `deleteDecoration` | Lot décorations |
| `setStatus` | Menu de profil (barre utilisateur) ; fin d’un statut temporaire |
| `setCustomStatus` | Menu de profil > statut personnalisé |
| `listUsers` | Chargement |
| `getUser` | Fiche d’une personne encore inconnue (arrivée dans un serveur, un groupe, un message) |
| `createFriendInvite` | Amis > Ajouter > Créer mon code |
| `listFriendInvites` | Même fenêtre, codes actifs |
| `revokeInvite` | Codes actifs (ami) ; Serveur > Invitations > Révoquer |
| `previewInvite` | Amis > Ajouter ; Ajouter un serveur > Rejoindre |
| `sendFriendRequest` | Vérification des mots, code d’ami |
| `acceptFriendRequest` | Amis > En attente > Accepter (mots de vérification) |
| `declineFriendRequest` | Amis > En attente > Refuser |
| `cancelFriendRequest` | Amis > En attente > Annuler |
| `removeFriend` | Menu d’une personne ; Amis > Plus |
| `blockUser` | Menu d’une personne |
| `unblockUser` | Menu d’une personne ; Amis > Bloqués ; bandeau du MP |
| `setUserNote` | Profil complet ; panneau du MP |
| `getVerificationWords` | Accepter une demande ; Comparer les mots |
| `reverifyUser` | Bandeau « clé changée » ; Comparer les mots |
| `listDms` | Chargement |
| `openDm` | Clic sur un ami, menu > Message, profil |
| `createGroupDm` | Messages privés > + |
| `updateGroupDm` | Titre du groupe ; menu du groupe > Modifier le groupe |
| `addToGroupDm` | En-tête du groupe > Ajouter des amis |
| `leaveGroupDm` | Menu du groupe > Quitter (confirmation) |
| `closeDm` | Croix de la liste ; menu > Fermer le MP |
| `acceptMessageRequest` | Demandes de message ; bandeau du MP |
| `declineMessageRequest` | Demandes de message ; bandeau du MP |
| `setDmEphemeral` | En-tête du MP ou du groupe > minuteur |
| `listServers` | Chargement |
| `createServer` | + > Crée ton serveur |
| `updateServer` | Paramètres du serveur > Profil, Sécurité |
| `deleteServer` | Paramètres du serveur > Supprimer (nom à recopier) |
| `leaveServer` | Menu du serveur |
| `reorderServers` | Glisser une icône de serveur ; menu > Monter / Descendre |
| `markServerRead` | Menu du serveur |
| `createServerInvite` | Menu du serveur, du salon ; page Invitations |
| `listServerInvites` | Page Invitations ; fenêtre d’invitation |
| `joinServer` | Vérification des mots, code de serveur |
| `setNickname` | Menu d’un membre ; menu du serveur > Changer mon pseudo |
| `createChannel` | Menu du serveur ; + d’une catégorie ; menu d’un salon |
| `updateChannel` | Paramètres du salon (vue d’ensemble, permissions) |
| `deleteChannel` | Menu du salon ; paramètres du salon |
| `createCategory` | Menu du serveur |
| `updateCategory` | Paramètres de la catégorie |
| `deleteCategory` | Menu et paramètres de la catégorie |
| `moveChannel` | Glisser un salon ; menu > Déplacer |
| `setCategoryCollapsed` | Clic sur une catégorie ; son menu |
| `setChannelMuted` | Cloche de l’en-tête ; menu du salon |
| `createRole` | Rôles > Créer un rôle |
| `updateRole` | Éditeur de rôle |
| `deleteRole` | Menu d’un rôle |
| `reorderRoles` | Glisser un rôle ; menu > Monter / Descendre |
| `setMemberRoles` | Menu d’un membre ; page Membres ; rôle > Gérer les membres |
| `kickMember` | Menu d’un membre ; page Membres |
| `banMember` | Menu d’un membre ; page Membres |
| `unbanMember` | Bannissements > Révoquer |
| `listBans` | Page Bannissements |
| `uploadEmoji` | Page Émojis (bouton ou dépôt) |
| `renameEmoji` | Page Émojis, nom modifiable |
| `deleteEmoji` | Page Émojis |
| `listMessages` | Ouverture et défilement d’une conversation |
| `getMessagesAround` | Saut vers une réponse, un épinglé, un résultat |
| `sendMessage` | Zone de saisie |
| `editMessage` | Modifier un message |
| `deleteMessage` | Supprimer un message |
| `addReaction` | Réactions |
| `removeReaction` | Réactions |
| `pinMessage` | Menu et barre du message |
| `unpinMessage` | Menu du message ; liste des épinglés |
| `listPins` | En-tête > Messages épinglés |
| `searchMessages` | Recherche de l’en-tête |
| `markRead` | Lecture d’une conversation ; Marquer comme lu |
| `markUnread` | Menu du message > Marquer comme non lu |
| `wipeMyMessages` | Menu d’un MP, d’un groupe, d’un serveur > Effacer mes messages ici |
| `setTyping` | Zone de saisie (si activé) |
| `resendMessage` | Message en échec > Réessayer |
| `createThread` | Message > Créer un fil ; + de la saisie |
| `listThreads` | Colonne des salons ; bouton Fils |
| `updateThread` | Panneau du fil |
| `joinThread` | Panneau du fil |
| `leaveThread` | Panneau du fil |
| `pickFiles` | Pièce jointe, avatar, bannière, icônes, émojis, fichier de secours |
| `pickSavePath` | Création du fichier de secours |
| `stageFile` | Image collée ou fichier déposé (`util/stage.ts`) |
| `downloadAttachment` | Pièce jointe au-dessus du seuil > Télécharger ; échec > Réessayer |
| `openExternal` | Clic sur un lien, après confirmation |
| `saveAttachment` | Pièce jointe > Enregistrer ; visionneuse |
| `cancelTransfer` | Transfert en cours > croix |
| `joinVoice` | Lot appels (`lib/call`) |
| `startDmCall` | Lot appels (`lib/call`) |
| `acceptCall` | Lot appels (`lib/call`) |
| `declineCall` | Lot appels (`lib/call`) |
| `leaveVoice` | Lot appels (`lib/call`) |
| `setSelfMute` | Lot appels (`lib/call`) |
| `setSelfDeaf` | Lot appels (`lib/call`) |
| `setVideo` | Lot appels (`lib/call`) |
| `setScreenShare` | Lot appels (`lib/call`) |
| `getVoiceStates` | Chargement |
| `serverMuteMember` | Lot appels (`lib/call`) |
| `disconnectMember` | Lot appels (`lib/call`) |
| `getSettings` | Chargement ; après ajout ou retrait d’un relais |
| `updateSettings` | Toutes les pages de Paramètres (`core.setSettings`) |
| `addRelay` | Relais et réseau > Ajouter |
| `removeRelay` | Relais et réseau > Retirer |
| `testRelay` | Relais et réseau > Tester |
| `getSecurityStatus` | Chargement ; ouverture de la page Sécurité |
| `getConnectionState` | Chargement (bandeau de connexion) |
| `sendMediaFrame` | Lot appels (`lib/call`) |
| `subscribeMedia` | Lot appels (`lib/call`) |
| `subscribe` | Démarrage |
