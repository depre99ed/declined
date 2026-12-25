# Security review brief

For independent reviewers. Declined is a free (AGPL-3.0-or-later) Discord-like messenger for Windows, with an Android trial version: messages, files, voice, video and screen sharing between friends, with no central server, no account and no telemetry. A group can self-host one small relay; a small community relay, reachable only through Tor, is offered to newcomers.

**Status: never reviewed by an independent expert.** Most of the code was written with AI assistance, by a very small team, in a short time. That makes an outside review more useful, not less.

> Written for version 1.1.0 (December 2026).

## What we would like reviewed, in order

| # | Part | Where | Size | Main question |
|---|---|---|---|---|
| 1 | Pairwise sessions: hybrid handshake and KEM ratchet | `crates/declined-crypto/src/{session,kem,sig,kdf}.rs` | about 1,100 lines | Is the composition sound? This is our own assembly of standard primitives, and our biggest risk. |
| 2 | Identity, device certificates, invitations, verification words | `identity.rs`, `invite.rs`, `words.rs` | about 900 lines | Can anyone insert themselves between two people who did compare the words? |
| 2b | Several devices on one account: root key, signed device list, pinning, linking by QR code | `identity.rs`, `link.rs`, `crates/declined-core/src/engine/{devices,own,link}.rs` | about 3,000 lines | Can someone holding the identity key alone (a stolen, unlocked phone) stay in, come back, or block their own removal? |
| 3 | Call frames and files | `call.rs`, `file.rs` | about 350 lines | Key changes when people join or leave a call, nonce reuse, replay. |
| 4 | Local vault, backup file, duress password | `vault.rs`, `crates/declined-core/src/{store,app}.rs` | | What does a stolen, powered-off PC reveal? |
| 5 | Handling of hostile input in the engine | `crates/declined-core/src/engine/` | about 14,700 lines | Permissions, limits, parsing of data from other members. |
| 6 | Self-hosted relay | `crates/declined-relay`, `deploy/homelab/` | about 5,000 lines | It faces the Internet from someone's home. |

A short review could cover parts 1 and 2 only. `declined-crypto` is about 4,400 lines including its unit tests, forbids `unsafe`, and is the only crate of ours that touches primitives. `group.rs` (sender keys) is tested but **not used** by the app: please skip it.

## Design in brief

- **Key exchange**: X25519 and ML-KEM-1024 combined, X-Wing style, with both public keys and ciphertexts bound into the derivation. Every ratchet step mixes a fresh secret from both.
- **Signatures**: Ed25519 and ML-DSA-87; both must verify.
- **Messages and disk**: XChaCha20-Poly1305, padded. Servers and groups (50 members at most) encrypt each message separately for every member, through the pairwise sessions. **Call frames**: ChaCha20-Poly1305, SFrame style, one key per sender, rekeyed on every join and leave.
- **Vault**: Argon2id (256 MiB), then HKDF-SHA-512 per table.
- **Authentication**: ten words compared out of band before a friend request can be sent.
- **Transport**: iroh (QUIC), directly or through the relay, optionally over Tor (Arti). Transport encryption is not counted on for content.

## Claims to test

1. Content is readable only by its recipients: not by the network, the relay, or whoever runs it.
2. Recording traffic today does not help someone who later has a quantum computer.
3. Stealing a device's current keys does not reveal earlier pairwise messages, and security returns after a new exchange in both directions.
4. A member who leaves or is removed cannot read what follows.
5. The relay cannot forge or alter a message without detection.
6. Files from a locked app reveal nothing but sizes without the password.

## Not claimed

Protection from malware on an unlocked PC, from a recipient who keeps what they read, or from an observer correlating both ends of a connection. Remote erasure relies on the recipient running an unmodified app. Server and group messages are signed, so they are not deniable. The full list is in [THREAT-MODEL.md](THREAT-MODEL.md).

## Known weak points

- `ml-kem` 0.3 and `ml-dsa` 0.1 have not been independently audited.
- No formal model of the session protocol exists.
- The initiator signs the handshake: the recipient holds proof that a session was opened.
- Messages sent before the first reply rest on the recipient's device key and prekey only (CRYPTO.md §13).
- Plaintext copies in memory are not all wiped, and pages are not locked.
- The release signing key lives on the connected PC that builds releases.
- Builds are not reproducible yet, so a binary cannot be matched to its source.
- Three dependencies outside our cryptography carry public advisories, explained in CRYPTO.md §15.

## Documents

[CRYPTO.md](CRYPTO.md) (formats, derivations, limits), [THREAT-MODEL.md](THREAT-MODEL.md), [ARCHITECTURE.md](ARCHITECTURE.md), [FANTOME.md](FANTOME.md) (metadata protections), [RELAY.md](RELAY.md). English translations of the first two are in `docs/en/`; the French originals prevail.

## Build and run the checks

Rust stable. We run the whole suite on Windows and on Linux (the engine and the relay):

```
cargo test -p declined-crypto
cargo test -p declined-core --lib a_spy_on
```

The second one records everything two apps exchange through a relay, without TLS, and searches it, along with the disks, for a message, a file, voice, names and the password. Public hard cases (Wycheproof): see the header of `crates/declined-crypto/tests/officiels.rs`. Results are in CRYPTO.md §15.

## Reporting

Privately, through **Security › Report a vulnerability** on the repository. We will fix what is found, and publish the report in full.
