//! Session chiffrée entre deux appareils.
//!
//! 1. **Établissement asynchrone** (façon PQXDH, tout en KEM hybride) : Alice
//!    encapsule vers la clé d'appareil ET vers la pré-clé signée de Bob, signe
//!    la transcription avec son identité hybride, et joint le tout à son
//!    premier message. Bob peut être hors ligne.
//! 2. **Ratchet** : un pas de KEM hybride (X25519 + ML-KEM-1024) à chaque
//!    changement de sens, mélangé dans la clé racine ; une chaîne de hachage
//!    par sens entre deux pas. Confidentialité persistante et réparation après
//!    compromission, y compris face à un ordinateur quantique.
//!
//! Détail des formats et des étiquettes : `docs/CRYPTO.md`.

use crate::error::{CryptoError, Result};
use crate::identity::{DEVICE_CERT_LEN, DeviceCert, DeviceKeyPair, IdentityKeyPair, IdentityPublic, PrekeyBundle};
use crate::kem::{KEM_CT_LEN, KEM_PK_LEN, KemPublic, KemSecret};
use crate::prim::{MsgKey, Reader, Secret, Writer, hash256, kdf, kdf32, kdf64, msg_open, msg_seal, pad, unpad, xopen, xseal};
use crate::sig::{HYBRID_PK_LEN, HYBRID_SIG_LEN, HybridSignature};
use serde::{Deserialize, Serialize};

const VERSION: u8 = 1;
const T_HANDSHAKE: u8 = 1;
const T_MESSAGE: u8 = 2;
const STEP_LEN: usize = KEM_CT_LEN + KEM_PK_LEN;

/// Nombre maximal de clés de messages « sautés » gardées, et saut maximal
/// accepté en une fois.
pub const MAX_SKIP: u32 = 2000;

/// Taille d'un message court (1 Kio au plus en clair) dans une session établie.
pub const SHORT_MESSAGE_LEN: usize = 2 + 8 + 12 + STEP_LEN + 1024 + 16;

/// Taille de la partie « poignée de main » jointe aux premiers messages.
pub const HANDSHAKE_OVERHEAD: usize =
    2 + 4 + 2 * KEM_CT_LEN + 4 + HYBRID_PK_LEN + DEVICE_CERT_LEN + KEM_PK_LEN + HYBRID_SIG_LEN + 16;

#[derive(Clone, Serialize, Deserialize)]
struct Skipped {
    epoch: u32,
    n: u32,
    mk: MsgKey,
}

/// État d'une session entre deux appareils. À stocker dans le coffre chiffré
/// après CHAQUE `encrypt`/`decrypt` réussi (sinon réutilisation de clés).
#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    initiator: bool,
    handshake_id: [u8; 16],
    session_ad: [u8; 32],
    peer_identity: IdentityPublic,
    peer_cert: DeviceCert,
    root: Secret<32>,
    /// Préfixe de poignée de main, joint tant que le pair n'a pas répondu.
    handshake_prefix: Option<Vec<u8>>,
    send_epoch: u32,
    send_chain: Option<Secret<32>>,
    send_n: u32,
    prev_send_n: u32,
    /// `chiffré KEM ‖ nouvelle clé publique` de l'époque d'envoi courante.
    send_step: Vec<u8>,
    /// Ma clé de ratchet annoncée, en attente de la réponse du pair.
    my_ratchet: Option<KemSecret>,
    peer_ratchet: Option<KemPublic>,
    recv_epoch: Option<u32>,
    recv_chain: Option<Secret<32>>,
    recv_n: u32,
    need_ratchet: bool,
    skipped: Vec<Skipped>,
}

impl core::fmt::Debug for Session {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Session(pair {}, époque {})", self.peer_identity.fingerprint(), self.send_epoch)
    }
}

fn chain_step(ck: &Secret<32>) -> (MsgKey, Secret<32>) {
    let mut mk = Secret([0u8; 56]);
    kdf("ratchet/msg", ck.expose(), &[], &mut mk.0);
    (mk, kdf32("ratchet/chain", ck.expose(), &[]))
}

fn root_step(root: &Secret<32>, ss: &Secret<32>, step: &[u8]) -> (Secret<32>, Secret<32>) {
    kdf64("ratchet/root", root.expose(), &[ss.expose(), step])
}

struct Handshake {
    transcript: [u8; 32],
    hs_key: Secret<32>,
    master: Secret<32>,
}

#[allow(clippy::too_many_arguments)]
fn handshake_keys(
    b_identity: &IdentityPublic,
    b_cert: &DeviceCert,
    prekey_id: u32,
    prekey: &KemPublic,
    ct_dev: &[u8],
    ct_pre: &[u8],
    ss_dev: &Secret<32>,
    ss_pre: &Secret<32>,
) -> Handshake {
    let transcript = hash256(
        "pqxdh/transcript",
        &[
            &[VERSION],
            &b_identity.fingerprint().0,
            &b_cert.node_id,
            &b_cert.kem.to_bytes(),
            &prekey_id.to_le_bytes(),
            &prekey.to_bytes(),
            ct_dev,
            ct_pre,
        ],
    );
    let mut ikm = Secret([0u8; 64]);
    ikm.0[..32].copy_from_slice(ss_dev.expose());
    ikm.0[32..].copy_from_slice(ss_pre.expose());
    let (hs_key, master) = kdf64("pqxdh/master", &transcript, &[ikm.expose()]);
    Handshake { transcript, hs_key, master }
}

fn init_signed_part(transcript: &[u8; 32], a: &IdentityPublic, a_cert: &DeviceCert, ratchet: &KemPublic) -> Vec<u8> {
    let mut w = Writer::new();
    w.raw(transcript)
        .raw(&a.fingerprint().0)
        .raw(&hash256("pqxdh/cert", &[&a_cert.to_bytes()]))
        .raw(&ratchet.to_bytes());
    w.done()
}

fn handshake_id(ct_dev: &[u8], ct_pre: &[u8]) -> [u8; 16] {
    hash256("handshake/id", &[ct_dev, ct_pre])[..16].try_into().expect("16")
}

struct ParsedPrefix<'a> {
    prekey_id: u32,
    ct_dev: &'a [u8],
    ct_pre: &'a [u8],
    hs_box: &'a [u8],
}

fn parse_prefix<'a>(r: &mut Reader<'a>) -> Result<ParsedPrefix<'a>> {
    Ok(ParsedPrefix {
        prekey_id: r.u32()?,
        ct_dev: r.take(KEM_CT_LEN)?,
        ct_pre: r.take(KEM_CT_LEN)?,
        hs_box: r.var()?,
    })
}

fn parse_envelope(msg: &[u8]) -> Result<(u8, Reader<'_>)> {
    let mut r = Reader::new(msg);
    let v = r.u8()?;
    if v != VERSION {
        return Err(CryptoError::UnsupportedVersion(v));
    }
    let t = r.u8()?;
    if t != T_HANDSHAKE && t != T_MESSAGE {
        return Err(CryptoError::Malformed("type de message"));
    }
    if t == T_MESSAGE {
        r.take(TAG8)?;
    }
    Ok((t, r))
}

/// Longueur du repère de session placé en tête des messages courants.
const TAG8: usize = 8;

impl Session {
    /// Repère de la session à laquelle un message est destiné : quand deux appareils ont
    /// plusieurs sessions vivantes, il désigne la bonne sans rien deviner. Un repère faux ne
    /// peut que faire échouer le déchiffrement (la clé et les données associées diffèrent).
    pub fn tag_of(message: &[u8]) -> Result<[u8; 8]> {
        let mut r = Reader::new(message);
        if r.u8()? != VERSION {
            return Err(CryptoError::Malformed("version"));
        }
        if r.u8()? == T_MESSAGE {
            return r.array();
        }
        Ok(Self::handshake_id_of(message)?[..TAG8].try_into().expect("8"))
    }

    /// Repère de cette session.
    pub fn tag(&self) -> [u8; 8] {
        self.handshake_id[..TAG8].try_into().expect("8")
    }

    /// Alice ouvre une session vers l'appareil décrit par `bundle`.
    ///
    /// Le paquet est vérifié (certificat + signature de la pré-clé). L'appelant
    /// doit avoir vérifié que `bundle.identity` est bien la personne voulue
    /// (empreinte de l'invitation ou du contact). Aucun octet n'est émis ici :
    /// la poignée de main part avec le premier [`encrypt`](Self::encrypt), et
    /// est répétée dans chaque message tant que le pair n'a pas répondu.
    pub fn initiate(identity: &IdentityKeyPair, device: &DeviceKeyPair, bundle: &PrekeyBundle) -> Result<Session> {
        bundle.verify()?;
        let me = identity.public();
        device.cert().verify(&me)?;

        let (ct_dev, ss_dev) = bundle.cert.kem.encapsulate(b"pqxdh/device")?;
        let (ct_pre, ss_pre) = bundle.prekey.encapsulate(b"pqxdh/prekey")?;
        let hs = handshake_keys(
            &bundle.identity,
            &bundle.cert,
            bundle.prekey_id,
            &bundle.prekey,
            &ct_dev,
            &ct_pre,
            &ss_dev,
            &ss_pre,
        );

        let ratchet = KemSecret::generate();
        let sig = identity.sign_ctx(
            "pqxdh/init",
            &init_signed_part(&hs.transcript, &me, device.cert(), ratchet.public()),
        );
        let mut inner = Writer::new();
        inner
            .raw(&me.to_bytes())
            .raw(&device.cert().to_bytes())
            .raw(&ratchet.public().to_bytes())
            .raw(sig.as_bytes());
        let inner = inner.done();
        // Clé à usage unique (dérivée de deux encapsulations fraîches) : nonce nul sans risque.
        let hs_box = xseal(hs.hs_key.expose(), &[0u8; 24], &hs.transcript, &inner);

        let transcript2 = hash256("pqxdh/transcript2", &[&hs.transcript, &inner]);
        let (root, chain) = kdf64("pqxdh/root", hs.master.expose(), &[&transcript2]);

        let mut prefix = Writer::new();
        prefix.u32(bundle.prekey_id).raw(&ct_dev).raw(&ct_pre).var(&hs_box);

        Ok(Session {
            initiator: true,
            handshake_id: handshake_id(&ct_dev, &ct_pre),
            session_ad: hash256("session/ad", &[&transcript2]),
            peer_identity: bundle.identity.clone(),
            peer_cert: bundle.cert.clone(),
            root,
            handshake_prefix: Some(prefix.done()),
            send_epoch: 0,
            send_chain: Some(chain),
            send_n: 0,
            prev_send_n: 0,
            send_step: Vec::new(),
            my_ratchet: Some(ratchet),
            peer_ratchet: None,
            recv_epoch: None,
            recv_chain: None,
            recv_n: 0,
            need_ratchet: false,
            skipped: Vec::new(),
        })
    }

    /// Bob reçoit un premier message : crée la session et rend le texte clair.
    ///
    /// À faire par l'appelant ensuite :
    /// * vérifier que [`peer_identity`](Self::peer_identity) est une identité
    ///   attendue (ami, demande en attente) ;
    /// * refuser un [`handshake_id`](Self::handshake_id) déjà vu (rejeu d'un
    ///   ancien premier message) : garder la liste des identifiants vus tant
    ///   que la pré-clé correspondante existe.
    ///
    /// `ad` (données associées) doit être identique à celui de l'émetteur ;
    /// utiliser [`respond_with_ad`](Self::respond_with_ad) s'il n'est pas vide.
    pub fn respond(
        identity: &IdentityKeyPair,
        device: &DeviceKeyPair,
        first_message: &[u8],
    ) -> Result<(Session, Vec<u8>)> {
        Self::respond_with_ad(identity, device, first_message, &[])
    }

    /// Comme [`respond`](Self::respond) avec des données associées.
    pub fn respond_with_ad(
        identity: &IdentityKeyPair,
        device: &DeviceKeyPair,
        first_message: &[u8],
        ad: &[u8],
    ) -> Result<(Session, Vec<u8>)> {
        let (t, mut r) = parse_envelope(first_message)?;
        if t != T_HANDSHAKE {
            return Err(CryptoError::State("ce message ne contient pas de poignée de main"));
        }
        let p = parse_prefix(&mut r)?;
        let prekey = device
            .prekey(p.prekey_id)
            .ok_or(CryptoError::State("pré-clé inconnue ou expirée"))?;
        let ss_dev = device.kem().decapsulate(p.ct_dev, b"pqxdh/device")?;
        let ss_pre = prekey.decapsulate(p.ct_pre, b"pqxdh/prekey")?;
        let me = identity.public();
        let hs = handshake_keys(
            &me,
            device.cert(),
            p.prekey_id,
            prekey.public(),
            p.ct_dev,
            p.ct_pre,
            &ss_dev,
            &ss_pre,
        );
        let inner = xopen(hs.hs_key.expose(), &[0u8; 24], &hs.transcript, p.hs_box)?;
        let mut ir = Reader::new(&inner);
        let peer_identity = IdentityPublic::read(&mut ir)?;
        let peer_cert = DeviceCert::read(&mut ir)?;
        let peer_ratchet = KemPublic::read(&mut ir)?;
        let sig = HybridSignature::read(&mut ir)?;
        ir.finish()?;
        peer_cert.verify(&peer_identity)?;
        peer_identity.verify_ctx(
            "pqxdh/init",
            &init_signed_part(&hs.transcript, &peer_identity, &peer_cert, &peer_ratchet),
            &sig,
        )?;

        let transcript2 = hash256("pqxdh/transcript2", &[&hs.transcript, &inner]);
        let (root, chain) = kdf64("pqxdh/root", hs.master.expose(), &[&transcript2]);
        let mut s = Session {
            initiator: false,
            handshake_id: handshake_id(p.ct_dev, p.ct_pre),
            session_ad: hash256("session/ad", &[&transcript2]),
            peer_identity,
            peer_cert,
            root,
            handshake_prefix: None,
            send_epoch: 0,
            send_chain: None,
            send_n: 0,
            prev_send_n: 0,
            send_step: Vec::new(),
            my_ratchet: None,
            peer_ratchet: Some(peer_ratchet),
            recv_epoch: Some(0),
            recv_chain: Some(chain),
            recv_n: 0,
            need_ratchet: true,
            skipped: Vec::new(),
        };
        let pt = s.decrypt_ratchet(r.rest(), ad)?;
        Ok((s, pt))
    }

    /// Identifiant de la poignée de main contenue dans `first_message`
    /// (pour repérer un rejeu AVANT de créer une session).
    pub fn handshake_id_of(first_message: &[u8]) -> Result<[u8; 16]> {
        let (t, mut r) = parse_envelope(first_message)?;
        if t != T_HANDSHAKE {
            return Err(CryptoError::State("ce message ne contient pas de poignée de main"));
        }
        let p = parse_prefix(&mut r)?;
        Ok(handshake_id(p.ct_dev, p.ct_pre))
    }

    /// Vrai si `message` transporte une poignée de main (premier message).
    pub fn is_handshake_message(message: &[u8]) -> bool {
        matches!(parse_envelope(message), Ok((T_HANDSHAKE, _)))
    }

    /// Identité du correspondant (authentifiée par la poignée de main).
    pub fn peer_identity(&self) -> &IdentityPublic {
        &self.peer_identity
    }

    /// Certificat de l'appareil du correspondant (contient son `node_id`).
    pub fn peer_device(&self) -> &DeviceCert {
        &self.peer_cert
    }

    /// Identifiant de la poignée de main qui a créé cette session.
    pub fn handshake_id(&self) -> [u8; 16] {
        self.handshake_id
    }

    /// Vrai du côté qui a ouvert la session.
    pub fn is_initiator(&self) -> bool {
        self.initiator
    }

    /// Chiffre un message. `ad` est authentifié mais non chiffré ni transmis.
    pub fn encrypt(&mut self, plaintext: &[u8], ad: &[u8]) -> Result<Vec<u8>> {
        if self.need_ratchet {
            let peer = self.peer_ratchet.as_ref().ok_or(CryptoError::State("clé de ratchet du pair absente"))?;
            let recv_epoch = self.recv_epoch.ok_or(CryptoError::State("aucune époque reçue"))?;
            let epoch = recv_epoch.checked_add(1).ok_or(CryptoError::CounterExhausted)?;
            let (ct, ss) = peer.encapsulate(b"ratchet")?;
            let mine = KemSecret::generate();
            let mut step = ct;
            step.extend_from_slice(&mine.public().to_bytes());
            let (root, chain) = root_step(&self.root, &ss, &step);
            self.root = root;
            self.send_chain = Some(chain);
            self.prev_send_n = self.send_n;
            self.send_n = 0;
            self.send_epoch = epoch;
            self.send_step = step;
            self.my_ratchet = Some(mine);
            self.need_ratchet = false;
        }
        let chain = self.send_chain.as_ref().ok_or(CryptoError::State("pas de chaîne d'envoi"))?;
        if self.send_n == u32::MAX {
            return Err(CryptoError::CounterExhausted);
        }
        let (mk, next) = chain_step(chain);

        let mut header = Writer::new();
        header.u32(self.send_epoch).u32(self.send_n).u32(self.prev_send_n);
        if self.send_epoch > 0 {
            header.raw(&self.send_step);
        }
        let header = header.done();
        let aad = hash256("session/msg-ad", &[&self.session_ad, &header, ad]);
        let ct = msg_seal(&mk, &aad, &pad(plaintext));

        let mut out = Writer::new();
        out.u8(VERSION);
        match &self.handshake_prefix {
            Some(prefix) if self.send_epoch == 0 => {
                out.u8(T_HANDSHAKE).raw(prefix);
            }
            _ => {
                out.u8(T_MESSAGE).raw(&self.handshake_id[..TAG8]);
            }
        }
        out.raw(&header).raw(&ct);

        self.send_chain = Some(next);
        self.send_n += 1;
        Ok(out.done())
    }

    /// Déchiffre un message. En cas d'erreur l'état n'est pas modifié.
    ///
    /// Un message déjà déchiffré est refusé ([`CryptoError::Replay`]) ; les
    /// messages peuvent arriver dans le désordre (jusqu'à [`MAX_SKIP`] sautés).
    pub fn decrypt(&mut self, message: &[u8], ad: &[u8]) -> Result<Vec<u8>> {
        let (t, mut r) = parse_envelope(message)?;
        if t == T_HANDSHAKE {
            if self.initiator {
                return Err(CryptoError::State("poignée de main reçue par l'initiateur"));
            }
            let p = parse_prefix(&mut r)?;
            if handshake_id(p.ct_dev, p.ct_pre) != self.handshake_id {
                return Err(CryptoError::State("poignée de main d'une autre session"));
            }
        } else if message.get(2..2 + TAG8) != Some(&self.handshake_id[..TAG8]) {
            return Err(CryptoError::State("message d'une autre session"));
        }
        self.decrypt_ratchet(r.rest(), ad)
    }

    fn decrypt_ratchet(&mut self, body: &[u8], ad: &[u8]) -> Result<Vec<u8>> {
        // On travaille sur une copie : rien n'est validé avant la réussite de l'AEAD.
        let mut s = self.clone();
        let pt = s.decrypt_inner(body, ad)?;
        *self = s;
        Ok(pt)
    }

    fn decrypt_inner(&mut self, body: &[u8], ad: &[u8]) -> Result<Vec<u8>> {
        let mut r = Reader::new(body);
        let epoch = r.u32()?;
        let n = r.u32()?;
        let pn = r.u32()?;
        let step = if epoch > 0 { Some(r.take(STEP_LEN)?) } else { None };
        let header = &body[..12 + step.map_or(0, <[u8]>::len)];
        let ct = r.rest();
        let aad = hash256("session/msg-ad", &[&self.session_ad, header, ad]);

        // 1. Clé déjà mise de côté (message arrivé en retard) ?
        if let Some(i) = self.skipped.iter().position(|k| k.epoch == epoch && k.n == n) {
            let pt = msg_open(&self.skipped[i].mk, &aad, ct)?;
            self.skipped.remove(i);
            return unpad(pt);
        }

        // 2. Nouvelle époque du pair : pas de ratchet KEM.
        if self.recv_epoch != Some(epoch) {
            let expected = match self.recv_epoch {
                Some(e) => e.checked_add(2).ok_or(CryptoError::CounterExhausted)?,
                None => 1,
            };
            if self.recv_epoch.is_some_and(|e| epoch < e) {
                return Err(CryptoError::Replay);
            }
            if epoch != expected || epoch != self.send_epoch.wrapping_add(1) {
                return Err(CryptoError::WrongEpoch);
            }
            let step = step.ok_or(CryptoError::Malformed("pas de ratchet"))?;
            let mine = self.my_ratchet.take().ok_or(CryptoError::WrongEpoch)?;
            // Mettre de côté la fin de l'ancienne chaîne de réception.
            if self.recv_chain.is_some() {
                self.skip_until(pn)?;
            }
            let ss = mine.decapsulate(&step[..KEM_CT_LEN], b"ratchet")?;
            let (root, chain) = root_step(&self.root, &ss, step);
            self.root = root;
            self.recv_chain = Some(chain);
            self.recv_n = 0;
            self.recv_epoch = Some(epoch);
            self.peer_ratchet = Some(KemPublic::from_bytes(&step[KEM_CT_LEN..])?);
            self.need_ratchet = true;
            self.handshake_prefix = None;
        }

        // 3. Chaîne courante.
        if n < self.recv_n {
            return Err(CryptoError::Replay);
        }
        self.skip_until(n)?;
        let chain = self.recv_chain.as_ref().ok_or(CryptoError::State("pas de chaîne de réception"))?;
        let (mk, next) = chain_step(chain);
        let pt = msg_open(&mk, &aad, ct)?;
        self.recv_chain = Some(next);
        self.recv_n = n.checked_add(1).ok_or(CryptoError::CounterExhausted)?;
        unpad(pt)
    }

    /// Avance la chaîne de réception jusqu'à `until` (exclu) en gardant les clés.
    fn skip_until(&mut self, until: u32) -> Result<()> {
        if until <= self.recv_n {
            return Ok(());
        }
        if until - self.recv_n > MAX_SKIP {
            return Err(CryptoError::TooManySkipped);
        }
        let epoch = self.recv_epoch.ok_or(CryptoError::State("aucune époque reçue"))?;
        let mut chain = self.recv_chain.clone().ok_or(CryptoError::State("pas de chaîne de réception"))?;
        while self.recv_n < until {
            let (mk, next) = chain_step(&chain);
            self.skipped.push(Skipped { epoch, n: self.recv_n, mk });
            chain = next;
            self.recv_n += 1;
        }
        self.recv_chain = Some(chain);
        // Borne globale : on oublie les plus anciennes (elles ne seront plus lisibles).
        let excess = self.skipped.len().saturating_sub(MAX_SKIP as usize);
        self.skipped.drain(..excess);
        Ok(())
    }

    /// Nombre de clés de messages en attente (messages sautés non encore reçus).
    pub fn skipped_len(&self) -> usize {
        self.skipped.len()
    }
}
