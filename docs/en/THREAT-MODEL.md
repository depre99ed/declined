English translation of [THREAT-MODEL.md](../THREAT-MODEL.md). The French original prevails.

# Declined — threat model

This document says **who sees what**, what Declined protects against, and where it does not protect. It describes what V1 actually does; the rules that the modules must follow are in §8.

## 1. In short

- The **content** (messages, files, calls, room names, nicknames, reactions) is readable only by you and the people you talk to. Neither the relay, nor the mailbox, nor your internet provider can read it, even by recording everything for years and even with a future quantum computer.
- **Network metadata** remains visible: IP addresses, connection times, volumes. Declined does not hide *that* you use Declined, nor *when*.
- Your **correspondents** see what you send them. No technique prevents someone from keeping what they were able to read: a photo taken with a phone, manual copying, a modified app. Remote wipe and the lease are real protections against forgetfulness, carelessness and the later theft of a friend's PC — not against a friend determined to keep your messages.
- **Spyware on your PC** while the vault is open sees everything you see.
- None of this has yet been **audited by a third party**.

## 2. What we protect

| Asset | Protection |
|---|---|
| Content of messages, files, calls | Hybrid end-to-end encryption; one key per message; keys renewed at every round trip |
| Who is writing (authenticity) | Sessions authenticated by hybrid signatures; in servers and groups, every operation is additionally signed by its author |
| Past, if a device is seized later | Forward secrecy (keys destroyed) + lease (lent key, with an expiry) |
| Future, after a key theft | Recovery at the first round trip (new hybrid keys) |
| Data on disk | Vault: Argon2id + XChaCha20-Poly1305 per row |
| Identity of the people you talk to | Mandatory verification words |

## 3. Who sees what

| Observer | Sees | Does not see |
|---|---|---|
| **Internet provider, Wi-Fi, a State on the network** | That your IP speaks QUIC to other IPs (relay, peers); times, volumes, call durations (continuous traffic) | Any content; Declined identities; names; whom you talk to beyond the IP addresses |
| **Relay** (HomeLab) | IP and `node_id` of both ends of the connections it relays; times; volumes | Content (two layers: iroh, then end to end); Declined identities (the identity is encrypted in the handshake). A call goes through it when a direct connection is impossible or refused: it then sees its time, duration and bitrate, never the sound or the picture |
| **Mailbox** (HomeLab) | IP of the depositor and of the collector; time and size of deposits; fingerprint of the deposit token (hence "this mailbox receives") | Content; sender (the envelope is sealed with a key that is never sent to the relay, distinct from the token it sees); link with a Declined identity, if not revealed by the IP |
| **A friend's relay** (if they have their own) | Your IP and the time, while reaching that friend; the app forgets it about a minute after the last connection that uses it | Content, identities, your other contacts |
| **GitHub** (update check, can be disabled) | Your IP and the time; nothing that identifies you within the app. With Tor: the address of a Tor node | Everything else |
| **Microsoft** (WebView2 display engine) | Nothing: the app cuts off all its network access. Without this cut-off, it connected to Microsoft on its own, including in Tor mode (measured on 2026-12-22) | — |
| **A friend / a member of a server** | Everything intended for them; your IP during direct connections and calls; your presence | Your other conversations; the rooms whose keys they do not have; nothing written after their removal (each message is encrypted for each current member) |
| **A removed member** | What they have already received (until the wipe/until the lease expires, if they use the official app) | Subsequent messages |
| **Someone who intercepts an invitation code** | Your fingerprint, your `node_id`, your relay's address; they can attempt a request | Your messages and contacts; nor can they impersonate the invitee without the verification words giving them away |
| **Thief of a powered-off or locked PC** | Encrypted files; their size; the vault header | Nothing without the password; their only way is to guess the password (256 MiB and ~0.3–1 s per attempt) |
| **Spyware on the PC, vault open** | **Everything**: displayed messages, keystrokes, keys in memory, microphone, screen | — |
| **Whoever holds the HomeLab** (you, or an intruder) | Everything the relay and the mailbox above see; can cut the service, delay or delete deposits | Content; can neither forge nor modify a message without being detected |

The window protections (exclusion from screenshots, detection of recorders) are not part of the encryption: they hinder ordinary captures on an honest PC, they stop neither a phone filming the screen, nor a system audio capture, nor a modified app.

## 4. Quantum computer: what holds, what depends on what

**"Harvest now, decrypt later"** — an adversary records all encrypted traffic today and waits for a quantum computer.

| Element | Against this adversary |
|---|---|
| Session establishment | Protected: secret derived from X25519 **and** ML-KEM-1024; breaking X25519 is not enough |
| Each ratchet step | Protected: same, at every change of direction |
| Server and group messages, file and call keys, leases | Protected: random, carried in the sessions above |
| Symmetric encryption (XChaCha20, 256 bits) | Protected: quantum search (Grover) leaves ~128 bits of margin |
| Local vault | Protected if the password is strong; quantum computing brings only a limited gain against Argon2id, but a weak password remains weak |
| iroh transport layer (TLS 1.3) | **Not counted**: classical. The metadata it protects today (headers, `node_id` in transit) could be read later. The content could not, thanks to end-to-end encryption |

**Authenticity** — to *forge*, one needs the quantum computer **at the time of the attack** (there is no useful retroactive forgery of a past conversation):

| Element | Forgery possible if… |
|---|---|
| Identity, device certificate, prekey, session opening, lease, revocation, wipe order, official release | Ed25519 **and** ML-DSA-87 both broken |
| Server or group message "in another member's name", moderation action | Ed25519 **and** ML-DSA-87 both broken |
| Verification words | Rest on SHA3 and Argon2id: no useful quantum advantage |
| iroh `node_id` (Ed25519 only) | A quantum adversary could impersonate the **network endpoint**, hence receive connections in your place; they could neither read nor pass themselves off as you (sessions require the hybrid keys) |

**If it is ML-KEM or ML-DSA that falls** (a classical mathematical attack on these recent schemes, or a bug in their unaudited implementation): the classical half holds, and we are at the level of Signal before 2023. That is the reason for the hybrid.

## 5. Lease and remote wipe: what it really guarantees

| Situation | Result |
|---|---|
| The friend uses the official app, online | Revocation or wipe order applied immediately, without confirmation |
| The friend is offline during the panic | The order waits for them (mailbox, peers). Even if they never receive it: when the lease expires, their app destroys the key at its next launch |
| Their PC is powered off and then seized **after** the app has destroyed the key | Messages unrecoverable, even with their password: the key no longer exists |
| Their PC is seized **before** the app was able to run (powered off since the panic), and the attacker obtains their vault password | The lease key is still in their vault: **messages readable**. Expiry is not enforced by mathematics but by the friend's app |
| The friend set their clock back | The app remembers the latest time seen and tolerates two days of rollback; beyond that, it follows the PC's time (otherwise a corrected setting mistake would erase ephemeral messages as soon as they arrived). Deliberately setting the clock back by more than two days therefore extends a lease for as long as it stays wrong. Conversely, a jump of more than a year forward destroys nothing: the app warns, and believes that time only at the next launch |
| I stayed away longer than a friend's lease | Their old messages disappear on my side; those they wrote during my absence arrive normally |
| The friend uses a modified app, copied the text, photographed the screen | **No protection.** What has been displayed to someone cannot be taken back from them |
| A third party sends a fake wipe order in your name | Rejected (hybrid signature) |
| Someone replays one of your old orders | Erases only what was earlier than that order |
| A friend did not receive the order and forwards your old messages to others | Rejected: everyone remembers the wipe date |

The "unofficial version" badge and the default blocking limit easy modifications. They cannot prove what the computer on the other side actually runs (see `CRYPTO.md` §10).

## 6. What is not protected (to be stated as is in the README)

1. **IP addresses**: seen by the relay and by your correspondents (messages, files and calls go direct when possible). The Tor option hides yours from the relay; your correspondents still see it whenever the link is direct. To hide it from them too, you need "Hide your IP address from others" (« Cacher ton adresse IP aux autres », included in ghost mode): everything then goes through the relays, over Tor, calls included.
2. **Activity**: connection times, volumes, call durations. Messages have a few standard sizes, files are rounded up (12% at most) and fake messages blur the timing (five levels). The "constant" level hides the moments when you write, not the fact of being connected.
3. **Your correspondents**: screenshots, copies, modified app (§5).
4. **Your compromised PC** while the vault is open; traces in memory, swap file, hibernation (disk encryption by Windows/BitLocker is recommended in addition).
5. **Weak password**: Argon2id slows down attempts, it does not save "azerty123". No recovery: lost password = lost data (apart from the backup file).
6. **Verification words not compared, or compared over the same channel as the invitation**: an active man-in-the-middle is then not detected. Compare them by voice (phone call, in person).
7. **Availability**: whoever controls the relay or the network can block, delay or delete messages (not read or modify them). A message is announced as "delivered" only once written to the other side's disk. A wipe order can therefore be delayed; the lease ends up applying anyway.
8. **Evidence**: your correspondent holds a signature proving that you opened a session with them (not the content). A private one-to-one message is not signed. On the other hand, **in a server or a group, every message is signed**: a member could prove to a third party that you wrote it. That is the price of a history that everyone can pass on without being able to falsify it.
9. **First messages before the first reply**: less well protected over time (see `CRYPTO.md` §13.6).
10. **Theft of your identity** (identity key copied): the thief can impersonate you to new contacts and issue fake orders in your name until your friends are warned. Your friends do however see an alert and the conversation is blocked if your identity appears on another device. There is no identity revocation mechanism in V1: you must create a new identity and redo the verifications. Until re-verification, its **messages** are rejected, even when relayed by another member; its **server actions** (roles, rooms, removals) remain valid according to its rights, because rejecting them for some and not for others would make the server diverge: it is up to a better-placed administrator to take away its roles.
11. **Location in some videos**: location data in photos and ordinary MP4/MOV videos is removed on sending. A "fragmented" MP4 video (some capture or streaming software) may keep some in its data tracks.
12. **No audit** of the code or of the post-quantum libraries.

13. **Duress password**: it erases, it does not lie to an expert. Someone who copied the disk before obtaining it keeps their copy (unreadable without the real password) and learns the contacts' network addresses; a brand-new empty account may raise suspicion. In France, refusing to give a password to the judicial authorities, or destroying data they are looking for, can be punishable.
14. **Separate identities**: being online at the same times can link them; without Tor, the relay sees the same IP address. A server created under a separate identity goes through its own relay: whoever knows that relay can make the link.
15. **USB key**: the file it contains can be copied. It protects against a guessed or seen password, not against someone who has had the key in their hands.
16. **What a copy of the disk reveals without a password**: the number of conversations, friends and separate identities (one folder each), and the modification dates. No names, no content, and not whether a duress password or hidden conversations exist.
17. **Traces left in Windows**: the app writes nothing to recent files, clipboard history or crash reports. Windows still keeps a trace that a program was launched, and the last folder opened in a "save" window.
18. **Relay lent by a friend**: they see your connection times, your volumes, and your IP address if Tor is off, for as long as you keep their mailbox. They can also delay a deposit or lie about its time (a poll vote, for example). They read nothing. To remove it: *Settings → Relay and network* (*Paramètres → Relais et réseau*).
19. **Calls and messages "through the relay" without Tor**: your contacts do not see your address, but a friend who has their own relay sees it when you go through it to write to them.
20. **Recording software open**: the app tells the people in the call, and them only, for as long as the call lasts. **Ghost mode**: your friends are notified of it (not the members of your servers), except in Invisible status. Your app keeps connecting to them: someone who monitors their own connections can know that you are there.
21. **Invitation code**: it contains your relay's address or, without a relay, those of your PC on the home network; nothing if you hide your address.
22. **Restoring a backup file**: the verification words stay the same. Whoever steals this file and its password becomes you.
23. **Private rooms**: the app hides their existence from members who do not have access to them, but their name and topic circulate in the server log: a modified app can read them. The messages, however, are sent only to authorized people.
24. **Duress then lock**: wipe orders continue to be sent with the app locked. Only the old network key then remains in memory, with no content.

## 7. Port open on the home router (HomeLab relay)

Outside the scope of `declined-crypto`, but related: the relay holds **no key** that would allow reading anything at all. If it is compromised, the attacker obtains the metadata of §3. So that they do not also gain a foothold in the home, the installation without administrator rights (`deploy/homelab/sans-root`) separates two programs:

- **the relay**, which parses what strangers send (TLS, HTTP, protocol), has neither network nor any network socket of the machine: only Unix sockets. Other programs' sockets (Tailscale, D-Bus) and mounted disks are hidden from it;
- **the door** (`declined-relay porte`) holds the ports opened by systemd, counts visitors and moves bytes without reading them. Over UDP it replies only to whoever has just written to it.

This separation is not decorative: a program without network that is handed one of the machine's sockets can disconnect it and reconnect it elsewhere, and a UDP socket writes to anyone (verified on 2026-12-22; the first version of this mode had this flaw, never published). `verifier.sh` checks that the relay holds none.

What remains: a flaw in the door itself (very short, no decoding), a flaw in the Linux kernel, the machine's world-readable files, and the relay's certificate key. With Docker, see `../RELAY-DOCKER.md`: isolation there depends on the firewall.

## 8. Rules that the other modules must follow

They condition the guarantees above (details in `CRYPTO.md`):

1. Write a session's state to the vault **before** sending or displaying.
2. Remember the `handshake_id` values seen and reject duplicates.
3. Any conversation designated by someone else goes through `State::check_scope`. No received identifier is trusted: it is recomputed from the content.
4. Encrypt only for current members who see the room; judge each operation with its author's rights.
5. New call key at each arrival (`advance`) and each departure (`generate`); a single encryptor per (key, number).
6. One `FileKey` per file; check `chunk_hash` before decrypting a block received from a peer.
7. Destroy lease keys at expiry (at launch and periodically); remember the latest time seen.
8. Check that the iroh connection comes from the `node_id` of the correspondent's `DeviceCert`, and that the session's identity is indeed the one expected for this device.
9. Compare `bundle.identity.fingerprint()` with the expected fingerprint (invitation or contact) before `Session::initiate`; block the conversation if a friend's identity changes.
10. Wrap mailbox deposits with `secretbox`, under a key never shown to the relay; forget nothing before the recipient's acknowledgement.
11. Rotate the prekey (`rotate_prekey`) about every week and republish the bundle.
12. Overwrite the old vault header after a password change.
