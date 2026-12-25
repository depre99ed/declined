English translation of [CRYPTO.md](../CRYPTO.md). The French original prevails.

# Declined — encryption (`crates/declined-crypto`)

Status: version 1.0.6, 2026-12-24. 73 tests pass (+ 1 slow test run separately, + the public cases in §15), `clippy -D warnings` is clean.
**Never audited by a third party** (neither this code nor the two post-quantum building blocks it uses): see §12 and §13.

## API changes relative to the contract

| Contract | Delivered | Why |
|---|---|---|
| `GroupSender::distribution() -> SenderKeyDistribution` | `GroupSender::distribution_for(&mut self, &IdentityKeyPair, recipient: &IdentityPublic) -> Result<SenderKeyDistribution>` | Each recipient receives an authentication key of their own (§5): this is what prevents one member from writing in place of another, including against a quantum computer. The distribution is therefore different for each recipient, and signed. |
| `GroupReceiver::from_distribution(&dist, &IdentityPublic)` | `GroupReceiver::from_distribution(&dist, sender: &IdentityPublic, me: &Fingerprint) -> Result<Self>` | Rejects a distribution prepared for someone else (otherwise that other person could forge). |
| `Vault::create(password) -> (Vault, VaultHeader)` | `-> Result<(Vault, VaultHeader)>`; `seal` returns `Vec<u8>`, `open` returns `Result`; `change_password(&self, new) -> Result<VaultHeader>` | Argon2 can fail (not enough memory). |
| `FrameCrypter::encrypt_frame(&[u8])` | `-> Result<Vec<u8>>`, `&mut self` | The counter can be exhausted (2⁴⁸ frames). |
| `LeaseGrant::issue/verify` | take `now: u64` (Unix seconds) | The library never reads the clock itself (no I/O). |
| `CallKey` | `CallKey::generate(generation)`, `::derive(secret, call_id, generation)`, `.advance()` | See §7. |
| `verification_words` | returns **10** words (the contract said ≥ 8) | See §3. |
| `Session::respond(…, first_message)` | unchanged, + `respond_with_ad(…, ad)` | `respond` assumes empty associated data for the first message. |

Additions: `kdf::{derive, mac}`, `secretbox::{seal, open}` (requested by declined-core), `DeviceList`, `DeviceKeyPair::rotate_prekey`, `Session::{handshake_id, handshake_id_of, is_handshake_message, skipped_len}`, `Vault::{create_with_params, change_password_with_params, blind_index}`, `backup::export_with_params`, `LeaseGrant::{renew, supersedes, seal, open}`, `LeaseRevocation::applies_to`, `WipeScope`, `Invite::{new, try_encode, verify_bundle, request_proof, verify_request, id, is_expired}`, `release::{hash_build, BuildHasher, embedded_public_key, verify_official}`, `file::{chunk_hash, file_root, chunk_count}`, `IdentityKeyPair::{sign_with_context, to_secret_bytes, from_secret_bytes}`, `to_bytes`/`from_bytes` on public objects.

---

## 1. In short (for non-specialists)

- **Two locks on every door.** Each key exchange uses both a proven classical method (X25519) and a method designed to resist quantum computers (ML-KEM-1024, NIST standard FIPS 203). Each signature uses both Ed25519 and ML-DSA-87 (FIPS 204). To read content or forge an identity signature, **both** must be broken. (The iroh transport is classical only: it protects metadata, not content; see `THREAT-MODEL.md` §4.) If the post-quantum method, still young, turned out to be flawed, the classical one holds; if a quantum computer breaks the classical one, the post-quantum one holds.
- **Someone who records everything today to decrypt it in twenty years** ("harvest now, decrypt later") will not manage it with a quantum computer: the confidentiality of everything in transit rests on the hybrid.
- **One key per message.** Keys move forward like a ratchet: yesterday's key is destroyed, so a PC stolen today does not reopen yesterday's messages; and as soon as the conversation goes back and forth once, new keys are negotiated, so a key thief loses access.
- **The verification words** (10 French words) prove that nobody has slipped in between you and your friend. This is the only step that depends on you: really compare them, by voice.
- **On disk**, everything is encrypted with a key derived from your password by a deliberately heavy computation (Argon2id, 256 MB of memory): trying billions of passwords is very expensive.
- **The lease**: your messages kept at a friend's are locked with a key that you lend them for a limited time. Panic or prolonged absence: their app destroys the key, and your messages become unreadable on their side.
- **What encryption cannot do**: prevent a friend from photographing their screen, copying a message, or using a modified app that keeps the lease key. Prevent spyware installed on your unlocked PC from reading what you read. See `THREAT-MODEL.md`.
- **No home-made recipe.** The algorithms come from recognized public libraries; this code assembles them. But the assembly and the two post-quantum building blocks **have not been audited by an independent firm**. "Unbreakable" cannot be promised; "the strongest we know how to do today, stated honestly" can.

---

## 2. Primitives and conventions

| Role | Choice | Level |
|---|---|---|
| Hybrid KEM | X25519 + ML-KEM-1024, combined with SHA3-256 | classical ~128 bits; PQ category 5 |
| Hybrid signature | Ed25519 + ML-DSA-87 (both mandatory) | classical ~128 bits; PQ category 5 |
| AEAD (messages, files, disk) | XChaCha20-Poly1305, 256-bit keys, 192-bit nonce | 256 bits (128 against Grover) |
| AEAD (call frames) | ChaCha20-Poly1305, 96-bit nonce = sender ‖ counter | same |
| KDF | HKDF-SHA-512 | |
| Hashing | SHA3-256 / SHA3-512 (transcripts, fingerprints, combiner), BLAKE3 (files, group tags, builds) | |
| Password | Argon2id | 256 MiB, t = 3, p = 4 by default |
| Randomness | `getrandom` (Windows: `ProcessPrng`); the program stops if unavailable | |

Why XChaCha20-Poly1305 rather than AES-256-GCM: 192-bit nonce (random draws with no collision risk for the vault), constant time without depending on hardware instructions, no practical limit of 2³² messages per key. Why "short" ChaCha20-Poly1305 for calls: counter nonce, 8 header bytes saved per frame.

**Domain separation.** Every derivation carries a label `Declined/v1/<usage>`:

- `hash256(label, morceaux)` = SHA3-256( len32(label) ‖ label ‖ for each piece: len64 ‖ piece ). Same for `hash512`.
- `kdf(label, clé, morceaux)` = HKDF-SHA-512( salt = key, IKM = Σ(len64 ‖ piece), info = label ).
- Length prefixes make the encoding injective: (`"ab"`,`"c"`) ≠ (`"a"`,`"bc"`) (tested).

Labels used: `sig`, `fingerprint`, `kem`, `pqxdh/transcript`, `pqxdh/master`, `pqxdh/cert`, `pqxdh/transcript2`, `pqxdh/root`, `session/ad`, `session/msg-ad`, `handshake/id`, `ratchet/root`, `ratchet/chain`, `ratchet/msg`, `group/chain`, `group/msg`, `group/auth`, `group/msg-ad`, `group/auth-input`, `group/commit-chain`, `group/commit-auth`, `file/key`, `file/root` (BLAKE3), `call/key`, `call/advance`, `call/sender`, `vault/kek`, `vault/kek-usb`, `vault/duress`, `vault/child`, `vault/row`, `vault/index`, `backup/key`, `lease/commit`, `words/input`, `words/salt`, `invite/checksum`, `invite/id`, `invite/proof`, `invite/payload`, `device-list/entry`, `release/build` (BLAKE3), `release/update`, `ext/derive/*`, `ext/mac/*`, `ext/secretbox/*`.
Signature contexts: `app`, `app/<étiquette>`, `device-cert`, `prekey`, `device-list`, `pqxdh/init`, `group/sender-key`, `lease/grant`, `lease/revoke`, `wipe-order`, `release`.

**Secrets in memory.** Type `Secret<N>`: erased on drop (`zeroize`), never displayed, compared in constant time (`subtle`). Private keys are stored as seeds (32 or 64 bytes) and re-expanded when used; the libraries erase their expanded states. Integers are little-endian unless stated otherwise.

### 2.1 Hybrid signature (`sig`)

- Secret key: Ed25519 seed (32) + ML-DSA seed ξ (32). Public key: `Ed25519 (32) ‖ ML-DSA-87 (2592)` = **2624 bytes**. Signature: `Ed25519 (64) ‖ ML-DSA-87 (4627)` = **4691 bytes**.
- Message signed by both halves: `M* = SHA3-512("Declined/v1/sig" ; contexte ; empreinte de la clé hybride ; message)`.
  - the context separates usages (a profile signature cannot serve as a wipe order);
  - the fingerprint binds each half to the pair: an Ed25519 half cannot be reused under another hybrid key (tested).
- Ed25519: RFC 8032, strict verification (`verify_strict`: rejects low-order keys and non-canonical encodings). ML-DSA: "hedged" variant (32 bytes of fresh randomness), FIPS 204 context string = `Declined/v1`.
- Verification: both halves are always computed, then `ET`; a single `InvalidSignature` error, without saying which one failed.

### 2.2 Hybrid KEM (`kem`)

- Public key: `X25519 (32) ‖ ML-KEM-1024 (1568)` = **1600 bytes**. Ciphertext: `X25519 éphémère (32) ‖ chiffré ML-KEM (1568)` = **1600 bytes**. Secret: 32 bytes.
- Combiner:
  `ss = SHA3-256("Declined/v1/kem" ; ss_mlkem ; ss_x25519 ; ct_x25519 ; ct_mlkem ; pk_x25519 ; pk_mlkem ; contexte)`.
  X-Wing (X25519 + ML-KEM-768) omits `ct_mlkem` and `pk_mlkem` by relying on a property of ML-KEM; here everything is hashed (the generic combiner of Giacon-Heuer-Poettering): negligible cost, no additional assumption about ML-KEM.
- Checks: ML-KEM encapsulation key validated (modulus check, FIPS 203 §7.2); all-zero X25519 secret rejected (low-order points); ML-KEM with implicit rejection.
- `contexte`: `pqxdh/device`, `pqxdh/prekey`, `ratchet` or `order` (§9) — a ciphertext produced for one usage does not give the same secret in another.

---

## 3. Identity, devices, verification words

- **Identity** (`IdentityKeyPair`): long-term hybrid signing key. **Fingerprint** = `hash256("fingerprint"; pk_ed ; pk_mldsa)`, 32 bytes; short display `xxxx-xxxx-xxxx-xxxx` (8 bytes, for the interface only).
- **Device** (`DeviceKeyPair`): iroh `node_id` (32) + device hybrid KEM key + signed KEM prekeys (the current one + 2 old ones kept after rotation).
- **`DeviceCert`** (6420 bytes): `version(1) ‖ empreinte(32) ‖ node_id(32) ‖ KEM(1600) ‖ signature d'appareil(64) ‖ signature(4691)`, context `device-cert`. Binds the iroh network endpoint to the identity **in both directions**: the identity signs the device, and the device's iroh key (Ed25519) signs the identity and the KEM key. Without this second signature, someone could certify another person's device as their own. The network additionally checks that the QUIC connection really comes from this `node_id`.
- **`PrekeyBundle`** (15 340 bytes): `version ‖ identité(2624) ‖ DeviceCert(6420) ‖ prekey_id(4) ‖ pré-clé(1600) ‖ signature(4691)`, context `prekey` over `version ‖ empreinte ‖ node_id ‖ prekey_id ‖ pré-clé`.
- **Root** (`RootKeyPair`, since 1.1.0): a second hybrid signing pair, created when a device is first added, kept by the main device and in the backup file. It signs nothing but the device list.
- **`DeviceList`**: `version(1) ‖ fingerprint(32) ‖ number(8) ‖ count(1) ‖ certificates ‖ signature`, signed by the **root** (context `device-list`, over the fingerprint, the number and `hash256("device-list/entry")` of each certificate, in order: the main device first). Five devices at most, no duplicates. Reject any number ≤ the last accepted one. Until 1.0.6 it was meant to be signed by the identity: shared with added devices, that key would have let a stolen phone put itself back on the list.
- **Certifying a new device**: it sends a `CertRequest` (its public keys and its network key's consent); its secrets never leave it.
- No one-time prekeys: without a server, nobody can guarantee that a prekey is handed out only once. Consequences and countermeasures in §4.4.

### Verification words

`verification_words((identité A, appareil A), (identité B, appareil B))`:
1. `lo, hi` = the two pairs (fingerprint, device `node_id`), sorted; `x = hash256("words/input"; lo ; hi)`;
2. `y = Argon2id(x, sel = hash256("words/salt"), m = 32 Mio, t = 2, p = 1, 16 octets)`;
3. the first 110 bits of `y`, in 11-bit slices (big-endian) → **10 words** from the official French BIP39 list.

Why 10 words and a slow derivation: a man-in-the-middle attacker who knows both fingerprints in advance can search for two fake identities that give the same words on both sides (collision attack: square root of the space). With 8 words and a plain hash: ~2⁴⁴ attempts, a few core-years, within reach of a motivated adversary. With 10 words: ~2⁵⁵ attempts, each costing a 32 MiB Argon2id derivation: out of reach. Cost for the user: a few tens of milliseconds (order of magnitude, not precisely measured), once per friend.

The device is part of the computation: if someone steals an identity and uses it from their own PC, the words displayed at the friend's are no longer the ones the real person sees. With identities alone, re-verification after a key change always succeeded. Added devices are not part of the computation: the list signed by the root is what authorises them.

### Adding a device (`link`)

No new building block: an ordinary session (§4) between two **throw-away** identities.

```
QR    = "DCLA" ‖ base32(version ‖ throw-away identity fingerprint ‖ ephemeral node_id ‖ secret(32) ‖ expiry ‖ addresses ‖ checksum)
AD    = kdf("link/ad", secret, [QR contents])            # associated data of EVERY message
words = 3 × 11 bits of hash256("words/link"; secret ; PC fingerprint ; phone fingerprint ; handshake_id)
```

- The phone checks that the keys it receives match the QR fingerprint: nobody can answer in place of the screen. Without the secret no message opens, and the code is not used up.
- The PC accepts **one** first message, before expiry. Someone who photographed the QR code may arrive first, but the real phone then shows no words, and the person refuses. Three words (33 bits) are enough because there is a single attempt and the thief has no words to imitate (the real phone has no session).
- Safety therefore rests on one gesture: looking at the other screen. The interface asks for it before anything is sent.

The list (`wordlist.rs`) is the one from `bitcoin/bips` (BIP-0039, MIT license), checked by its SHA-256 in the tests. It is in decomposed Unicode (NFKD: "é" = `e` + combining accent): the interface can display it as is; for any text comparison, normalize.

---

## 4. Session between two devices (`session`)

### 4.1 Asynchronous establishment (PQXDH-style, entirely with hybrid KEM)

Alice (identity `IK_A`, device `D_A`) has Bob's `PrekeyBundle` (device key `DK_B`, signed prekey `SPK_B`). Bob may be offline.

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

- Bob redoes the computation with his secret keys, opens the box, verifies `DeviceCert_A` and then `σ`.
- **Authentication of Bob**: implicit (it requires the secret keys of `DK_B` and `SPK_B`, the latter signed by Bob's identity) — hybrid, hence post-quantum too (Signal's PQXDH authenticates only classically).
- **Authentication of Alice**: hybrid signature over the transcript, which contains Bob's identity and keys (no reuse towards another recipient). The signature is **inside** the encrypted box: the relay or the mailbox do not see who is writing.
- `k_hs` is used only once (derived from two fresh encapsulations): the zero nonce is safe.
- Handshake identifier: `hash256("handshake/id"; ct_dev ; ct_pre)[..16]`.

### 4.2 Hybrid KEM ratchet

One "epoch" per speaking turn (Alice: even epochs, Bob: odd). At each change of direction, whoever takes the turn:

```
(ct, ss) = Encap(dernière clé de ratchet du pair, contexte "ratchet")
nouvelle paire KEM (pk annoncée dans l'en-tête)
(racine', chaîne) = kdf("ratchet/root", sel = racine, [ss ; ct ‖ pk])
```

The recipient decapsulates with their current ratchet key, **then destroys it**. Each step therefore mixes a brand-new X25519 secret **and** a brand-new ML-KEM-1024 secret into the root: forward secrecy and post-compromise security, both hybrid. It is the Double Ratchet with the Diffie-Hellman step replaced by a hybrid KEM step (a simplified variant of Signal's Triple Ratchet/SPQR: instead of splitting an ML-KEM key across several messages, we pay 3.2 KB per message).

Between two steps, a hash chain: `clé_msg (56 o) = kdf("ratchet/msg", chaîne)`, `chaîne' = kdf("ratchet/chain", chaîne)`. The 56 bytes = XChaCha20 key (32) + nonce (24), used only once.

Message: `AD = hash256("session/msg-ad"; AD_session ; en-tête ; ad de l'appelant)`; plaintext padded (ISO 7816-4) to 1, 4, 16 or 64 KiB, then in steps of 32 KiB: an "ok", a reaction, a read receipt and a sentence of a thousand letters have the same encrypted size.

### 4.3 Formats

```
message normal   : 01 ‖ 02 ‖ repère de session(8) ‖ en-tête ‖ chiffré
premier(s) msg   : 01 ‖ 01 ‖ prekey_id(4) ‖ ct_dev(1600) ‖ ct_pre(1600) ‖ len(4) ‖ boîte(15351) ‖ en-tête ‖ chiffré
en-tête          : époque(4) ‖ n(4) ‖ pn(4) ‖ [si époque > 0 : ct(1600) ‖ pk(1600)]
chiffré          : XChaCha20-Poly1305(texte bourré) ‖ étiquette(16)
```

Sizes: handshake 18 561 bytes (repeated in every message from Alice until Bob has replied, so that any of them can arrive first); afterwards 2 + 8 + 12 + 3200 + 16 = **3238 bytes of overhead per message** (+ padding). A short message therefore always weighs 4 262 bytes; this is also the size of a fake message (`../FANTOME.md` §3).

### 4.4 Reordering, replay, bounds

- Out-of-order messages: skipped keys are kept, at most **2000** (`MAX_SKIP`), with a maximum jump of 2000 at once; beyond that, `TooManySkipped`. The oldest are forgotten first.
- Replay: a message key is used only once → `Replay`.
- Transactional decryption: everything is done on a copy of the state, committed only if the AEAD succeeds. A fake message changes nothing (tested position by position).
- **Replay of the first message** (no one-time prekeys): replaying an old first message to `Session::respond` recreates an identical session. **declined-core must** remember the `handshake_id` values seen for as long as the corresponding prekey exists (3 rotations) and reject duplicates (`Session::handshake_id_of` before responding).
- **Save the session after every successful `encrypt`/`decrypt`**, before sending or displaying. Restoring an old session state = reusing message keys (two plaintexts under the same key and the same nonce). See §13.
- Crossed openings (Alice and Bob write to each other first at the same time): two sessions are born; both remain usable for receiving (the 8-byte marker at the start of each message designates the right one, another one is never tried); the last one used to receive is used to send, so both sides converge. An unreadable session erases none: a new one is opened alongside.
- Rotate the prekey (`rotate_prekey`) about every week.

---

## 5. Groups (`group`)

> **Not used in V1.** Servers and groups encrypt each message separately for each recipient (50 at most) and sign every operation. This module is kept, tested, for future large servers.

One `GroupSender` per (member, `group_id`, epoch):

- `chaîne` (32 random bytes), `key_id` (8 random bytes), `auth_maître` (32 random bytes, never leaves the sender).
- For each recipient R: `auth_R = kdf("group/auth", auth_maître, [empreinte_R])`.
- `SenderKeyDistribution` for R (to be sent **through the encrypted session with R**, never otherwise): `group_id, époque, key_id, émetteur, destinataire, itération, chaîne, auth_R`, signed by the sender's identity (context `group/sender-key`, over the public fields + `hash256(chaîne)` + `hash256(auth_R)`).

Message:

```
en-tête  = 01 ‖ group_id(16) ‖ époque(8) ‖ key_id(8) ‖ itération(4)                    # 37 octets
clé_msg  = kdf("group/msg", chaîne) ; chaîne' = kdf("group/chain", chaîne)
AD       = hash256("group/msg-ad"; en-tête ; ad)
chiffré  = XChaCha20-Poly1305(clé_msg, AD, texte bourré)
d        = hash256("group/auth-input"; en-tête ; AD ; chiffré)
tag_R    = BLAKE3-à-clé(auth_R, d)[..16]            pour chaque destinataire
message  = en-tête ‖ nombre(1) ‖ tag_1 … tag_n ‖ chiffré
```

The recipient first checks that one of the tags is theirs (constant time), and only then advances the chain.

**Why per-recipient tags rather than one signature per message.** The contract suggested an Ed25519 key per epoch, certified by the identity. Problem: it would be the only non-hybrid protection in the system — a group member with a quantum computer could write in another's name. One ML-DSA-87 signature per message would cost 4.7 KB. Symmetric tags cost 16 bytes per member (≤ 304 bytes at 20), are unaffected by quantum computing, and a member M cannot forge a message from Alice to Bob: M would need `auth_Bob`, known to Alice and Bob only (tested: 4 forgery attempts). Accepted trade-off: Bob cannot *prove to a third party* that Alice wrote a message (this is also a form of plausible deniability).

- **Forward secrecy**: one key per message, one-way chain. A member who joins during an epoch receives the chain at its current position: they do not read the past (tested).
- **Leaving / removal**: each remaining member creates a new `GroupSender` (epoch + 1, everything random) and distributes it only to those remaining. The removed member can deduce nothing (tested).
- **No going back**: a receiver accepts only its exact epoch (`WrongEpoch` otherwise). declined-core must never replace a receiver with another of a lower epoch, and must hold the group's current epoch in its state signed by the administrators.
- Skipped messages: 2000 at most per sender; replay rejected.
- Limitation: no post-compromise security *within* an epoch (if a sender's chain leaks, the rest of the epoch is readable). Countermeasure: change epoch regularly (e.g. every week), which the protocol allows at low cost with 20 members.

---

## 6. Files (`file`)

- `FileKey`: 32 random bytes, **one key per file**, sent in the message that announces the file. Working key: `kdf("file/key", FileKey, [file_id])`.
- Blocks of `CHUNK_SIZE` = 1 MiB. Block *i*: XChaCha20-Poly1305 with
  `nonce = "DeclFile"(8) ‖ i (8, gros-boutiste) ‖ dernier(1) ‖ 0×7`, `AD = file_id(16) ‖ i(8) ‖ dernier(1)` → `bloc + 16` bytes.
- STREAM construction: the index and the "last" flag are bound to each block. Block moved, duplicated, end truncated, end extended: rejected (tested). Each block decrypts on its own (resume, out-of-order download). Deterministic sealing (re-sealing a block on resume gives the same bytes, with no risk since the key serves only this file).
- Canonical splitting: all blocks except the last are full; an empty file = one empty block marked last.
- Integrity before decryption: `chunk_hash` = BLAKE3 of the encrypted block; `file_root(taille, empreintes)` = BLAKE3 (derivation mode `Declined/v1/file/root`) of `taille ‖ nombre ‖ empreintes`. The manifest (size, hashes or root) travels in the encrypted message: a peer serving a bad block is exposed without decrypting anything.

## 7. Calls (`call`)

```
trame = id_clé(1) ‖ émetteur(4) ‖ compteur(6) ‖ ChaCha20-Poly1305(trame claire) ‖ étiquette(16)     # +27 octets
clé_émetteur = kdf("call/sender", secret_appel, [génération ; émetteur])
nonce (12)   = émetteur(4) ‖ compteur(8) ;  AD = les 11 octets d'en-tête
```

- `CallKey::generate(génération)`: random secret, sent to participants through the sessions (or the room). `CallKey::derive(secret_partagé, call_id, génération)` if the secret comes from elsewhere.
- A participant **joins**: everyone moves to `clé.advance()` (one-way: the newcomer does not read what came before). **Leaves**: a new random key is distributed to those remaining (the one leaving cannot compute it). `id_clé` = generation mod 256; keep the old `FrameCrypter` for a few seconds during the switch.
- Anti-replay: sliding window of 1024 frames per sender; my own frames mirrored back to me are rejected.
- 48-bit counter, random start over 40 bits (safety net). **Rule**: only one `FrameCrypter` per (key, sender number); a participant who restarts the app is a departure + an arrival, hence a new key.
- Measured throughput: ~294 000 frames of 1200 bytes encrypted **and** decrypted per second per core (release); the target was 2000.

## 8. Vault and backup file (`vault`)

- `KEK = kdf("vault/kek", Argon2id(mot de passe, sel 32 o, m, t, p), [en-tête])`; random master key (32 bytes) sealed with XChaCha20-Poly1305 (random nonce, AD = header).
- Header (126 bytes): `"DECLVLT1" ‖ version(1) ‖ m(4) ‖ t(4) ‖ p(4) ‖ clé USB ?(1) ‖ sel(32) ‖ nonce(24) ‖ clé scellée(32) ‖ étiquette(16)`. The parameters are authenticated; accepted bounds: 8 MiB ≤ m ≤ 4 GiB, t ≤ 64, p ≤ 64 (neither weakening nor denial of service through a tampered header).
- Default: **m = 256 MiB, t = 3, p = 4** (≈ 0.3 s measured here in release; the 8 MiB floor exists only for tests).
- Row: `sous-clé = kdf("vault/row", maîtresse, [usage])`; `nonce(24 aléatoire) ‖ chiffré ‖ étiquette(16)`; `AD = len ‖ usage ‖ len ‖ id_ligne`. An encrypted row copied elsewhere (another table, another row) does not open (tested).
- `blind_index(usage, valeur)`: keyed BLAKE3, to look up a row without storing the value in cleartext.
- **USB key** (optional): `KEK = kdf("vault/kek-usb", Argon2id(mot de passe), [clé USB 32 o, en-tête])`. The header flag is authenticated: clearing it opens nothing (tested). Without the key, guessing the password is useless, even on a copy of the disk.
- **Duress password** (`duress`): file `vault.alt` = `serrure (136) ‖ KEM hybride (1600) ‖ paquet scellé, complété à un multiple de 2 Mio`. The stretched password (same Argon2id and same salt as the real one: a single computation, hence the same response time) opens the lock, which contains the seeds of a KEM; the app seals signed wipe orders to its public key, without knowing the password. The package contains no vault or session key. When the feature is not used, the lock is made with a random key: same format, same size, impossible to distinguish.
- **Derived vaults** (separate identities): `maîtresse' = kdf("vault/child", maîtresse, [nom])`.
- Password change: only the header changes (same salt, new KEK; the salt stays because the duress password depends on it). **Overwrite the old header**: as long as it exists, the old password still opens the vault.
- **Backup file**: `"DECLBKP1" ‖ version(1) ‖ m ‖ t ‖ p ‖ sel(32) ‖ nonce(24) ‖ chiffré ‖ étiquette(16)`, key `kdf("backup/key", Argon2id(2ᵉ mot de passe), [en-tête])`, AD = header. Held in memory: for gigabytes of messages, split with `file`.
- The password is taken as is in UTF-8 (no Unicode normalization): the interface must avoid characters typed differently depending on the keyboard, or normalize to NFC before calling.

## 9. Lease, revocation, wipe order (`lease`)

- `LeaseKey` = identifier (16) + key (32). Sealing of a stored message: XChaCha20-Poly1305, random nonce, `AD = "lease" ‖ id_bail ‖ len ‖ id_message`.
- `LeaseGrant`: signed `(clé, émetteur, destinataire, seq, émis, échéance)` (`lease/grant`, over a commitment `hash256(id ; clé)` rather than the key). `renew` keeps identifier and key, increments `seq`. `verify(émetteur, now)`; `open/seal(…, now)` refuse after expiry; `supersedes` to accept only a genuine renewal.
- `LeaseRevocation`: signed (`lease/revoke`), targets one lease or all of the issuer's leases.
- `WipeOrder` (panic button): signed (`wipe-order`): author, recipient (or all), scope (`Everything` / `Conversation(id)`), date, identifier. Meaning: "erase what comes from me, dated no later than `issued_at`" — replaying it later erases nothing more recent. No one other than the author can produce one (tested: fake sender, change of scope, of date, of recipient).
- Responsibility of declined-core: destroy the key at expiry (at startup and periodically), remember the latest time seen to resist a clock rollback, apply orders without confirmation.
- What the lease really guarantees: see `THREAT-MODEL.md` §5.

**Order prepared in advance (`order`).** The orders of the duress password may wait for months, whereas a prekey disappears after a few weeks. They are therefore sealed to the durable KEM key of the targeted device: `1 ‖ 3 ‖ chiffré KEM (1600) ‖ XChaCha20-Poly1305(bourrage)`, context `order`. No forward secrecy: the content is a signed order, with no secret. The envelope does not prove the sender; the hybrid signature of the order does, and nothing other than a wipe order is accepted through this path.

## 10. Official releases (`release`)

- `generate_keypair()`, `sign(&clé, &empreinte)`, `verify(&clé_publique, &empreinte, &signature)`: hybrid signature, context `release`. `hash_build` = BLAKE3 (derivation `Declined/v1/release/build`).
- Embedded official public key: `crates/declined-crypto/release-key.pub` (2624 bytes). Its secret half is held by the publisher, outside the repository. It is currently stored on the PC that builds releases, not on an isolated machine: theft of that PC would allow a fake release to be signed. Tool: `cargo run -p declined-crypto --example release_tool -- keygen <dossier> | sign <secret> <fichier> | verify <pub> <fichier>` (tested end to end).
- Actual reach: proves that an installer or an update comes from the publisher. Does **not** prove that a remote peer is running this binary (it can present the public hash and signature of the real binary while running something else). Blocking "unofficial versions" stops naive modifications, not an expert.

## 11. Invitations (`invite`), utilities

```
contenu = version(1) ‖ type(1) ‖ empreinte(32) ‖ node_id(32) ‖ secret(16) ‖ échéance(8) ‖ usages(2)
          ‖ [serveur : id(16)] ‖ nb_relais(1) ‖ (len(1) ‖ URL)*
code    = "dcl1" ‖ base32-minuscule(contenu ‖ somme(4))     somme = hash256("invite/checksum"; contenu)[..4]
```

- ~217 characters with one relay; case-insensitive, spaces/hyphens/line breaks ignored; any typo detected (tested character by character).
- `verify_bundle`: the retrieved key bundle must be valid **and** match the code's fingerprint and `node_id`.
- `request_proof(demandeur)` = `kdf("invite/proof", secret, [empreinte_invitant ; empreinte_demandeur ; hash256(contenu)])`: proves possession of the code, bound to the requester's identity (cannot be copied by someone else) and to the code's conditions.
- `kdf::derive(label, ikm)`, `kdf::mac(clé, label, msg)` (HKDF-SHA-512, labels `ext/…`), `secretbox::seal/open` (XChaCha20-Poly1305, random nonce, key derived per label), `random_id()`, `ct_eq`.
- `work`: proof of work for a relay open to everyone. `défi = kdf::mac(relay secret, "public-work", relay ‖ device ‖ time ‖ bits)`. Answer: a `nonce` such that `Argon2id(nonce, salt = défi, 16 MiB, t = 1)` starts with `bits` zeros, then a seal such that `hash256("work/seal"; défi ‖ nonce ‖ seal)` starts with 16 zeros. The seal is checked in 0.4 µs, before Argon2id (12 ms). It is not a secret, only a cost.

---

## 12. Libraries: versions and maturity

| Crate | Version | Role | Maturity / audit (state known as of 2026-12-21) |
|---|---|---|---|
| `ml-kem` (RustCrypto) | 0.3.8 | ML-KEM-1024 | **Never independently audited** (stated in its README). Pure Rust, NIST vectors in its tests. Version 0.x. |
| `ml-dsa` (RustCrypto) | 0.1.3 | ML-DSA-87 | **Never independently audited** (README). Version 0.1: the youngest building block of the lot. |
| `x25519-dalek` | 3.0.0 | X25519 | dalek lineage, very widely used; historical audits of earlier versions; a large part of `curve25519-dalek` 4.1.3 has been formally verified (Verus). 3.0 is recent. |
| `ed25519-dalek` | 3.0.0 | Ed25519 | Same; `verify_strict` used. |
| `chacha20poly1305` | 0.11.0 | AEAD | NCC Group audit (earlier version), with no significant finding. |
| `argon2` | 0.6.0 | Argon2id | RustCrypto, no known dedicated audit. |
| `hkdf` 0.13.0, `sha2` 0.11.3, `sha3` 0.12.0 | | KDF, hashing | RustCrypto, very widely used, no known dedicated audit of these versions. |
| `blake3` | 1.8.9 | hashing | The authors' reference implementation. |
| `zeroize` 1.9.2, `subtle` 2.6.1 | | erasure, constant time | De facto standards. |
| `getrandom` | 0.4.4 | system randomness | De facto standard. |
| `serde` 1.0.230, `thiserror` 2.0.21 | | serialization, errors | |

Enabled features: `ml-kem/hazmat` (only for `encapsulate_deterministic`, called with 32 bytes of fresh randomness — which is exactly what the randomized version does — and for the deterministic tests).

**Why not `libcrux`** (formally verified ML-KEM): the ePrint paper 2026/192 ("Verification Theatre") reports specification errors in its proofs (I rely on its abstract, I have not reread it in detail), so "formally verified" is not equivalent to an audit. Between two unaudited building blocks, I took the one from the ecosystem already used everywhere else in the project, relying on the fact that **the hybrid covers a failure of the post-quantum block** (X25519 holds). To be re-evaluated before a version 1.0; the change would be local to `kem.rs`.

Known-answer vectors verified in our tests: Ed25519 (RFC 8032 §7.1), X25519 (RFC 7748 §6.1), XChaCha20-Poly1305 (draft-irtf-cfrg-xchacha A.3.1), SHA3-256/512 (empty string), BLAKE3 (empty string), HKDF-SHA-512 (cross-check), ML-DSA (our FIPS 204 formatting cross-checked against the library's deterministic signature), BIP39 list (SHA-256 of the official file). ML-KEM: no NIST vector replayed here (the crate's tests do it); we test determinism and key validation.

## 13. Known limitations

1. **No external audit**, neither of this code nor of `ml-kem`/`ml-dsa`. This is the main risk.
2. **Side channels**: the libraries aim for constant time, with no guarantee against a local attacker who measures finely (cache, power consumption). Our code branches on secrets only in unpadding, after authentication.
3. **Memory**: keys are erased on drop, but not the plaintext copies (padding buffers, `Vec`s returned to the caller), nor whatever the system may have written to the swap file or a memory dump. No page locking (`VirtualLock`) — forbidden by `forbid(unsafe_code)`; to be done on the app side if wanted.
4. **Restoring an old session state** (restored vault backup, crash between encryption and write): reuse of message keys. declined-core must write the state before sending, and after restoring a backup, open new sessions rather than reuse the old ones.
5. **No plausible deniability at session opening**: Alice signs the transcript (which names Bob). Bob therefore holds proof that Alice opened a session with him (not of the message contents). Deliberate choice: without a signature, there is no immediate authentication of an asynchronous first message with KEMs.
6. **First messages** (before the first reply): protected by Bob's device key and prekey only. If these two secrets leak before the prekey is rotated/destroyed (≈ 3 weeks), these recorded first messages become readable. From the first reply on, the ratchet takes over.
7. **Weight**: 3.2 KB per message one-to-one, 18.6 KB for the first ones. Acceptable peer to peer; can be optimized later (SPQR-style splitting).
8. **Groups**: no post-compromise security within an epoch; no transferable proof of authorship; a malicious sender can send different content to different members (as in any sender-key system).
9. **Metadata in headers**: epoch and message numbers, size to within the padding step (1, 4, 16, 64 KiB, then steps of 32 KiB), number of recipients of a group message are in cleartext under the iroh transport (itself encrypted) and in the mailbox (to be wrapped with `secretbox`).
10. **Clock**: leases and expiry dates depend on the local time supplied by the caller.
11. **Several devices**: the identity key is shared. A device stolen while unlocked can sign server operations in its owner's name, which an accomplice would relay, and can fool new contacts. What tells the main device from someone who stole the identity key is its network key, Ed25519 only: a thief who **also** had a quantum computer could get a false root pinned by a friend who has none yet.
12. **Publishing key** kept on a connected PC, without dedicated hardware (§10); remote attestation impossible (§10).
13. `Invite::encode()` panics if there are more than 4 relays or a URL > 255 bytes (`try_encode` for free-form input).

---

## 14. Adversarial review

| Attack | What happens |
|---|---|
| **KCI** (my keys are stolen; can someone impersonate *someone else* to me?) | No. Impersonating Bob to Alice requires the secrets of `DK_B` and `SPK_B` (decapsulation), not Alice's. Impersonating Alice to Bob requires Alice's signing key. Alice's stolen keys allow impersonating Alice (unavoidable), nothing else. |
| **Message replay** | Single-use message key; `Replay` in session, in group, in call (window of 1024). Tested. |
| **Replay of the first message** | Not blocked by the library alone (no one-time prekey): `handshake_id` to be remembered on the declined-core side (§4.4). Without this: an old first message reappears as "new"; the attacker learns nothing and cannot write what comes next. |
| **Downgrade to a single hybrid half** | Impossible by construction: no field negotiates an algorithm, fixed sizes, a single version (`01`), both signatures are required, both KEM secrets always go into the combiner. Tested: damaging one half or the other causes failure; a valid half grafted from another key fails. A future version 2 will have to appear in the signed transcript. |
| **Nonce reuse** | Messages: derived key + nonce, single use. Files: nonce = (index, last) under a key specific to the file. Calls: nonce = (sender, counter) under one key per (generation, sender); residual risk if the caller creates two encryptors for the same key and the same number (rule in §7 + random start). Vault, leases, `secretbox`: random 192-bit nonce. Handshake: single-use key. Residual risk: restored session state (§13.4). |
| **Key confusion between usages** | Label `Declined/v1/<usage>` in every KDF and every hash; context in every signature and every encapsulation; per-table subkeys in the vault; AD binding (usage, row), (file, index), (session, header). Tested: an `app` signature rejected as a release signature, a vault row cannot be moved, `derive` ≠ `mac`. |
| **Forgery by a group member** | They lack the authentication key of the targeted recipient; a distribution replayed to another recipient is rejected (signed recipient field + `me` check); a distribution in someone else's name is rejected (fingerprint + signature). Tested. |
| **Return to an old epoch** | Receivers accept only their exact epoch; new epochs are random (nothing can be deduced from an old one). Left to declined-core: never reinstall an older receiver, keep the group's epoch in a signed state. |
| **Interception of an invitation** | Three barriers: (1) the key bundle must match the code's fingerprint (a network intermediary cannot substitute their own keys); (2) if the attacker replaces the whole code with their own, the **verification words** differ — a mandatory step before the friend request; (3) if they use the real code before the invitee: the proof is bound to *their* identity, the inviter sees a request from a stranger whose words match nobody's, and the legitimate invitee finds the code "already used". The code must still be treated as a secret. |
| **Identity misbinding** (making Bob believe he is talking to Carol when it is Alice) | The signed transcript contains Bob's identity and device; the signature contains Alice's fingerprint and her device certificate; `AD_session` binds all messages to this transcript. |
| **Getting back on the device list** with the identity key | The list is signed by the root, which a removed device never had. Tested: list signed by another root, by the identity, edited, reordered, older. |
| **Taking the main device's place** by copying the real root and list (both public) next to a stolen certificate | Refused: the device is checked before the root. Nothing is stored, no order is followed. Found by a review, tested. |
| **Silencing someone** with a wipe order dated far ahead | A date more than ten minutes ahead counts as "now". Tested. |
| **Blocking a removal** with a card carrying a huge revision | Once the root is pinned, the card is believed only from the main device itself, and the list has its own number, under the root signature. Tested. |
| **Having a false root approved through the words** (which do not cover it) | The card carrying it is refused and never stored; re-verifying keeps the real one. Tested. |
| **Photographing the QR code** | One device accepted, different words, confirmation on the PC before anything is sent. Tested. |
| **A session in two copies** (new device, backup file) | Neither contains one. Tested by searching the new device's vault for the secrets. |
| **Booby-trapped public keys** | Low-order X25519 points rejected, ML-KEM keys validated, weak Ed25519 keys rejected by `verify_strict`. |
| **Denial of service through fake messages** | Bounded cost: ≤ 2000 derivations per fake message in a session (nothing is kept); in a group the tag is checked before any work; in a call no state is created before a valid frame; Argon2 parameters bounded. |
| **Widening a signed order** | Scope, recipient, date and identifiers are covered by the signature (lease, revocation, wipe). Tested. |

## 15. Redoing the checks

Results of 2026-12-24, on the exact versions in `Cargo.lock`.

| Check | Command | Result |
|---|---|---|
| Encryption tests (sessions, groups, calls, files, vault) | `cargo test -p declined-crypto` | 67 passed |
| Wycheproof edge cases: HKDF-SHA-512, ChaCha20-Poly1305, XChaCha20-Poly1305, X25519, Ed25519, ML-DSA-87 signing | see the header of `crates/declined-crypto/tests/officiels.rs` | 1,480 passed, 0 failed |
| Wycheproof edge cases: ML-KEM-1024 and ML-DSA-87 verification | `wycheproof` tests of the `ml-kem` 0.3.8 and `ml-dsa` 0.1.3 libraries | 821 passed, 0 failed |
| One million ML-KEM-1024 exchanges compared with `libcrux-ml-kem` | test `accumulated_1024_1m` of `ml-kem` | identical |
| Spy on the wire, the relay and the disks (without HTTPS, on purpose) | `cargo test -p declined-core --lib a_spy_on` | nothing readable |

Not counted: 67 non-applicable cases (sizes the app does not use, or behaviour left open by the standard, including 21 Ed25519 keys crafted by their owner).

**Known public vulnerabilities** (OSV database, 919 libraries): none in the building blocks of §12. Three deserve to be mentioned:
- `libsqlite3-sys` 0.35 (RUSTSEC-2026-0459): one must already be able to write into the app's files on that PC. The content there is encrypted. The fixed version is waiting for an update of the Tor client, which imposes the same version.
- `rsa` 0.9 (RUSTSEC-2023-0071): present through the Tor client, not in our encryption.
- `heapless` 0.7: a dependency of `postcard`; the affected structures are not used by our code.
