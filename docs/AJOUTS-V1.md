# Ajouts de la V1 : contrat

Ce document fixe ce que l'interface, le moteur et le réseau doivent faire pour six fonctions. Il fait foi. Deux personnes y travaillent en même temps : **S** (serveurs) et **M** (messages et vocal).

Règles communes
- Tout voyage chiffré de bout en bout, comme le reste ; rien n'est téléchargé d'Internet ; rien de personnel hors du coffre.
- Une personne malveillante contrôle son appli : le moteur vérifie droits, tailles et formats à la RÉCEPTION. Un champ invalide fait refuser l'opération, sans jamais planter.
- L'appli n'est pas publiée : aucun ancien format à garder. Les nouveaux champs s'ajoutent à la fin des structures.
- Même apparence et mêmes gestes que Discord, avec nos composants (`components/ui`), nos variables CSS et le vocabulaire déjà en place. Français simple, tutoiement, aucun jargon. États vide, chargement, erreur et focus prévus. Pas de cadre dans un cadre, pas de couleur décorative.
- Démonstration (`api/mock.ts`) tenue à jour : chaque commande y marche.
- `python -X utf8 outils/verifier_contrat.py` doit rester à 0 écart.

## S1. Exclusion temporaire
- Permission `MODERATE_MEMBERS` (« Exclure temporairement des membres »). Mêmes règles de hiérarchie que l'expulsion ; jamais le propriétaire ni un administrateur.
- `Op::Timeout { user, until: Option<i64> }` (ms ; `None` = levée ; 28 jours au plus). `Member` gagne `timeoutUntil: Millis | null`.
- Pendant l'exclusion : ni message, ni réaction, ni fil, ni sondage, ni vote, ni vocal (déconnecté s'il y est). Il lit toujours. Se juge à la date de l'opération, avec l'état du serveur vu par son auteur ET l'heure de réception : antidater ne doit rien permettre.
- Commande `timeoutMember { serverId, userId, seconds: number | null }`.
- Interface : menu du membre (60 s, 5 min, 10 min, 1 h, 1 jour, 1 semaine, comme Discord), petite horloge à côté du nom pour ceux qui ont la permission, zone de saisie remplacée par « Tu es exclu temporairement jusqu'à … ».

## S2. Journal des actions
- Permission `VIEW_AUDIT_LOG` (« Voir le journal des actions »).
- Rien de nouveau n'est enregistré : il se lit dans les opérations signées du serveur, plus les suppressions de messages faites par quelqu'un d'autre que l'auteur.
- `listAuditLog { serverId, userId?: Id, action?: string, before?: Id, limit }` → `{ entries: AuditEntry[], hasMore }` avec `AuditEntry { id, at, userId, action, targetId?, targetName?, details?: string[] }`, du plus récent au plus ancien. `details` : phrases courtes en français (« Nom : ancien → nouveau »).
- Interface : page « Journal des actions » dans les paramètres du serveur, filtres par personne et par action, lignes dépliables, comme Discord.

## S3. Dossiers de serveurs
- Seulement sur ce PC (dans le coffre et le fichier de secours), jamais envoyé.
- `getServerFolders {}` / `setServerFolders { folders }`, `ServerFolder { id, name, color: string | null, serverIds: Id[], open: boolean }`. L'ordre général de la colonne tient compte des dossiers.
- Glisser un serveur sur un autre crée un dossier ; glisser dehors l'en retire ; un dossier d'un seul serveur ou vide disparaît. Fermé : quatre petites icônes, non-lus et mentions additionnés. Clic droit : renommer, couleur, tout marquer comme lu, défaire. Clavier possible.
- Un serveur caché n'y laisse aucune trace visible.

## M1. Messages vocaux
- `AttachmentMeta` gagne `voice: Option<VoiceMeta { duration_ms, peaks: Vec<u8> }>` (64 crêtes au plus, 10 minutes au plus). `Attachment` : `voice?: { durationMs, peaks: number[] }`.
- `sendMessage` gagne `voice?: { durationMs, peaks }`, avec exactement un fichier audio (Opus dans WebM ou Ogg).
- Enregistré avec le micro choisi, la suppression de bruit et la voix modifiée si elles sont actives. Rien n'est écrit en clair sur le disque. Lecture unique possible.
- Interface : bouton micro dans la zone de saisie quand elle est vide ; enregistrement avec durée et onde en direct, annuler, réécouter, envoyer. Lecteur : lecture/pause, onde cliquable, vitesse 1×/1,5×/2×, durée ; un seul vocal joue à la fois. Refusé avec une explication si le micro est pris par un appel.

## M2. Sondages
- `MsgOpKind::Post` gagne `poll: Option<PollSpec { question, options: Vec<String>, multi, ends_at: Option<i64> }>` : question 1 à 300 caractères, 2 à 10 réponses de 1 à 55 caractères, durée de 1 heure à 14 jours ou sans fin. `MsgOpKind::Vote { msg, choices: Vec<u8> }` : le dernier vote d'une personne remplace les précédents, liste vide = vote retiré, ignoré après la fin.
- `sendPoll { channelId, question, options, multi, durationHours: number | null }` → `Message` ; `votePoll { channelId, messageId, choices }`. `Message.poll?: { question, options: { text, votes, voterIds }[], multi, endsAt: Millis | null, closed, mine: number[] }`.
- Les votes ne sont pas anonymes entre membres : l'interface le dit avant de voter.
- Interface : menu « + » de la zone de saisie, fenêtre de création, barres de résultats, « Voir les votes », comme Discord.

## M3. Table de sons
- `Op::CreateSound { name, blob, emoji: Option<String>, volume: u8 }`, `Op::DeleteSound { id }`, permission `MANAGE_EMOJIS` (déjà là, à renommer à l'écran « Gérer les emojis et les sons »). 24 sons au plus par serveur, 5 secondes et 512 Kio au plus, ré-encodés à l'import (aucune métadonnée gardée).
- `uploadSound { serverId, name, path, emoji, volume }`, `deleteSound { serverId, soundId }`, `playSound { soundId }`. `Server.sounds: ServerSound[]`.
- Jouer envoie `VoiceMsg::Sound { id }` aux personnes de l'appel : chacune joue SA copie, au volume des sons qu'elle a choisi (réglage `soundboardVolume`, 0 = coupé). Rafales permises (15 sons d'un coup, puis 8 par seconde), vérifiées à la réception ; ils se superposent, 8 au plus par personne. Une version 1.0.5 ou plus ancienne n'en joue qu'un par seconde. Une personne muette (par elle-même ou un modérateur), sourde ou exclue ne peut pas en jouer.
- Six sons fournis avec l'appli (`builtin:…`), utilisables partout, y compris en appel privé.
- Interface : bouton dans la barre d'appel et le panneau vocal, fenêtre avec les sons par serveur, écoute avant l'envoi, page « Table de sons » dans les paramètres du serveur ; petite marque sur la vignette de la personne qui joue.
