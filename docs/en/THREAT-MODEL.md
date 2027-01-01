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
| **The community relay** (if you accept it; always over Tor) | Your device's network identifier, your times, your volumes, how many people can leave you a message | Your IP address; any content; your Declined identity and names; who those people are |
| **A stranger on a relay open to everyone** | The `.onion` address reserved for strangers; whether it is full or closed | The relay's ordinary address, hence the home; the friends' `.onion` address; the other mailboxes or how many there are; nothing about the host's friends |
| **The devices on your network and your router** ("Open a passage on my router" setting, off by default) | During a call: a UPnP search, the requested port, the name "iroh-portmap" | Everything else; and nothing at all outside a call, with a hidden IP address, in ghost mode or under a separate identity |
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

1. **IP addresses**: seen by the relay and by your correspondents, meaning your friends and **every member of your servers and groups**, even those you have never talked to (messages, files and calls go direct when possible). The app says so before you join a server. The Tor option hides yours from the relay; your correspondents still see it whenever the link is direct. To hide it from them too, you need "Hide your IP address from others" (« Cacher ton adresse IP aux autres », included in ghost mode): everything then goes through the relays, over Tor, calls included.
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
15. **Voice changer**: it runs on your PC, before sending. "Very low" to "very high" keep your melody and can largely be undone with software. "Reportage" rebuilds the voice from a coarse envelope: neither your pitch nor the grain of your voice is sent, but words, accent, pace, pauses and turns of phrase remain, as do broad traits of how you articulate. Someone close to you, or an expert, may still recognise you, and software that knows the method and has samples of the suspects still picks you far more often than chance. It is not anonymity.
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
25. **Device stolen while unlocked**: removing it stops it from reading what follows, getting back on the list and talking to your up-to-date friends. But the identity key may have been copied. The thief can still impersonate you to people who do not know you, or to a friend still on 1.0.6 (who will see an alert), and sign server messages that an accomplice member would relay. To be rid of them for good, change identity.
26. **Removed device that is switched off**: it only erases itself at its next connection, and only if its app has not been modified. Until then its password protects what it holds.
27. **Adding a device**: confirming without looking at the three words on the other screen means giving your account to whoever photographed the QR code.
28. **An added device can erase** your messages at your friends' end, as you can, while it is on the list. **It is also taken at its word** when it returns the history of a private conversation: those messages are not signed. A compromised phone could slip a false message from a friend into the PC's history while it is on the list.
29. **Tor and hidden address** are set on each device. They are copied when it is added, then each goes its own way: a phone without Tor shows its address even if the PC hides it.
30. **The backup file** also contains the root key: whoever steals it with its password can authorise devices.
31. **Several devices**: an up-to-date friend sees how many you use and, with a modified app, which one is online and where it connects from. Never their names.
32. **Community relay**: the person hosting it reads nothing and does not see your IP address, but sees when your device connects, and can delay, lose or refuse messages. Like any relay, it also sees which device identifiers exchange through it. To spare this small relay, fake messages to your own mailbox are limited to one every ten seconds there: the "constant" level hides your hours less well when no friend is online. A separate identity never uses it.
33. **Relay open to everyone, host side**: see §7a. Strangers cannot take the space, connections or bandwidth the relay reserves for friends, and they come in through another `.onion` address and another Tor. Still shared: the machine, the Internet line and the relay program.
34. **Passage opened on the router**: during the call, one port of your PC is reachable from the Internet. It leads to the same socket as ordinary direct connections, which accepts only encrypted, authenticated ones. A malicious device on your network can pose as the router and give a false address: the direct connection then fails, nothing more. If the PC suddenly loses power, the router keeps the opening for two hours at most.
35. **Blocked person, former friend**: your app refuses their connections (for a former friend, only if you no longer share any server or group, and until you give them a new code or write to them again). Through a relay it does not answer at all: they believe you are away. **On a direct link, their identity is only known at the end of the handshake**: someone who already knows your IP address, with a modified app, can still check that your app is running. Your relay does not refuse them either: with its access token, they may be able to see whether your device is connected to it. Consequences: their "erase everything at the others' end" order no longer reaches you, and the messages you exchanged disappear on both sides when the lease ends (30 days by default).

## 7. Port open on the home router (HomeLab relay)

Outside the scope of `declined-crypto`, but related: the relay holds **no key** that would allow reading anything at all. If it is compromised, the attacker obtains the metadata of §3. So that they do not also gain a foothold in the home, the installation without administrator rights (`deploy/homelab/sans-root`) separates two programs:

- **the relay**, which parses what strangers send (TLS, HTTP, protocol), has neither network nor any network socket of the machine: only Unix sockets. Other programs' sockets (Tailscale, D-Bus) and mounted disks are hidden from it;
- **the door** (`declined-relay porte`) holds the ports opened by systemd, counts visitors and moves bytes without reading them. Over UDP it replies only to whoever has just written to it.

This separation is not decorative: a program without network that is handed one of the machine's sockets can disconnect it and reconnect it elsewhere, and a UDP socket writes to anyone (verified on 2026-12-22; the first version of this mode had this flaw, never published). `verifier.sh` checks that the relay holds none.

What remains: a flaw in the door itself (very short, no decoding), a flaw in the Linux kernel, the machine's world-readable files, and the relay's certificate key. With Docker, see `../RELAY-DOCKER.md`: isolation there depends on the firewall.

## 7a. Relay open to strangers

Off by default (`../RELAY.md`). Behind Tor, all connections seem to come from the same machine: **no protection relies on the IP address**.

Strangers have their own entrance from end to end: their own `.onion` address held by a second Tor (`declined-tor-public.service`), a Unix socket in a folder the other Tor cannot see, a separate iroh relay and a separate mailbox service with another key. Whatever arrives there is always treated as a stranger: a friend's token or a pairing code is refused, and a public token is refused at the friends' entrance. Without an address of its own, the public part refuses to open.

| Attack | Answer | What remains |
|---|---|---|
| Taking every mailbox | Argon2id proof of work (16 MiB), bound to the relay, the device and the time by a secret of the relay: it cannot be prepared ahead, replayed or resold. It gets harder as requests pile up and places run out | With a lot of computing power, someone can fill the public part. Friends do not feel it |
| Exhausting the relay with false proofs | A SHA3 seal discards false ones in a microsecond; Argon2id only runs afterwards, one check at a time | — |
| Occupying every connection | Places counted per mailbox, not per connection: when full, the mailbox holding the most gives one back. Silent visitors make room for the newest | Hindering newcomers |
| Filling disk, memory, bandwidth | Quotas and counters separate from the friends'; public bandwidth divided by eight as soon as friends need it; reduced buffers | Other strangers are slowed down |
| Blocking friends through attempt counters | Rate limits kept apart | — |
| Finding the home, or the friends' address | Only the strangers' `.onion` is given, even to those who ask the relay for its addresses | A flaw in Tor, or a host who publishes both addresses. Someone using both entrances may notice that they go down together |
| Saturating the `.onion` address | A different Tor from the friends', with less CPU and memory, and capped bandwidth (3 MB/s each way); Tor's own defences (proof of work at introduction, per-circuit limits) | Strangers can no longer get in. On a line that uploads less than this cap, the whole home slows down until it is stopped |
| Bringing the relay down | Isolation, bounds everywhere, automatic restart | One program serves both entrances: a crash also cuts friends off while it restarts |

`tests/public.rs` saturates the public part through its own entrance (mailboxes, disk, connections, bandwidth, silent visitors) and checks that a friend pairs, deposits and collects normally through theirs. Measured on a single PC, without real Tor: how the two Tors share the CPU and the line has not been measured.

The relay writes only numbers about the public. For each mailbox it keeps: the network identifier of its devices, the fingerprints of the deposit tokens, and the **day** (not the time) of its creation and last visit.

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

## 9. Phone (Android)

Same core, same vault, same encryption as on a PC: everything above also applies here. This section only states what changes. The setting-by-setting detail is in `PARITE-TELEPHONE.md` (in French).

**What the phone adds**

- Android confines each app to its own folder: another app cannot read Declined's files, even encrypted. Nothing goes into Google's backup or into a transfer to another phone.
- The app's picture is black in a screenshot, a recording, a cast and the recent-apps preview; its sounds cannot be recorded by another app.
- The page that displays the app has no network access at all, WebRTC included. With the vault closed, the app sends nothing. Google, which provides this display engine, receives nothing from Declined.
- The “Lock Declined” tile closes the vault and stops the app, even from the lock screen.

**Limits, to be stated as is**

1. **Inactivity lock**: so that messages and calls still arrive, it hides and blocks the app, but the keys **stay in memory**. An ordinary thief is stopped; someone able to read the memory of a powered-on phone is not. A wrong password really closes the vault. To make the keys disappear: the tile, “Close everything with the screen”, ghost mode, or “Stay reachable” turned off. The price: nothing arrives until the next opening.
2. **Page memory**: on locking, even for inactivity, the page starts afresh and no longer receives anything readable; no message was found in it (measured). The display engine may keep remnants this measurement does not reach (pictures already drawn) until the app stops: a full close therefore stops the process.
3. **Fingerprint**: a finger can be forced, a password cannot. It is accepted only for three days after the last password, never after a restart nor in ghost mode, and its key is destroyed if a fingerprint is added to the phone. “Ask nothing” lets in whoever holds the unlocked phone.
4. **Accessibility apps**: those that declare themselves a “tool” (screen reader) read everything displayed, and nothing prevents spyware from declaring itself that way. Declined reports it and hides the messages, unless that tool ships with the phone or comes from an app store. Before Android 14, any accessibility app can read the screen.
5. **Notifications**: an app you gave notification access to receives a copy of them, as Android itself does. By default they give the name, not the text; “Discreet notifications” also removes the name. An incoming call is shown over the phone's lock screen, with the caller's name: whoever holds the phone can read it. “Discreet notifications” replaces it with “Declined call”.
6. **Keyboard**: it sees everything you type, password included. Declined asks it to learn nothing, without being able to check.
7. **Screen recording**: reported to the people in the call only from Android 15 on. A second device filming, or a microphone placed nearby, cannot be detected.
8. **Rooted phone, or unlocked bootloader**: Android's walls no longer hold. Vault closed, the files remain encrypted; vault open, everything is readable. Declined warns you, but a tampered phone can also lie to this check.
9. **Phone without updates**: a flaw in Android or in the display engine is as good as spyware. The age of the patches is shown in Security.
10. **Hiding Tor**: as on a PC, with the same program from the Tor team and the same bridges. The bridges shipped are public: a state can recognise them, an ordinary provider cannot. On a phone, connecting through bridges is slower (about a minute at startup) and starts again at each change of network.
11. **Timing**: decoy messages are only sent while the app is on screen. In the background, a network observer can better tell when you receive something.
12. **Presence**: staying reachable requires a permanent link. Your carrier sees these regular exchanges, and the address changes as you move: without Tor, your relay and friends connected directly can follow your changes of network.
13. **What the phone shows**: other apps can tell that Declined is installed, and the “Declined stays reachable” line is visible to whoever holds the phone. Android keeps a record of the apps used.
14. **Photo taken in the app**: it passes in clear through Declined's private folder while it is being read, then it is erased. On flash memory, erasure is never physically guaranteed; the phone's own encryption protects it when powered off.
15. **Android may stop the app**: memory pressure, or the manufacturer's power-saving rules. The vault then closes, and a notification says so when Android restarts the service. Nothing arrives in the meantime; messages wait on your relay, if you have one.
16. **Installation outside a store**: the first installation relies on where you get the file. Afterwards, Android refuses any update without the same certificate, and the update announcement also carries Declined's hybrid signature.
