# Declined — chiffrement (`crates/declined-crypto`)

État : version 1.0.6, 2026-12-24. 73 tests passent (+ 1 test lent lancé à part, + les cas publics du §15), `clippy -D warnings` propre.
**Jamais audité par un tiers** (ni ce code, ni les deux briques post-quantiques qu'il utilise) : voir §12 et §13.

## Changements d'API par rapport au contrat

| Contrat | Livré | Pourquoi |
|---|---|---|
| `GroupSender::distribution() -> SenderKeyDistribution` | `GroupSender::distribution_for(&mut self, &IdentityKeyPair, recipient: &IdentityPublic) -> Result<SenderKeyDistribution>` | Chaque destinataire reçoit une clé d'authentification qui lui est propre (§5) : c'est ce qui empêche un membre d'écrire à la place d'un autre, y compris face à un ordinateur quantique. La distribution est donc différente pour chacun, et signée. |
| `GroupReceiver::from_distribution(&dist, &IdentityPublic)` | `GroupReceiver::from_distribution(&dist, sender: &IdentityPublic, me: &Fingerprint) -> Result<Self>` | Refuse une distribution préparée pour quelqu'un d'autre (sinon cet autre pourrait forger). |
| `Vault::create(password) -> (Vault, VaultHeader)` | `-> Result<(Vault, VaultHeader)>` ; `seal` rend `Vec<u8>`, `open` rend `Result` ; `change_password(&self, new) -> Result<VaultHeader>` | Argon2 peut échouer (mémoire insuffisante). |
| `FrameCrypter::encrypt_frame(&[u8])` | `-> Result<Vec<u8>>`, `&mut self` | Compteur épuisable (2⁴⁸ trames). |
| `LeaseGrant::issue/verify` | prennent `now: u64` (secondes Unix) | La bibliothèque ne lit jamais l'horloge elle-même (pas d'E/S). |
| `CallKey` | `CallKey::generate(generation)`, `::derive(secret, call_id, generation)`, `.advance()` | Voir §7. |
| `verification_words` | rend **10** mots (le contrat disait ≥ 8) | Voir §3. |
| `Session::respond(…, first_message)` | inchangé, + `respond_with_ad(…, ad)` | `respond` suppose des données associées vides pour le premier message. |

Ajouts : `kdf::{derive, mac}`, `secretbox::{seal, open}` (demandés par declined-core), `DeviceList`, `DeviceKeyPair::rotate_prekey`, `Session::{handshake_id, handshake_id_of, is_handshake_message, skipped_len}`, `Vault::{create_with_params, change_password_with_params, blind_index}`, `backup::export_with_params`, `LeaseGrant::{renew, supersedes, seal, open}`, `LeaseRevocation::applies_to`, `WipeScope`, `Invite::{new, try_encode, verify_bundle, request_proof, verify_request, id, is_expired}`, `release::{hash_build, BuildHasher, embedded_public_key, verify_official}`, `file::{chunk_hash, file_root, chunk_count}`, `IdentityKeyPair::{sign_with_context, to_secret_bytes, from_secret_bytes}`, `to_bytes`/`from_bytes` sur les objets publics.

---

## 1. En bref (pour un non-spécialiste)

- **Deux serrures sur chaque porte.** Chaque échange de clé utilise à la fois une méthode classique éprouvée (X25519) et une méthode conçue pour résister aux ordinateurs quantiques (ML-KEM-1024, norme NIST FIPS 203). Chaque signature utilise à la fois Ed25519 et ML-DSA-87 (FIPS 204). Pour lire un contenu ou falsifier une signature d'identité, il faut casser **les deux**. (Le transport iroh, lui, est classique seulement : il protège des métadonnées, pas le contenu ; voir `THREAT-MODEL.md` §4.) Si la méthode post-quantique, encore jeune, se révélait défaillante, la classique tient ; si un ordinateur quantique casse la classique, la post-quantique tient.
- **Quelqu'un qui enregistre tout aujourd'hui pour déchiffrer dans vingt ans** (« récolter maintenant, déchiffrer plus tard ») n'y arrivera pas avec un ordinateur quantique : la confidentialité de tout ce qui circule repose sur l'hybride.
- **Une clé par message.** Les clés avancent comme un cliquet : celle d'hier est détruite, donc un PC volé aujourd'hui ne rouvre pas les messages d'hier ; et dès que la conversation fait un aller-retour, de nouvelles clés sont négociées, donc un voleur de clés perd l'accès.
- **Les mots de vérification** (10 mots français) prouvent que personne ne s'est glissé entre vous et votre ami. C'est la seule étape qui dépend de vous : comparez-les vraiment, de vive voix.
- **Sur le disque**, tout est chiffré par une clé tirée de votre mot de passe par un calcul volontairement lourd (Argon2id, 256 Mo de mémoire) : essayer des milliards de mots de passe coûte très cher.
- **Le bail** : vos messages gardés chez un ami sont enfermés par une clé que vous lui prêtez pour une durée limitée. Panique ou absence prolongée : son appli détruit la clé, vos messages deviennent illisibles chez lui.
- **Ce que le chiffrement ne peut pas faire** : empêcher un ami de photographier son écran, de recopier un message, ou d'utiliser une appli modifiée qui garde la clé de bail. Empêcher un logiciel espion installé sur votre PC déverrouillé de lire ce que vous lisez. Voir `THREAT-MODEL.md`.
- **Aucune recette maison.** Les algorithmes viennent de bibliothèques publiques reconnues ; ce code les assemble. Mais l'assemblage et les deux briques post-quantiques n'ont **pas été audités par un cabinet indépendant**. « Incassable » ne se promet pas ; « ce qu'on sait faire de plus solide aujourd'hui, et dit honnêtement », oui.

---

## 2. Primitives et conventions

| Rôle | Choix | Niveau |
|---|---|---|
| KEM hybride | X25519 + ML-KEM-1024, combinés par SHA3-256 | classique ~128 bits ; PQ catégorie 5 |
| Signature hybride | Ed25519 + ML-DSA-87 (les deux obligatoires) | classique ~128 bits ; PQ catégorie 5 |
| AEAD (messages, fichiers, disque) | XChaCha20-Poly1305, clés 256 bits, nonce 192 bits | 256 bits (128 face à Grover) |
| AEAD (trames d'appel) | ChaCha20-Poly1305, nonce 96 bits = émetteur ‖ compteur | idem |
| KDF | HKDF-SHA-512 | |
| Hachage | SHA3-256 / SHA3-512 (transcriptions, empreintes, combinateur), BLAKE3 (fichiers, étiquettes de groupe, builds) | |
| Mot de passe | Argon2id | 256 Mio, t = 3, p = 4 par défaut |
| Aléa | `getrandom` (Windows : `ProcessPrng`) ; arrêt du programme si indisponible | |

Pourquoi XChaCha20-Poly1305 plutôt qu'AES-256-GCM : nonce de 192 bits (tirage aléatoire sans risque de collision pour le coffre), temps constant sans dépendre d'instructions matérielles, pas de limite pratique à 2³² messages par clé. Pourquoi ChaCha20-Poly1305 « court » pour les appels : nonce compteur, 8 octets d'en-tête gagnés par trame.

**Séparation de domaine.** Toute dérivation porte une étiquette `Declined/v1/<usage>` :

- `hash256(label, morceaux)` = SHA3-256( len32(étiquette) ‖ étiquette ‖ pour chaque morceau : len64 ‖ morceau ). Idem `hash512`.
- `kdf(label, clé, morceaux)` = HKDF-SHA-512( sel = clé, IKM = Σ(len64 ‖ morceau), info = étiquette ).
- Les longueurs préfixées rendent l'encodage injectif : (`"ab"`,`"c"`) ≠ (`"a"`,`"bc"`) (testé).

Étiquettes utilisées : `sig`, `fingerprint`, `kem`, `pqxdh/transcript`, `pqxdh/master`, `pqxdh/cert`, `pqxdh/transcript2`, `pqxdh/root`, `session/ad`, `session/msg-ad`, `handshake/id`, `ratchet/root`, `ratchet/chain`, `ratchet/msg`, `group/chain`, `group/msg`, `group/auth`, `group/msg-ad`, `group/auth-input`, `group/commit-chain`, `group/commit-auth`, `file/key`, `file/root` (BLAKE3), `call/key`, `call/advance`, `call/sender`, `vault/kek`, `vault/kek-usb`, `vault/duress`, `vault/child`, `vault/row`, `vault/index`, `backup/key`, `lease/commit`, `words/input`, `words/salt`, `invite/checksum`, `invite/id`, `invite/proof`, `invite/payload`, `device-list/entry`, `link/ad`, `link/checksum`, `words/link`, `release/build` (BLAKE3), `release/update`, `ext/derive/*`, `ext/mac/*`, `ext/secretbox/*`.
Contextes de signature : `app`, `app/<étiquette>`, `device-cert`, `prekey`, `device-list`, `pqxdh/init`, `group/sender-key`, `lease/grant`, `lease/revoke`, `wipe-order`, `release`.

**Secrets en mémoire.** Type `Secret<N>` : effacé à la destruction (`zeroize`), jamais affiché, comparé en temps constant (`subtle`). Les clés privées sont stockées sous forme de graines (32 ou 64 octets) et ré-étendues à l'usage ; les bibliothèques effacent leurs états étendus. Entiers en petit-boutiste sauf mention.

### 2.1 Signature hybride (`sig`)

- Clé secrète : graine Ed25519 (32) + graine ML-DSA ξ (32). Clé publique : `Ed25519 (32) ‖ ML-DSA-87 (2592)` = **2624 octets**. Signature : `Ed25519 (64) ‖ ML-DSA-87 (4627)` = **4691 octets**.
- Message signé par les deux moitiés : `M* = SHA3-512("Declined/v1/sig" ; contexte ; empreinte de la clé hybride ; message)`.
  - le contexte sépare les usages (une signature de profil ne peut pas servir d'ordre d'effacement) ;
  - l'empreinte lie chaque moitié à la paire : une moitié Ed25519 n'est pas réutilisable sous une autre clé hybride (testé).
- Ed25519 : RFC 8032, vérification stricte (`verify_strict` : refuse clés d'ordre faible et encodages non canoniques). ML-DSA : variante « hedged » (aléa frais de 32 octets), chaîne de contexte FIPS 204 = `Declined/v1`.
- Vérification : les deux moitiés sont toujours calculées, puis `ET` ; une seule erreur `InvalidSignature`, sans dire laquelle a échoué.

### 2.2 KEM hybride (`kem`)

- Clé publique : `X25519 (32) ‖ ML-KEM-1024 (1568)` = **1600 octets**. Chiffré : `X25519 éphémère (32) ‖ chiffré ML-KEM (1568)` = **1600 octets**. Secret : 32 octets.
- Combinateur :
  `ss = SHA3-256("Declined/v1/kem" ; ss_mlkem ; ss_x25519 ; ct_x25519 ; ct_mlkem ; pk_x25519 ; pk_mlkem ; contexte)`.
  X-Wing (X25519 + ML-KEM-768) omet `ct_mlkem` et `pk_mlkem` en s'appuyant sur une propriété de ML-KEM ; ici on hache tout (combinateur générique de Giacon-Heuer-Poettering) : coût négligeable, aucune hypothèse supplémentaire sur ML-KEM.
- Contrôles : clé d'encapsulation ML-KEM validée (contrôle de module FIPS 203 §7.2) ; secret X25519 nul refusé (points d'ordre faible) ; ML-KEM en rejet implicite.
- `contexte` : `pqxdh/device`, `pqxdh/prekey`, `ratchet` ou `order` (§9) — un chiffré produit pour un usage ne donne pas le même secret dans un autre.

---

## 3. Identité, appareils, mots de vérification

- **Identité** (`IdentityKeyPair`) : clé de signature hybride long terme. **Empreinte** = `hash256("fingerprint"; pk_ed ; pk_mldsa)`, 32 octets ; affichage court `xxxx-xxxx-xxxx-xxxx` (8 octets, pour l'interface seulement).
- **Appareil** (`DeviceKeyPair`) : `node_id` iroh (32) + clé KEM hybride d'appareil + pré-clés KEM signées (courante + 2 anciennes gardées après rotation).
- **`DeviceCert`** (6420 octets) : `version(1) ‖ empreinte(32) ‖ node_id(32) ‖ KEM(1600) ‖ signature d'appareil(64) ‖ signature(4691)`, contexte `device-cert`. Lie le point réseau iroh à l'identité **dans les deux sens** : l'identité signe l'appareil, et la clé iroh de l'appareil (Ed25519) signe l'identité et la clé KEM. Sans cette seconde signature, quelqu'un pourrait certifier l'appareil d'un autre comme sien. Le réseau vérifie en plus que la connexion QUIC provient bien de ce `node_id`.
- **`PrekeyBundle`** (15 340 octets) : `version ‖ identité(2624) ‖ DeviceCert(6420) ‖ prekey_id(4) ‖ pré-clé(1600) ‖ signature(4691)`, contexte `prekey` sur `version ‖ empreinte ‖ node_id ‖ prekey_id ‖ pré-clé`.
- **Racine** (`RootKeyPair`, depuis la 1.1.0) : seconde paire de signature hybride, créée au premier ajout d'un appareil, gardée par l'appareil principal et dans le fichier de secours. Elle ne signe que la liste des appareils.
- **`DeviceList`** : `version(1) ‖ empreinte(32) ‖ numéro(8) ‖ nombre(1) ‖ certificats ‖ signature`, signée par la **racine** (contexte `device-list`, sur l'empreinte, le numéro et `hash256("device-list/entry")` de chaque certificat, dans l'ordre : le principal d'abord). Cinq appareils au plus, sans doublon. Refuser toute version ≤ la dernière acceptée. Jusqu'à la 1.0.6 elle était prévue signée par l'identité : partagée avec les appareils ajoutés, celle-ci aurait permis à un téléphone volé de se remettre dans la liste.
- **Certifier un nouvel appareil** : il envoie `CertRequest` (ses clés publiques et l'accord de sa clé réseau) ; ses secrets ne sortent pas de lui.
- Pas de pré-clés à usage unique : sans serveur, personne ne peut garantir qu'une pré-clé n'est donnée qu'une fois. Conséquences et parades en §4.4.

### Mots de vérification

`verification_words((identité A, appareil A), (identité B, appareil B))` :
1. `lo, hi` = les deux couples (empreinte, `node_id` de l'appareil) triés ; `x = hash256("words/input"; lo ; hi)` ;
2. `y = Argon2id(x, sel = hash256("words/salt"), m = 32 Mio, t = 2, p = 1, 16 octets)` ;
3. les 110 premiers bits de `y`, par tranches de 11 bits (gros-boutiste) → **10 mots** de la liste BIP39 française officielle.

Pourquoi 10 mots et une dérivation lente : un attaquant au milieu qui connaît d'avance les deux empreintes peut chercher deux fausses identités donnant les mêmes mots des deux côtés (attaque par collision : racine carrée de l'espace). Avec 8 mots et un simple hachage : ~2⁴⁴ essais, quelques années-cœur, à portée d'un adversaire motivé. Avec 10 mots : ~2⁵⁵ essais, chacun coûtant une dérivation Argon2id de 32 Mio : hors de portée. Coût pour l'utilisateur : quelques dizaines de millisecondes (ordre de grandeur, non mesuré précisément), une fois par ami.

L'appareil fait partie du calcul : si quelqu'un vole une identité et l'utilise depuis son PC, les mots affichés chez l'ami ne sont plus ceux que voit la vraie personne. Avec les seules identités, la revérification après un changement de clé réussissait toujours. Les appareils ajoutés n'entrent pas dans le calcul : c'est la liste signée par la racine qui les autorise.

### Ajout d'un appareil (`link`)

Aucune brique nouvelle : une session ordinaire (§4) entre deux identités **jetables**.

```
QR = "DCLA" ‖ base32(version ‖ empreinte de l'identité jetable ‖ node_id éphémère ‖ secret(32) ‖ échéance ‖ adresses ‖ somme)
AD = kdf("link/ad", secret, [contenu du QR])            # données associées de CHAQUE message
mots = 3 × 11 bits de hash256("words/link"; secret ; empreinte PC ; empreinte téléphone ; handshake_id)
```

- Le téléphone vérifie que les clés reçues ont l'empreinte du QR : personne ne répond à la place de l'écran. Sans le secret, aucun message ne s'ouvre et le code n'est pas consommé.
- Le PC n'accepte qu'**un** premier message, avant l'échéance. Qui a photographié le QR peut donc arriver le premier, mais le vrai téléphone n'affiche alors aucun mot : la personne refuse. Trois mots (33 bits) suffisent parce qu'il n'y a qu'un essai, et que le voleur n'a pas de mots à imiter (le vrai téléphone n'a pas de session).
- La sûreté de l'ajout repose donc sur un geste : regarder l'autre écran. L'interface le demande avant toute autre chose.

La liste (`wordlist.rs`) est celle de `bitcoin/bips` (BIP-0039, licence MIT), vérifiée par son SHA-256 dans les tests. Elle est en Unicode décomposé (NFKD : « é » = `e` + accent combinant) : l'interface peut l'afficher telle quelle ; pour toute comparaison de texte, normaliser.

---

## 4. Session entre deux appareils (`session`)

### 4.1 Établissement asynchrone (façon PQXDH, tout en KEM hybride)

Alice (identité `IK_A`, appareil `D_A`) a le `PrekeyBundle` de Bob (clé d'appareil `DK_B`, pré-clé signée `SPK_B`). Bob peut être hors ligne.

```
(ct_dev, ss_dev) = Encap(DK_B,  contexte "pqxdh/device")      # seul l'appareil de Bob peut ouvrir
(ct_pre, ss_pre) = Encap(SPK_B, contexte "pqxdh/prekey")      # clé tournante : confidentialité persistante
T   = hash256("pqxdh/transcript"; version ; empreinte_B ; node_id_B ; DK_B ; prekey_id ; SPK_B ; ct_dev ; ct_pre)
(k_hs, maître) = kdf("pqxdh/master", sel = T, [ss_dev ‖ ss_pre])            # 2 × 32 octets
RK_A = nouvelle paire KEM de ratchet
σ   = Sign_IK_A("pqxdh/init", T ‖ empreinte_A ‖ hash256(DeviceCert_A) ‖ RK_A.pub)
boîte = XChaCha20-Poly1305(k_hs, nonce = 0, AD = T, IK_A.pub ‖ DeviceCert_A ‖ RK_A.pub ‖ σ)
T2  = hash256("pqxdh/transcript2"; T ; contenu clair de la boîte)
(racine, chaîne_0) = kdf("pqxdh/root", sel = maître, [T2])
AD_session = hash256("session/ad"; T2)
```

- Bob refait le calcul avec ses clés secrètes, ouvre la boîte, vérifie `DeviceCert_A` puis `σ`.
- **Authentification de Bob** : implicite (il faut les clés secrètes de `DK_B` et `SPK_B`, cette dernière signée par l'identité de Bob) — hybride, donc post-quantique aussi (PQXDH de Signal n'authentifie qu'en classique).
- **Authentification d'Alice** : signature hybride sur la transcription, qui contient l'identité et les clés de Bob (pas de réutilisation vers un autre destinataire). La signature est **dans** la boîte chiffrée : le relais ou la boîte aux lettres ne voient pas qui écrit.
- `k_hs` ne sert qu'une fois (dérivée de deux encapsulations fraîches) : le nonce nul est sans risque.
- Identifiant de poignée de main : `hash256("handshake/id"; ct_dev ; ct_pre)[..16]`.

### 4.2 Ratchet à KEM hybride

Une « époque » par tour de parole (Alice : époques paires, Bob : impaires). À chaque changement de sens, celui qui prend la parole :

```
(ct, ss) = Encap(dernière clé de ratchet du pair, contexte "ratchet")
nouvelle paire KEM (pk annoncée dans l'en-tête)
(racine', chaîne) = kdf("ratchet/root", sel = racine, [ss ; ct ‖ pk])
```

Le destinataire décapsule avec sa clé de ratchet courante, **puis la détruit**. Chaque pas mélange donc un secret X25519 **et** un secret ML-KEM-1024 tout neufs dans la racine : confidentialité persistante et réparation après compromission, toutes deux hybrides. C'est le Double Ratchet où le pas Diffie-Hellman est remplacé par un pas de KEM hybride (variante simplifiée du Triple Ratchet/SPQR de Signal : au lieu de morceler une clé ML-KEM sur plusieurs messages, on paie 3,2 Ko par message).

Entre deux pas, chaîne de hachage : `clé_msg (56 o) = kdf("ratchet/msg", chaîne)`, `chaîne' = kdf("ratchet/chain", chaîne)`. Les 56 octets = clé XChaCha20 (32) + nonce (24), utilisés une seule fois.

Message : `AD = hash256("session/msg-ad"; AD_session ; en-tête ; ad de l'appelant)` ; texte bourré (ISO 7816-4) à 1, 4, 16 ou 64 Kio, puis par tranches de 32 Kio : un « ok », une réaction, un accusé de lecture et une phrase de mille lettres ont la même taille chiffrée.

### 4.3 Formats

```
message normal   : 01 ‖ 02 ‖ repère de session(8) ‖ en-tête ‖ chiffré
premier(s) msg   : 01 ‖ 01 ‖ prekey_id(4) ‖ ct_dev(1600) ‖ ct_pre(1600) ‖ len(4) ‖ boîte(15351) ‖ en-tête ‖ chiffré
en-tête          : époque(4) ‖ n(4) ‖ pn(4) ‖ [si époque > 0 : ct(1600) ‖ pk(1600)]
chiffré          : XChaCha20-Poly1305(texte bourré) ‖ étiquette(16)
```

Tailles : poignée de main 18 561 octets (répétée dans chaque message d'Alice tant que Bob n'a pas répondu, pour que n'importe lequel puisse arriver en premier) ; ensuite 2 + 8 + 12 + 3200 + 16 = **3238 octets de surcoût par message** (+ bourrage). Un message court pèse donc toujours 4 262 octets ; c'est aussi la taille d'un faux message (`FANTOME.md` §3).

### 4.4 Désordre, rejeu, bornes

- Messages hors ordre : les clés sautées sont gardées, au plus **2000** (`MAX_SKIP`), saut maximal de 2000 en une fois ; au-delà `TooManySkipped`. Les plus anciennes sont oubliées d'abord.
- Rejeu : une clé de message ne sert qu'une fois → `Replay`.
- Déchiffrement transactionnel : tout se fait sur une copie de l'état, validée seulement si l'AEAD réussit. Un message faux ne modifie rien (testé position par position).
- **Rejeu du premier message** (pas de pré-clés à usage unique) : rejouer un ancien premier message vers `Session::respond` recrée une session identique. **declined-core doit** mémoriser les `handshake_id` vus tant que la pré-clé correspondante existe (3 rotations) et refuser les doublons (`Session::handshake_id_of` avant de répondre).
- **Sauvegarder la session après chaque `encrypt`/`decrypt` réussi**, avant d'envoyer ou d'afficher. Restaurer un vieil état de session = réutiliser des clés de message (deux textes sous la même clé et le même nonce). Voir §13.
- Ouvertures croisées (Alice et Bob s'écrivent en premier en même temps) : deux sessions naissent ; les deux restent utilisables en réception (le repère de 8 octets en tête de chaque message désigne la bonne, on n'en essaie jamais une autre) ; la dernière qui a servi à recevoir sert à émettre, donc les deux côtés convergent. Une session illisible n'en efface aucune : on en ouvre une neuve à côté.
- Faire tourner la pré-clé (`rotate_prekey`) chaque semaine environ.

---

## 5. Groupes (`group`)

> **Non utilisé en V1.** Les serveurs et groupes chiffrent chaque message séparément pour chaque destinataire (50 au plus) et signent chaque opération. Ce module est gardé, testé, pour de futurs grands serveurs.

Un `GroupSender` par (membre, `group_id`, époque) :

- `chaîne` (32 o aléatoires), `key_id` (8 o aléatoires), `auth_maître` (32 o aléatoires, ne quitte jamais l'émetteur).
- Pour chaque destinataire R : `auth_R = kdf("group/auth", auth_maître, [empreinte_R])`.
- `SenderKeyDistribution` pour R (à envoyer **par la session chiffrée avec R**, jamais autrement) : `group_id, époque, key_id, émetteur, destinataire, itération, chaîne, auth_R`, signée par l'identité de l'émetteur (contexte `group/sender-key`, sur les champs publics + `hash256(chaîne)` + `hash256(auth_R)`).

Message :

```
en-tête  = 01 ‖ group_id(16) ‖ époque(8) ‖ key_id(8) ‖ itération(4)                    # 37 octets
clé_msg  = kdf("group/msg", chaîne) ; chaîne' = kdf("group/chain", chaîne)
AD       = hash256("group/msg-ad"; en-tête ; ad)
chiffré  = XChaCha20-Poly1305(clé_msg, AD, texte bourré)
d        = hash256("group/auth-input"; en-tête ; AD ; chiffré)
tag_R    = BLAKE3-à-clé(auth_R, d)[..16]            pour chaque destinataire
message  = en-tête ‖ nombre(1) ‖ tag_1 … tag_n ‖ chiffré
```

Le destinataire vérifie d'abord qu'une des étiquettes est la sienne (temps constant), ensuite seulement avance la chaîne.

**Pourquoi des étiquettes par destinataire plutôt qu'une signature par message.** Le contrat suggérait une clé Ed25519 par époque certifiée par l'identité. Problème : ce serait la seule protection non hybride du système — un membre du groupe disposant d'un ordinateur quantique pourrait écrire au nom d'un autre. Une signature ML-DSA-87 par message coûterait 4,7 Ko. Les étiquettes symétriques coûtent 16 octets par membre (≤ 304 octets à 20), sont insensibles au quantique, et un membre M ne peut pas forger un message d'Alice pour Bob : il lui faudrait `auth_Bob`, connu d'Alice et de Bob seulement (testé : 4 tentatives de falsification). Contrepartie assumée : Bob ne peut pas *prouver à un tiers* qu'Alice a écrit un message (c'est aussi une forme de déni plausible).

- **Confidentialité persistante** : une clé par message, chaîne à sens unique. Un membre arrivé en cours d'époque reçoit la chaîne à sa position actuelle : il ne lit pas le passé (testé).
- **Départ / expulsion** : chaque membre restant crée un nouveau `GroupSender` (époque + 1, tout aléatoire) et ne le distribue qu'aux restants. L'expulsé ne peut rien déduire (testé).
- **Pas de retour en arrière** : un récepteur n'accepte que son époque exacte (`WrongEpoch` sinon). declined-core ne doit jamais remplacer un récepteur par un autre d'époque inférieure, et doit tenir l'époque courante du groupe dans son état signé par les administrateurs.
- Messages sautés : 2000 au plus par émetteur ; rejeu refusé.
- Limite : pas de réparation après compromission *à l'intérieur* d'une époque (si la chaîne d'un émetteur fuit, la suite de l'époque est lisible). Parade : changer d'époque régulièrement (p. ex. chaque semaine), ce que le protocole permet à coût faible à 20 membres.

---

## 6. Fichiers (`file`)

- `FileKey` : 32 octets aléatoires, **une clé par fichier**, envoyée dans le message qui annonce le fichier. Clé de travail : `kdf("file/key", FileKey, [file_id])`.
- Blocs de `CHUNK_SIZE` = 1 Mio. Bloc *i* : XChaCha20-Poly1305 avec
  `nonce = "DeclFile"(8) ‖ i (8, gros-boutiste) ‖ dernier(1) ‖ 0×7`, `AD = file_id(16) ‖ i(8) ‖ dernier(1)` → `bloc + 16` octets.
- Construction STREAM : l'indice et le drapeau « dernier » sont liés à chaque bloc. Bloc déplacé, dupliqué, fin tronquée, fin rallongée : refus (testé). Chaque bloc se déchiffre seul (reprise, téléchargement dans le désordre). Scellement déterministe (re-sceller un bloc en reprise donne les mêmes octets, sans risque puisque la clé ne sert qu'à ce fichier).
- Découpage canonique : tous les blocs sauf le dernier sont pleins ; un fichier vide = un bloc vide marqué dernier.
- Intégrité avant déchiffrement : `chunk_hash` = BLAKE3 du bloc chiffré ; `file_root(taille, empreintes)` = BLAKE3 (mode dérivation `Declined/v1/file/root`) de `taille ‖ nombre ‖ empreintes`. Le manifeste (taille, empreintes ou racine) voyage dans le message chiffré : un pair qui sert un mauvais bloc est démasqué sans rien déchiffrer.

## 7. Appels (`call`)

```
trame = id_clé(1) ‖ émetteur(4) ‖ compteur(6) ‖ ChaCha20-Poly1305(trame claire) ‖ étiquette(16)     # +27 octets
clé_émetteur = kdf("call/sender", secret_appel, [génération ; émetteur])
nonce (12)   = émetteur(4) ‖ compteur(8) ;  AD = les 11 octets d'en-tête
```

- `CallKey::generate(génération)` : secret aléatoire, envoyé aux participants par les sessions (ou le salon). `CallKey::derive(secret_partagé, call_id, génération)` si le secret vient d'ailleurs.
- **Arrivée** d'un participant : tout le monde passe à `clé.advance()` (sens unique : le nouveau ne lit pas l'avant). **Départ** : nouvelle clé aléatoire distribuée aux restants (celui qui part ne peut pas la calculer). `id_clé` = génération mod 256 ; garder l'ancien `FrameCrypter` quelques secondes pendant la bascule.
- Anti-rejeu : fenêtre glissante de 1024 trames par émetteur ; mes propres trames renvoyées en miroir sont refusées.
- Compteur 48 bits, départ aléatoire sur 40 bits (filet de sécurité). **Règle** : un seul `FrameCrypter` par (clé, numéro d'émetteur) ; un participant qui relance l'appli est un départ + une arrivée, donc une nouvelle clé.
- Débit mesuré : ~294 000 trames de 1200 octets chiffrées **et** déchiffrées par seconde et par cœur (release) ; l'objectif était 2000.

## 8. Coffre et fichier de secours (`vault`)

- `KEK = kdf("vault/kek", Argon2id(mot de passe, sel 32 o, m, t, p), [en-tête])` ; clé maîtresse aléatoire (32 o) scellée par XChaCha20-Poly1305 (nonce aléatoire, AD = en-tête).
- En-tête (126 octets) : `"DECLVLT1" ‖ version(1) ‖ m(4) ‖ t(4) ‖ p(4) ‖ clé USB ?(1) ‖ sel(32) ‖ nonce(24) ‖ clé scellée(32) ‖ étiquette(16)`. Les paramètres sont authentifiés ; bornes acceptées : 8 Mio ≤ m ≤ 4 Gio, t ≤ 64, p ≤ 64 (ni affaiblissement, ni déni de service par un en-tête trafiqué).
- Défaut : **m = 256 Mio, t = 3, p = 4** (≈ 0,3 s mesuré ici en release ; le plancher de 8 Mio n'existe que pour les tests).
- Ligne : `sous-clé = kdf("vault/row", maîtresse, [usage])` ; `nonce(24 aléatoire) ‖ chiffré ‖ étiquette(16)` ; `AD = len ‖ usage ‖ len ‖ id_ligne`. Une ligne chiffrée recopiée ailleurs (autre table, autre ligne) ne s'ouvre pas (testé).
- `blind_index(usage, valeur)` : BLAKE3 à clé, pour chercher une ligne sans stocker la valeur en clair.
- **Clé USB** (facultative) : `KEK = kdf("vault/kek-usb", Argon2id(mot de passe), [clé USB 32 o, en-tête])`. Le drapeau de l'en-tête est authentifié : l'effacer n'ouvre rien (testé). Sans la clé, deviner le mot de passe ne sert à rien, même sur une copie du disque.
- **Mot de passe de contrainte** (`duress`) : fichier `vault.alt` = `serrure (136) ‖ KEM hybride (1600) ‖ paquet scellé, complété à un multiple de 2 Mio`. Le mot de passe étiré (même Argon2id et même sel que le vrai : un seul calcul, donc même temps de réponse) ouvre la serrure, qui contient les graines d'un KEM ; l'appli scelle vers sa clé publique, sans connaître le mot de passe, des ordres d'effacement signés. Le paquet ne contient aucune clé du coffre ni de session. Quand la fonction ne sert pas, la serrure est faite avec une clé au hasard : même format, même taille, impossible à distinguer.
- **Coffres dérivés** (identités séparées) : `maîtresse' = kdf("vault/child", maîtresse, [nom])`.
- Changement de mot de passe : seul l'en-tête change (même sel, nouvelle KEK ; le sel reste car le mot de passe de contrainte en dépend). **Écraser l'ancien en-tête** : tant qu'il existe, l'ancien mot de passe ouvre encore le coffre.
- **Fichier de secours** : `"DECLBKP1" ‖ version(1) ‖ m ‖ t ‖ p ‖ sel(32) ‖ nonce(24) ‖ chiffré ‖ étiquette(16)`, clé `kdf("backup/key", Argon2id(2ᵉ mot de passe), [en-tête])`, AD = en-tête. Tient en mémoire : pour des Go de messages, découper avec `file`.
- Le mot de passe est pris tel quel en UTF-8 (pas de normalisation Unicode) : l'interface doit éviter les caractères saisis différemment selon le clavier, ou normaliser en NFC avant d'appeler.

## 9. Bail, révocation, ordre d'effacement (`lease`)

- `LeaseKey` = identifiant (16) + clé (32). Scellement d'un message gardé : XChaCha20-Poly1305, nonce aléatoire, `AD = "lease" ‖ id_bail ‖ len ‖ id_message`.
- `LeaseGrant` : `(clé, émetteur, destinataire, seq, émis, échéance)` signé (`lease/grant`, sur un engagement `hash256(id ; clé)` plutôt que la clé). `renew` garde identifiant et clé, incrémente `seq`. `verify(émetteur, now)` ; `open/seal(…, now)` refusent après l'échéance ; `supersedes` pour n'accepter qu'un vrai renouvellement.
- `LeaseRevocation` : signée (`lease/revoke`), vise un bail ou tous ceux de l'émetteur.
- `WipeOrder` (bouton panique) : signé (`wipe-order`) : auteur, destinataire (ou tous), portée (`Everything` / `Conversation(id)`), date, identifiant. Sens : « effacez ce qui vient de moi, daté au plus de `issued_at` » — le rejouer plus tard n'efface rien de plus récent. Personne d'autre que l'auteur ne peut en produire (testé : faux émetteur, changement de portée, de date, de destinataire).
- À la charge d'declined-core : détruire la clé à l'échéance (au démarrage et périodiquement), mémoriser la plus grande heure vue pour résister à un recul d'horloge, appliquer les ordres sans confirmation.
- Ce que le bail garantit vraiment : voir `THREAT-MODEL.md` §5.

**Ordre préparé d'avance (`order`).** Les ordres du mot de passe de contrainte peuvent attendre des mois, alors qu'une pré-clé disparaît au bout de quelques semaines. Ils sont donc scellés vers la clé KEM durable de l'appareil visé : `1 ‖ 3 ‖ chiffré KEM (1600) ‖ XChaCha20-Poly1305(bourrage)`, contexte `order`. Pas de confidentialité persistante : le contenu est un ordre signé, sans secret. L'enveloppe ne prouve pas l'expéditeur ; la signature hybride de l'ordre le fait, et rien d'autre qu'un ordre d'effacement n'est accepté par ce chemin.

## 10. Versions officielles (`release`)

- `generate_keypair()`, `sign(&clé, &empreinte)`, `verify(&clé_publique, &empreinte, &signature)` : signature hybride, contexte `release`. `hash_build` = BLAKE3 (dérivation `Declined/v1/release/build`).
- Clé publique officielle embarquée : `crates/declined-crypto/release-key.pub` (2624 octets). Sa moitié secrète est chez l'éditeur, hors du dépôt. Elle est aujourd'hui rangée sur le PC qui fabrique les versions, pas sur une machine isolée : un vol de ce PC permettrait de signer une fausse version. Outil : `cargo run -p declined-crypto --example release_tool -- keygen <dossier> | sign <secret> <fichier> | verify <pub> <fichier>` (testé de bout en bout).
- Portée réelle : prouve qu'un installeur ou une mise à jour vient de l'éditeur. Ne prouve **pas** qu'un pair distant exécute ce binaire (il peut présenter l'empreinte et la signature publiques du vrai binaire en exécutant autre chose). Le blocage des « versions non officielles » arrête les modifications naïves, pas un expert.

## 11. Invitations (`invite`), utilitaires

```
contenu = version(1) ‖ type(1) ‖ empreinte(32) ‖ node_id(32) ‖ secret(16) ‖ échéance(8) ‖ usages(2)
          ‖ [serveur : id(16)] ‖ nb_relais(1) ‖ (len(1) ‖ URL)*
code    = "dcl1" ‖ base32-minuscule(contenu ‖ somme(4))     somme = hash256("invite/checksum"; contenu)[..4]
```

- ~217 caractères avec un relais ; insensible à la casse, espaces/tirets/retours ignorés ; toute faute de frappe détectée (testé caractère par caractère).
- `verify_bundle` : le paquet de clés récupéré doit être valide **et** correspondre à l'empreinte et au `node_id` du code.
- `request_proof(demandeur)` = `kdf("invite/proof", secret, [empreinte_invitant ; empreinte_demandeur ; hash256(contenu)])` : prouve la possession du code, liée à l'identité du demandeur (non recopiable par un autre) et aux conditions du code.
- `work` : preuve de travail d'un relais ouvert à tous. `défi = kdf::mac(secret du relais, "public-work", relais ‖ appareil ‖ heure ‖ bits)`. Réponse : un `nonce` tel qu'`Argon2id(nonce, sel = défi, 16 Mio, t = 1)` commence par `bits` zéros, puis un sceau tel que `hash256("work/seal"; défi ‖ nonce ‖ sceau)` commence par 16 zéros. Le sceau se vérifie en 0,4 µs et passe avant Argon2id (12 ms). Ce n'est pas un secret, seulement un coût.
- `kdf::derive(label, ikm)`, `kdf::mac(clé, label, msg)` (HKDF-SHA-512, étiquettes `ext/…`), `secretbox::seal/open` (XChaCha20-Poly1305, nonce aléatoire, clé dérivée par étiquette), `random_id()`, `ct_eq`.

---

## 12. Bibliothèques : versions et maturité

| Crate | Version | Rôle | Maturité / audit (état connu au 2026-12-21) |
|---|---|---|---|
| `ml-kem` (RustCrypto) | 0.3.8 | ML-KEM-1024 | **Jamais audité indépendamment** (dit dans son README). Pur Rust, vecteurs NIST dans ses tests. Version 0.x. |
| `ml-dsa` (RustCrypto) | 0.1.3 | ML-DSA-87 | **Jamais audité indépendamment** (README). Version 0.1 : la plus jeune brique du lot. |
| `x25519-dalek` | 3.0.0 | X25519 | Lignée dalek, très utilisée ; audits historiques des versions antérieures ; une grande partie de `curve25519-dalek` 4.1.3 a été vérifiée formellement (Verus). La 3.0 est récente. |
| `ed25519-dalek` | 3.0.0 | Ed25519 | Idem ; `verify_strict` utilisé. |
| `chacha20poly1305` | 0.11.0 | AEAD | Audit NCC Group (version antérieure), sans constat significatif. |
| `argon2` | 0.6.0 | Argon2id | RustCrypto, pas d'audit dédié connu. |
| `hkdf` 0.13.0, `sha2` 0.11.3, `sha3` 0.12.0 | | KDF, hachage | RustCrypto, très utilisés, pas d'audit dédié connu de ces versions. |
| `blake3` | 1.8.9 | hachage | Implémentation de référence des auteurs. |
| `zeroize` 1.9.2, `subtle` 2.6.1 | | effacement, temps constant | Standards de fait. |
| `getrandom` | 0.4.4 | aléa système | Standard de fait. |
| `serde` 1.0.230, `thiserror` 2.0.21 | | sérialisation, erreurs | |

Fonctionnalités activées : `ml-kem/hazmat` (uniquement pour `encapsulate_deterministic`, appelé avec 32 octets d'aléa frais — c'est exactement ce que fait la version aléatoire — et pour les tests déterministes).

**Pourquoi pas `libcrux`** (ML-KEM vérifié formellement) : l'article ePrint 2026/192 (« Verification Theatre ») rapporte des erreurs de spécification dans ses preuves (je m'appuie sur son résumé, je ne l'ai pas relu en détail), donc « vérifié formellement » ne vaut pas audit. Entre deux briques non auditées, j'ai pris celle de l'écosystème déjà utilisé partout ailleurs dans le projet, en m'appuyant sur le fait que **l'hybride couvre une défaillance de la brique post-quantique** (X25519 tient). À réévaluer avant une version 1.0 ; le changement serait local à `kem.rs`.

Vecteurs connus vérifiés dans nos tests : Ed25519 (RFC 8032 §7.1), X25519 (RFC 7748 §6.1), XChaCha20-Poly1305 (draft-irtf-cfrg-xchacha A.3.1), SHA3-256/512 (chaîne vide), BLAKE3 (chaîne vide), HKDF-SHA-512 (recoupement), ML-DSA (notre mise en forme FIPS 204 recoupée avec la signature déterministe de la bibliothèque), liste BIP39 (SHA-256 du fichier officiel). ML-KEM : pas de vecteur NIST rejoué ici (les tests de la crate le font) ; nous testons le déterminisme et la validation des clés.

## 13. Limites connues

1. **Aucun audit externe**, ni de ce code ni de `ml-kem`/`ml-dsa`. C'est le risque principal.
2. **Canaux auxiliaires** : les bibliothèques visent le temps constant, sans garantie contre un attaquant local qui mesure finement (cache, consommation). Notre code ne branche sur des secrets que dans le dé-bourrage, après authentification.
3. **Mémoire** : les clés sont effacées à la destruction, mais pas les copies de texte clair (tampons de bourrage, `Vec` rendus à l'appelant), ni ce que le système a pu écrire dans le fichier d'échange ou un vidage mémoire. Pas de verrouillage de pages (`VirtualLock`) — interdit par `forbid(unsafe_code)` ; à faire côté appli si voulu.
4. **Restauration d'un vieil état de session** (sauvegarde de coffre restaurée, plantage entre chiffrement et écriture) : réutilisation de clés de message. declined-core doit écrire l'état avant d'émettre, et après une restauration de sauvegarde, ouvrir de nouvelles sessions plutôt que réutiliser les anciennes.
5. **Pas de déni plausible à l'ouverture de session** : Alice signe la transcription (qui nomme Bob). Bob détient donc une preuve qu'Alice a ouvert une session avec lui (pas du contenu des messages). Choix assumé : sans signature, pas d'authentification immédiate d'un premier message asynchrone avec des KEM.
6. **Premiers messages** (avant la première réponse) : protégés par la clé d'appareil et la pré-clé de Bob seulement. Si ces deux secrets fuient avant la rotation/destruction de la pré-clé (≈ 3 semaines), ces premiers messages enregistrés deviennent lisibles. Dès la première réponse, le ratchet prend le relais.
7. **Poids** : 3,2 Ko par message en tête-à-tête, 18,6 Ko pour les premiers. Acceptable en pair à pair ; optimisable plus tard (morcellement façon SPQR).
8. **Groupes** : pas de réparation après compromission au sein d'une époque ; pas de preuve transférable d'auteur ; un émetteur malveillant peut envoyer des contenus différents à des membres différents (comme dans tout système à clés d'émetteur).
9. **Métadonnées dans les en-têtes** : numéros d'époque et de message, taille au palier de bourrage près (1, 4, 16, 64 Kio, puis par 32 Kio), nombre de destinataires d'un message de groupe sont en clair sous le transport iroh (lui-même chiffré) et dans la boîte aux lettres (à envelopper avec `secretbox`).
10. **Horloge** : baux et échéances dépendent de l'heure locale fournie par l'appelant.
11. **Plusieurs appareils** : la clé d'identité est partagée. Un appareil volé déverrouillé permet de signer en son nom des opérations de serveur qu'un complice transmettrait, et de tromper de nouveaux contacts. Ce qui distingue l'appareil principal d'un voleur de la clé d'identité est sa clé réseau, Ed25519 seul : un voleur qui aurait **en plus** un ordinateur quantique pourrait faire épingler une fausse racine à un ami qui n'en a pas encore.
12. **Clé de publication** gardée sur un PC connecté, sans matériel dédié (§10) ; attestation à distance impossible (§10).
13. `Invite::encode()` panique si plus de 4 relais ou une URL > 255 octets (`try_encode` pour une saisie libre).

---

## 14. Relecture adverse

| Attaque | Ce qui se passe |
|---|---|
| **KCI** (on me vole mes clés, peut-on se faire passer pour *quelqu'un d'autre* auprès de moi ?) | Non. Se faire passer pour Bob auprès d'Alice exige les secrets de `DK_B` et `SPK_B` (décapsulation), pas ceux d'Alice. Se faire passer pour Alice auprès de Bob exige la clé de signature d'Alice. Les clés d'Alice volées permettent d'usurper Alice (inévitable), rien d'autre. |
| **Rejeu de messages** | Clé de message à usage unique ; `Replay` en session, en groupe, en appel (fenêtre de 1024). Testé. |
| **Rejeu du premier message** | Non bloqué par la bibliothèque seule (pas de pré-clé à usage unique) : `handshake_id` à mémoriser côté declined-core (§4.4). Sans cela : un ancien premier message réapparaît comme « nouveau » ; l'attaquant n'apprend rien et ne peut pas écrire la suite. |
| **Rétrogradation vers une seule moitié hybride** | Impossible par construction : aucun champ ne négocie d'algorithme, tailles fixes, une seule version (`01`), les deux signatures sont exigées, les deux secrets KEM entrent toujours dans le combinateur. Testé : abîmer une moitié ou l'autre fait échouer ; une moitié valide greffée d'une autre clé échoue. Une future version 2 devra figurer dans la transcription signée. |
| **Réutilisation de nonce** | Messages : clé + nonce dérivés, usage unique. Fichiers : nonce = (indice, dernier) sous une clé propre au fichier. Appels : nonce = (émetteur, compteur) sous une clé par (génération, émetteur) ; risque résiduel si l'appelant crée deux chiffreurs pour la même clé et le même numéro (règle §7 + départ aléatoire). Coffre, baux, `secretbox` : nonce aléatoire de 192 bits. Poignée de main : clé à usage unique. Risque résiduel : état de session restauré (§13.4). |
| **Confusion de clés entre usages** | Étiquette `Declined/v1/<usage>` dans chaque KDF et chaque hachage ; contexte dans chaque signature et chaque encapsulation ; sous-clés par table dans le coffre ; AD liant (usage, ligne), (fichier, indice), (session, en-tête). Testé : signature `app` refusée comme signature de version, ligne de coffre non déplaçable, `derive` ≠ `mac`. |
| **Falsification par un membre du groupe** | Il lui manque la clé d'authentification du destinataire visé ; une distribution rejouée vers un autre destinataire est refusée (champ destinataire signé + contrôle `me`) ; une distribution au nom d'un autre est refusée (empreinte + signature). Testé. |
| **Retour à une ancienne époque** | Les récepteurs n'acceptent que leur époque exacte ; les nouvelles époques sont aléatoires (rien ne se déduit d'une ancienne). Reste à declined-core : ne jamais réinstaller un récepteur plus ancien, garder l'époque du groupe dans un état signé. |
| **Interception d'une invitation** | Trois barrières : (1) le paquet de clés doit correspondre à l'empreinte du code (un intermédiaire réseau ne peut pas substituer ses clés) ; (2) si l'attaquant remplace le code entier par le sien, les **mots de vérification** diffèrent — étape obligatoire avant la demande d'ami ; (3) s'il utilise le vrai code avant l'invité : la preuve est liée à *son* identité, l'invitant voit une demande d'un inconnu dont les mots ne correspondent à ceux de personne, et l'invité légitime trouve le code « déjà utilisé ». Le code doit quand même être traité comme un secret. |
| **Détournement d'identité** (faire croire à Bob qu'il parle à Carole alors que c'est Alice) | La transcription signée contient l'identité et l'appareil de Bob ; la signature contient l'empreinte d'Alice et son certificat d'appareil ; `AD_session` lie tous les messages à cette transcription. |
| **Clés publiques piégées** | Points X25519 d'ordre faible refusés, clés ML-KEM validées, clés Ed25519 faibles refusées par `verify_strict`. |
| **Déni de service par messages faux** | Coût borné : ≤ 2000 dérivations par message faux en session (rien n'est gardé) ; en groupe l'étiquette est vérifiée avant tout travail ; en appel aucun état n'est créé avant une trame valide ; paramètres Argon2 bornés. |
| **Se remettre dans la liste des appareils** avec la clé d'identité | La liste est signée par la racine, que l'appareil retiré n'a jamais eue. Testé : liste signée par une autre racine, par l'identité, modifiée, réordonnée, plus ancienne. |
| **Prendre la place de l'appareil principal** en recopiant la vraie racine et la vraie liste (publiques) à côté d'un certificat volé | Refusé : l'appareil est vérifié avant la racine. Rien n'est rangé, aucun ordre n'est suivi. Trouvé par une relecture, testé. |
| **Rendre quelqu'un muet** par un effacement daté de loin | Une date à plus de dix minutes vaut « maintenant ». Testé. |
| **Bloquer le retrait** d'un appareil par une carte au numéro énorme | Une fois la racine épinglée, la carte n'est crue que de l'appareil principal lui-même, et la liste a son propre numéro, sous la signature de la racine. Testé. |
| **Faire valider une fausse racine par les mots** (ils n'en parlent pas) | La carte qui la porte est refusée et n'est jamais rangée, sans rien bloquer ; revérifier garde la vraie. Testé. |
| **Photographier le QR code d'ajout** | Un seul appareil accepté, mots différents, confirmation sur le PC avant tout envoi. Testé. |
| **Session en deux copies** (nouvel appareil, fichier de secours) | Ni l'un ni l'autre n'en contient. Testé en cherchant les secrets dans le coffre du nouvel appareil. |
| **Élargir un ordre signé** | Portée, destinataire, date et identifiants sont sous la signature (bail, révocation, effacement). Testé. |

## 15. Refaire les vérifications

Résultats du 2026-12-24, sur les versions exactes de `Cargo.lock`.

| Vérification | Commande | Résultat |
|---|---|---|
| Tests du chiffrement (sessions, groupes, appels, fichiers, coffre) | `cargo test -p declined-crypto` | 67 justes |
| Cas pièges Wycheproof : HKDF-SHA-512, ChaCha20-Poly1305, XChaCha20-Poly1305, X25519, Ed25519, signature ML-DSA-87 | voir l'en-tête de `crates/declined-crypto/tests/officiels.rs` | 1 480 justes, 0 faux |
| Cas pièges Wycheproof : ML-KEM-1024 et vérification ML-DSA-87 | tests `wycheproof` des bibliothèques `ml-kem` 0.3.8 et `ml-dsa` 0.1.3 | 821 justes, 0 faux |
| Un million d'échanges ML-KEM-1024 comparés à `libcrux-ml-kem` | test `accumulated_1024_1m` de `ml-kem` | identique |
| Espion sur le câble, le relais et les disques (sans HTTPS, exprès) | `cargo test -p declined-core --lib a_spy_on` | rien de lisible |

Non comptés : 67 cas sans objet (tailles que l'appli n'utilise pas, ou réponse laissée libre par le standard, dont 21 clés Ed25519 fabriquées par leur propriétaire).

**Failles publiques connues** (base OSV, 919 bibliothèques) : aucune dans les briques du §12. Trois méritent d'être dites :
- `libsqlite3-sys` 0.35 (RUSTSEC-2026-0459) : il faut déjà pouvoir écrire dans les fichiers de l'appli sur ce PC. Le contenu y est chiffré. La version corrigée attend une mise à jour du client Tor, qui impose la même version.
- `rsa` 0.9 (RUSTSEC-2023-0071) : présente à travers le client Tor, pas dans notre chiffrement.
- `heapless` 0.7 : dépendance de `postcard` ; les structures concernées ne sont pas utilisées par notre code.
