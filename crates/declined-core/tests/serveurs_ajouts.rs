//! Exclusion temporaire, journal des actions et dossiers de serveurs (contrat : docs/AJOUTS-V1.md).
//! Les tricheries sont jouées sans réseau : la charge est livrée à `State::handle`, comme si la session
//! chiffrée venait de prouver qui l'envoie.

use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_core::channel_log::{MsgOp, MsgOpKind};
use declined_core::engine::state::*;
use declined_core::engine::Origin;
use declined_core::ids;
use declined_core::model::*;
use declined_core::server_state::{ServerLog, ServerOp, ServerOpKind as K};
use declined_core::store::Store;
use declined_crypto::vault::{KdfParams, Vault};
use declined_proto::wire::*;
use declined_proto::{decode, encode};
use serde_json::{json, Value};

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;

struct Pc {
    st: State,
    dir: tempfile::TempDir,
    vault: Arc<Vault>,
}

fn pc(name: &str) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(Vault::create_with_params("mot de passe", KdfParams::MINIMUM).unwrap().0);
    let st = open(dir.path(), &vault, Origin::New { username: name.into(), display_name: name.into() });
    Pc { st, dir, vault }
}

fn open(dir: &std::path::Path, vault: &Arc<Vault>, o: Origin) -> State {
    let (ev, _) = tokio::sync::broadcast::channel(4096);
    State::open(Store::open(dir, vault.clone()).unwrap(), o, BuildProof::default(), ev).unwrap().0
}

impl Pc {
    fn id(&self) -> String {
        self.st.me.clone()
    }
    fn reopen(self) -> Pc {
        let Pc { st, dir, vault } = self;
        drop(st);
        let st = open(dir.path(), &vault, Origin::Existing);
        Pc { st, dir, vault }
    }
    fn get(&mut self, from: &str, p: &AppPayload) {
        let via = self.st.main_of(from);
        let _ = self.st.handle(from, via, &encode(p).unwrap());
    }
    fn texts(&mut self, chan: &str) -> Vec<String> {
        self.st.log(chan).messages().map(|m| m.content.clone()).collect()
    }
    fn say(&mut self, chan: &str, t: &str) -> Result<String, String> {
        self.st.send_message(chan, t, None, vec![]).map(|m| m.id).map_err(|e| e.0)
    }
    fn sign(&self, prefix: &[u8], body: Vec<u8>) -> Signed {
        let sig = self.st.identity.sign_with_context("declined/op/1", &[prefix, &body[..]].concat()).as_bytes().to_vec();
        Signed { body, sig }
    }
    /// Message fabriqué par une appli modifiée : date et état du serveur au choix.
    fn forge(&self, scope: &Scope, at: i64, srv: u64, kind: MsgOpKind) -> Signed {
        let op = MsgOp { id: String::new(), salt: declined_crypto::random_id(), lamport: 50, author: self.id(), at, srv, kind, extra: Default::default() };
        let mut p = Vec::new();
        for s in [&scope.space, &scope.chan] {
            p.extend_from_slice(&(s.len() as u32).to_le_bytes());
            p.extend_from_slice(s.as_bytes());
        }
        self.sign(&p, encode(&op).unwrap())
    }
    /// Opération de serveur écrite comme si `seen` était tout ce que je connaissais.
    fn server_op_at(&self, space: &str, seen: &ServerLog, at: i64, kind: K) -> Signed {
        let mut p = (space.len() as u32).to_le_bytes().to_vec();
        p.extend_from_slice(space.as_bytes());
        p.extend_from_slice(b"/journal/");
        let op = ServerOp { id: String::new(), lamport: seen.next_lamport(), parents: seen.heads(), salt: declined_crypto::random_id(), author: self.id(), at, kind, extra: Vec::new() };
        self.sign(&p, encode(&op).unwrap())
    }
    fn slog(&self, space: &str) -> ServerLog {
        self.st.spaces[space].log.clone()
    }
    fn excluded(&self, space: &str, user: &str) -> bool {
        let m = self.st.view_server(space).unwrap().members.into_iter().find(|m| m.user_id == user).unwrap();
        m.timeout_until.is_some()
    }
    fn audit(&mut self, space: &str) -> Vec<AuditEntry> {
        self.st.audit_log(space, None, None, None, 100).unwrap().entries
    }
    fn online(&mut self, other: &str, on: bool) {
        self.st.contacts.get_mut(other).unwrap().set_online(on);
    }
    /// Messages d'un salon tels que je les garde, prêts à être transmis.
    fn stored(&self, chan: &str) -> Vec<Signed> {
        self.st.store.load_channel_ops(chan).unwrap().iter().filter_map(|r| self.st.open_op(r)).map(|s| Signed { body: s.body, sig: s.sig }).collect()
    }
}

fn dec(space: &str, s: &Signed) -> ServerOp {
    State::decode_server_op(space, s).unwrap()
}

/// Un message quelconque, dans la forme que le moteur attend.
fn post(text: &str) -> MsgOpKind {
    let v = json!({ "content": text, "reply_to": null, "attachments": [], "mention_everyone": false, "mentions": [], "call": null, "ttl": null, "once": false, "poll": null });
    serde_json::from_value(json!({ "Post": v })).unwrap()
}

fn heart() -> EmojiRef {
    EmojiRef { unicode: Some("\u{2764}\u{fe0f}".into()), custom_id: None, name: "heart".into() }
}

/// Tout ce qui est en file part et est traité, jusqu'au calme. Ce qui attend quelqu'un d'absent reste.
fn pump(pcs: &mut [&mut Pc]) {
    for _ in 0..200 {
        let mut mail = Vec::new();
        let ids: Vec<String> = pcs.iter().map(|p| p.id()).collect();
        for p in pcs.iter_mut() {
            let from = p.id();
            for (to, q) in p.st.outbox.clone() {
                if ids.contains(&to) {
                    for i in q {
                        p.st.sent(&to, i.seq, true);
                        mail.push((from.clone(), to.clone(), i.payload));
                    }
                }
            }
        }
        if mail.is_empty() {
            return;
        }
        for (from, to, b) in mail {
            let via = *pcs.iter().find(|p| p.id() == from).unwrap().st.device.node_id();
            let _ = pcs.iter_mut().find(|p| p.id() == to).unwrap().st.handle(&from, via, &b);
        }
    }
    panic!("les échanges ne s'arrêtent pas");
}

fn meet(a: &mut Pc, b: &mut Pc) {
    let (ca, cb, ia, ib) = (a.st.my_card.clone(), b.st.my_card.clone(), a.id(), b.id());
    a.st.learn_card(&cb, None, false, None).unwrap();
    b.st.learn_card(&ca, None, false, None).unwrap();
    a.online(&ib, true);
    b.online(&ia, true);
}

fn join(owner: &mut Pc, sid: &str, new: &mut Pc) {
    new.st.joining.insert(sid.into(), owner.id());
    owner.st.server_op(sid, K::AddMember { user: new.id(), invite_code_hash: String::new() }).unwrap();
    owner.st.welcome(&new.id(), sid);
}

/// `new` entre dans le serveur, mais `owner` s'en va avant de lui transmettre l'historique.
fn join_without_history(owner: &mut Pc, sid: &str, new: &mut Pc) {
    join(owner, sid, new);
    let id = new.id();
    owner.st.outbox.get_mut(&id).unwrap().retain(|i| !matches!(decode(&i.payload), Ok(AppPayload::SyncDigest { .. })));
    for i in owner.st.outbox.remove(&id).unwrap() {
        let _ = new.st.handle(&owner.id(), *owner.st.device.node_id(), &i.payload);
    }
    new.st.outbox.remove(&owner.id());
    new.online(&owner.id(), false);
    owner.online(&id, false);
}

/// Un serveur d'`owner` avec les autres dedans. Rend (serveur, salon textuel, salon vocal).
fn server(owner: &mut Pc, others: &mut [&mut Pc]) -> (String, String, String) {
    let sid = owner.st.create_server("Les potes", None, "").unwrap();
    for i in 0..others.len() {
        meet(owner, others[i]);
        for j in 0..i {
            let (x, y) = others.split_at_mut(i);
            meet(x[j], y[0]);
        }
    }
    for o in others.iter_mut() {
        join(owner, &sid, o);
    }
    let mut all: Vec<&mut Pc> = vec![owner];
    all.extend(others.iter_mut().map(|o| &mut **o));
    pump(&mut all);
    let of = |k| all[0].st.spaces[&sid].log.state().channels.values().find(|c| c.kind == k).unwrap().id.clone();
    (sid.clone(), of(ChannelKind::Text), of(ChannelKind::Voice))
}

fn role_perms(id: &str, perms: &[Permission]) -> K {
    K::UpdateRole { id: id.into(), name: None, color: None, hoist: None, mentionable: None, permissions: Some(perms_from_slice(perms)) }
}

/// Donne à `user` un rôle avec ces permissions. Rend le rôle.
fn role(owner: &mut Pc, sid: &str, user: &str, perms: &[Permission]) -> String {
    let id = ids::child('r', &owner.st.server_op(sid, K::CreateRole { name: "Modération".into() }).unwrap());
    owner.st.server_op(sid, role_perms(&id, perms)).unwrap();
    owner.st.server_op(sid, K::SetMemberRoles { user: user.into(), roles: vec![id.clone()] }).unwrap();
    id
}

fn text_channel(owner: &mut Pc, sid: &str, name: &str, private: bool) -> String {
    ids::child('c', &owner.st.server_op(sid, K::CreateChannel { name: name.into(), kind: ChannelKind::Text, category_id: None, private }).unwrap())
}

fn ops(scope: &Scope, v: Vec<Signed>) -> AppPayload {
    AppPayload::Ops { scope: scope.clone(), ops: v }
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    permutations(n - 1).into_iter().flat_map(|p| (0..n).map(move |i| [&p[..i], &[n - 1], &p[i..]].concat())).collect()
}

// =============================================================== exclusion temporaire

/// Mallory est exclue et son appli est modifiée. Ni une fausse date, ni un ancien état du serveur, ni un
/// membre complice ne font entrer quoi que ce soit.
#[test]
fn an_excluded_member_cannot_cheat() {
    let (mut a, mut b, mut c, mut m) = (pc("alice"), pc("bob"), pc("complice"), pc("mallory"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b, &mut c, &mut m]);
    let first = m.say(&chan, "écrit avant").unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    let old = m.slog(&sid).state().max_lamport;
    a.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    for p in [&a, &b, &c, &m] {
        assert!(p.excluded(&sid, &m.id()));
    }

    let scope = Scope { space: sid.clone(), chan: chan.clone() };
    let (now, last) = (now_ms(), m.slog(&sid).state().max_lamport);
    let mut forged = Vec::new();
    for (at, srv) in [(now, last), (now, old), (now - HOUR, last), (now - HOUR, old), (now - 30_000, 0), (now + HOUR, last), (now + 23 * HOUR, u64::MAX)] {
        for kind in [
            post("triche"),
            MsgOpKind::Edit { msg: first.clone(), content: "triche".into(), expires: None },
            MsgOpKind::React { msg: first.clone(), emoji: heart() },
            MsgOpKind::CreateThread { root: Some(first.clone()), name: "triche".into() },
        ] {
            forged.push(m.forge(&scope, at, srv, kind));
        }
    }
    for from in [&m.id(), &c.id()] {
        a.get(from, &ops(&scope, forged.clone()));
        b.get(from, &ops(&scope, forged.clone()));
    }
    for p in [&mut a, &mut b] {
        assert_eq!(p.texts(&chan), ["écrit avant"], "rien n'entre, rien ne disparaît");
        let msg = p.st.log(&chan).get(&first).unwrap().clone();
        assert!(msg.reactions.is_empty() && msg.thread_id.is_none() && msg.edited_at.is_none());
        assert!(p.st.log(&chan).threads.is_empty());
    }

    // L'appli honnête le dit clairement, et laisse supprimer son propre message.
    assert!(m.say(&chan, "encore").unwrap_err().contains("exclu temporairement"));
    m.st.publish(&chan, MsgOpKind::Delete { msg: first, of: None }).unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    assert!(a.texts(&chan).is_empty() && b.texts(&chan).is_empty());
}

/// Ce qui a été écrit avant l'exclusion reste, et parvient encore à ceux qui ne l'avaient pas : tout de
/// suite par une personne de confiance, par n'importe qui une fois l'exclusion levée.
#[test]
fn earlier_messages_survive_and_still_travel() {
    let (mut a, mut b, mut m, mut d) = (pc("alice"), pc("bob"), pc("mallory"), pc("dora"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b, &mut m]);
    m.say(&chan, "écrit avant").unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    a.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    assert_eq!((a.texts(&chan).len(), b.texts(&chan).len(), m.texts(&chan).len()), (1, 1, 1));

    // Dora et Eve arrivent pendant l'exclusion, sans personne de confiance : Bob ne prouve pas la date.
    let scope = Scope { space: sid.clone(), chan: chan.clone() };
    let mut e = pc("eve");
    for x in [&mut d, &mut e] {
        meet(&mut a, x);
        meet(&mut b, x);
        meet(&mut m, x);
        join_without_history(&mut a, &sid, x);
        x.get(&b.id(), &ops(&scope, b.stored(&chan)));
        assert!(x.texts(&chan).is_empty());
    }
    // Le même message, transmis par Alice, est cru.
    d.online(&a.id(), true);
    d.get(&a.id(), &ops(&scope, a.stored(&chan)));
    assert_eq!(d.texts(&chan), ["écrit avant"]);

    // Eve n'a que Bob : le message lui parvient tout seul à la levée.
    pump(&mut [&mut a, &mut b, &mut m]);
    a.st.timeout_member(&sid, &m.id(), None).unwrap();
    pump(&mut [&mut a, &mut b, &mut m, &mut d, &mut e]);
    assert_eq!(e.texts(&chan), ["écrit avant"], "redemandé dès la levée");
    m.say(&chan, "de retour").unwrap();
    pump(&mut [&mut a, &mut b, &mut m, &mut d, &mut e]);
    for p in [&mut a, &mut b, &mut d, &mut e] {
        assert_eq!(p.texts(&chan), ["écrit avant", "de retour"]);
    }
}

/// Le message arrive après l'exclusion alors qu'il est parti avant : une modératrice l'a, on le lui
/// demande sans attendre.
#[test]
fn a_late_message_is_fetched_from_someone_trusted() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b, &mut m]);
    m.say(&chan, "parti juste avant").unwrap();
    let late = m.st.outbox.remove(&b.id()).unwrap();
    pump(&mut [&mut a, &mut m]);
    a.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    pump(&mut [&mut a, &mut b]);
    for i in late {
        let _ = b.st.handle(&m.id(), *m.st.device.node_id(), &i.payload);
    }
    assert!(b.texts(&chan).is_empty());
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.texts(&chan), ["parti juste avant"]);
}

/// Une exclusion déjà finie : ce que son auteur a daté d'elle reste refusé.
#[test]
fn what_was_written_during_an_exclusion_never_enters() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b, &mut m]);
    let now = now_ms();
    let old = a.slog(&sid).state().max_lamport;
    let t = a.server_op_at(&sid, &a.slog(&sid), now - HOUR, K::Timeout { user: m.id(), until: Some(now - 30 * MIN) });
    b.get(&a.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![t] });
    let last = b.slog(&sid).state().max_lamport;
    assert!(last > old && !b.excluded(&sid, &m.id()));
    let scope = Scope { space: sid.clone(), chan: chan.clone() };
    let during = vec![m.forge(&scope, now - 45 * MIN, last, post("pendant")), m.forge(&scope, now - 45 * MIN, old, post("pendant, sans le savoir"))];
    b.get(&m.id(), &ops(&scope, during.clone()));
    assert!(b.texts(&chan).is_empty());
    // Apporté par Alice, qui gère les messages : elle ne l'aurait pas gardé si l'exclusion avait été connue à
    // l'époque. Celui qui dit l'avoir connue reste refusé.
    b.get(&a.id(), &ops(&scope, during));
    assert_eq!(b.texts(&chan), ["pendant, sans le savoir"]);
    // Avant, au moment même (il ne pouvait pas savoir), et après : accepté.
    let fine = vec![m.forge(&scope, now - 2 * HOUR, old, post("avant")), m.forge(&scope, now - HOUR + 5_000, old, post("au même moment")), m.forge(&scope, now - 10 * MIN, last, post("après"))];
    b.get(&m.id(), &ops(&scope, fine));
    assert_eq!(b.texts(&chan), ["avant", "au même moment", "pendant, sans le savoir", "après"]);
}

/// Une levée et une exclusion décidées en même temps : l'exclusion gagne, et tout le monde obtient le
/// même état dans tous les ordres d'arrivée.
#[test]
fn simultaneous_lift_and_exclusion_converge() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _, _) = server(&mut a, &mut [&mut b, &mut m]);
    role(&mut a, &sid, &b.id(), &[Permission::ModerateMembers]);
    a.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let base = a.slog(&sid);
    let (now, user) = (now_ms(), m.id());
    // Qui lève et qui exclut : l'ordre commun dépend de l'auteur, le résultat non.
    for (x, y) in [(&a, &b), (&b, &a)] {
        let lift = x.server_op_at(&sid, &base, now, K::Timeout { user: user.clone(), until: None });
        let again = y.server_op_at(&sid, &base, now + 5, K::Timeout { user: user.clone(), until: Some(now + HOUR) });
        let shorter = y.server_op_at(&sid, &base, now + 9, K::Timeout { user: user.clone(), until: Some(now + 20 * MIN) });
        let mut other = base.clone();
        other.extend(vec![dec(&sid, &lift)]);
        // Une opération qui connaît la levée mais pas la nouvelle exclusion.
        let after = x.server_op_at(&sid, &other, now + 20, K::SetNickname { user: x.id(), nickname: Some("Z".into()) });
        let all: Vec<ServerOp> = [&lift, &again, &shorter, &after].into_iter().map(|s| dec(&sid, s)).collect();
        let mut states = Vec::new();
        for order in permutations(all.len()) {
            let mut log = base.clone();
            // Un parent manquant est redemandé : deux passages suffisent.
            for i in order.iter().chain(&order) {
                log.extend(vec![all[*i].clone()]);
            }
            states.push(log.state().clone());
        }
        let mut together = base.clone();
        together.extend(all.clone());
        states.push(together.state().clone());
        assert!(states.iter().all(|s| *s == states[0]), "l'ordre d'arrivée change le résultat");
        assert_eq!(states[0].timeout_until(&user, now + 100), Some(now + HOUR), "la nouvelle exclusion tient");
        assert!(states[0].timeouts[&user].iter().any(|t| !t.open), "la première est bien levée");
        // Une levée qui les connaît toutes les termine toutes.
        let end = x.server_op_at(&sid, &together, now + 30, K::Timeout { user: user.clone(), until: None });
        together.extend(vec![dec(&sid, &end)]);
        assert_eq!(together.state().timeout_until(&user, now + 100), None);
    }
}

/// Mêmes règles que l'expulsion, vérifiées à la réception : une appli modifiée n'y change rien.
#[test]
fn only_someone_above_can_exclude() {
    let (mut a, mut b, mut c, mut m) = (pc("alice"), pc("bob"), pc("chloe"), pc("mallory"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b, &mut c, &mut m]);
    let r = role(&mut a, &sid, &b.id(), &[Permission::ModerateMembers, Permission::ManageMessages, Permission::KickMembers]);
    role(&mut a, &sid, &c.id(), &[Permission::Administrator]);
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    let now = now_ms();
    let base = a.slog(&sid);
    let t = |u: &str, until: Option<i64>| K::Timeout { user: u.into(), until };
    let mut refused = |by: &Pc, kind: K, why: &str| {
        let s = by.server_op_at(&sid, &base, now, kind);
        assert!(base.clone().extend(vec![dec(&sid, &s)]).is_empty(), "{why}");
        a.get(&by.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![s] });
        assert!(a.st.spaces[&sid].log.state().timeouts.is_empty(), "{why}");
    };
    let hour = Some(now + HOUR);
    refused(&m, t(&b.id(), hour), "sans permission");
    refused(&b, t(&b.id(), hour), "soi-même");
    refused(&b, t(&c.id(), hour), "une administratrice, pourtant plus bas dans la liste des rôles");
    refused(&b, t(&base.state().owner, hour), "la propriétaire");
    refused(&b, t(&m.id(), Some(now + 28 * 24 * HOUR + 1)), "plus de 28 jours");
    for bad in [now, now - HOUR, 0, -1, i64::MIN, i64::MAX] {
        refused(&b, t(&m.id(), Some(bad)), "date impossible");
    }
    refused(&b, t(&m.id(), None), "rien à lever");
    refused(&b, t("pas une personne", hour), "identifiant");
    assert!(b.st.timeout_member(&sid, &m.id(), Some(28 * 86_400 + 1)).is_err() && b.st.timeout_member(&sid, &m.id(), Some(0)).is_err());

    // Partir puis revenir n'efface rien.
    b.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    m.st.server_op(&sid, K::Leave).unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    join(&mut a, &sid, &mut m);
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    assert!(a.excluded(&sid, &m.id()) && m.say(&chan, "coucou").is_err());

    // Exclu, un modérateur ne gère plus rien et ne se lève pas lui-même ; administrateur, il ne l'est plus.
    a.st.timeout_member(&sid, &b.id(), Some(600)).unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    assert!(b.st.timeout_member(&sid, &b.id(), None).is_err());
    assert!(b.st.server_op(&sid, K::Kick { user: m.id(), reason: String::new() }).unwrap_err().0.contains("exclu"));
    a.st.server_op(&sid, role_perms(&r, &[Permission::Administrator])).unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    assert!(!a.excluded(&sid, &b.id()));
    b.say(&chan, "me revoilà").unwrap();
}

/// Un modérateur exclu dont l'appli prétend ne pas le savoir : ce qu'il décide « en même temps » est annulé,
/// y compris faire entrer une autre identité à lui. Ce qu'il avait fait avant reste.
#[test]
fn an_excluded_moderator_cannot_pretend_not_to_know() {
    let (mut a, mut b, mut c, mut m) = (pc("alice"), pc("bob"), pc("chloe"), pc("mallory"));
    let (sid, _, _) = server(&mut a, &mut [&mut b, &mut c, &mut m]);
    role(&mut a, &sid, &m.id(), &[Permission::KickMembers, Permission::ManageChannels]);
    pump(&mut [&mut a, &mut b, &mut c, &mut m]);
    m.st.server_op(&sid, K::Kick { user: c.id(), reason: String::new() }).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let old = m.slog(&sid);
    a.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let twin = "ab".repeat(32);
    let now = now_ms();
    let v = vec![
        m.server_op_at(&sid, &old, now - HOUR, K::Kick { user: b.id(), reason: String::new() }),
        m.server_op_at(&sid, &old, now, K::AddMember { user: twin.clone(), invite_code_hash: String::new() }),
        m.server_op_at(&sid, &old, now, K::CreateChannel { name: "refuge".into(), kind: ChannelKind::Text, category_id: None, private: false }),
    ];
    a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: v });
    let st = a.st.spaces[&sid].log.state();
    assert!(st.is_member(&b.id()) && !st.is_member(&twin) && !st.channels.values().any(|c| c.name == "refuge"));
    assert!(!st.is_member(&c.id()), "l'expulsion d'avant tient");
}

/// Exclue pendant un appel : elle en sort chez tout le monde et n'y revient pas.
#[test]
fn an_excluded_member_leaves_the_voice_channel() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _, voice) = server(&mut a, &mut [&mut b, &mut m]);
    for p in [&mut a, &mut b, &mut m] {
        p.st.voice_join(&voice, false, false, false).unwrap();
    }
    pump(&mut [&mut a, &mut b, &mut m]);
    assert_eq!(b.st.view_voice(&voice).len(), 3);
    a.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    // Appli modifiée : la sienne ne quitte pas l'appel et continue de s'annoncer.
    pump(&mut [&mut a, &mut b]);
    let scope = Scope { space: sid.clone(), chan: voice.clone() };
    let state = VoiceMsg::State { joined_at: now_ms(), mute: false, deaf: false, video: false, streaming: false, via: None };
    for p in [&mut a, &mut b] {
        p.get(&m.id(), &AppPayload::Voice { scope: scope.clone(), msg: state.clone() });
        assert_eq!(p.st.view_voice(&voice).len(), 2);
        assert!(!p.st.call_peers().contains(&m.id()));
    }
    // Appli honnête : elle raccroche et explique.
    pump(&mut [&mut a, &mut b, &mut m]);
    assert!(m.st.voice.mine.is_none());
    assert!(m.st.voice_join(&voice, false, false, false).err().unwrap().0.contains("exclu"));
}

// =============================================================== journal des actions

#[test]
fn audit_log_shows_only_what_the_reader_may_see() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b, &mut m]);
    assert!(b.st.audit_log(&sid, None, None, None, 50).is_err(), "sans permission");
    role(&mut a, &sid, &b.id(), &[Permission::ViewAuditLog]);
    let secret = text_channel(&mut a, &sid, "surprise-bob", true);
    let gone = text_channel(&mut a, &sid, "complot-bob", true);
    let public = text_channel(&mut a, &sid, "blagues", false);
    a.st.server_op(&sid, K::UpdateChannel { id: secret.clone(), name: None, topic: Some("sujet secret".into()), ephemeral_seconds: None, slowmode_seconds: None, user_limit: None, overwrites: None }).unwrap();
    a.st.server_op(&sid, K::DeleteChannel { id: gone.clone() }).unwrap();
    a.st.server_op(&sid, K::DeleteChannel { id: public }).unwrap();
    a.st.server_op(&sid, K::UpdateServer { name: Some("La bande".into()), description: None, icon_blob: None, banner_blob: None, allow_unofficial_clients: None }).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let one = m.say(&chan, "bêtise").unwrap();
    let two = a.say(&chan, "faute de frappe").unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    a.st.publish(&chan, MsgOpKind::Delete { msg: one, of: Some(m.id()) }).unwrap();
    a.st.publish(&chan, MsgOpKind::Delete { msg: two, of: None }).unwrap();
    a.st.timeout_member(&sid, &m.id(), Some(600)).unwrap();
    a.st.timeout_member(&sid, &m.id(), None).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);

    let full = a.audit(&sid);
    let seen = b.audit(&sid);
    let text = serde_json::to_string(&seen).unwrap();
    for word in ["surprise", "complot", "secret", &secret, &gone] {
        assert!(!text.contains(word), "« {word} » dans le journal de Bob");
    }
    assert!(serde_json::to_string(&full).unwrap().contains("sujet secret"), "Alice, elle, voit tout");
    let find = |a: &str| seen.iter().find(|e| e.action == a).unwrap_or_else(|| panic!("{a} absente"));
    assert_eq!(find("server_update").details, ["Nom : Les potes → La bande"]);
    assert_eq!(find("channel_delete").target_name.as_deref(), Some("blagues"));
    assert_eq!(find("member_timeout").details, ["Durée : 10 min"]);
    assert_eq!(find("member_timeout_end").target_id, Some(m.id()));
    assert_eq!(find("role_update").details.iter().filter(|d| d.starts_with("Permissions accordées : Voir le journal")).count(), 1);
    let del = find("message_delete");
    assert_eq!((del.user_id.clone(), del.target_id.clone(), del.details.clone()), (a.id(), Some(m.id()), vec!["Salon : #général".to_string()]));
    assert_eq!(seen.iter().filter(|e| e.action == "message_delete").count(), 1, "supprimer son propre message n'est pas une action de modération");
    assert!(seen.windows(2).all(|w| w[0].at >= w[1].at), "du plus récent au plus ancien");

    // Pages et filtres.
    let (mut pages, mut before): (Vec<String>, Option<String>) = (Vec::new(), None);
    loop {
        let p = b.st.audit_log(&sid, None, None, before.as_deref(), 3).unwrap();
        before = p.entries.last().map(|e| e.id.clone());
        pages.extend(p.entries.into_iter().map(|e| e.id));
        if !p.has_more {
            break;
        }
    }
    assert_eq!(pages, seen.iter().map(|e| e.id.clone()).collect::<Vec<_>>());
    assert!(b.st.audit_log(&sid, Some(&m.id()), None, None, 50).unwrap().entries.is_empty());
    let kicks = b.st.audit_log(&sid, None, Some("role_create"), None, 50).unwrap().entries;
    assert!(kicks.len() == 1 && kicks[0].action == "role_create");

    // Rien de tout cela n'était gardé en mémoire seulement.
    let mut b = b.reopen();
    assert_eq!(serde_json::to_string(&b.audit(&sid)).unwrap(), text);
    assert!(b.st.audit_log("sffffffffffffffffffffffffffffffff", None, None, None, 5).is_err());
}

/// Un modérateur dont l'appli cache ses suppressions, ou les attribue à quelqu'un d'autre, ne supprime rien.
#[test]
fn a_moderator_cannot_delete_in_secret() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b, &mut m]);
    role(&mut a, &sid, &m.id(), &[Permission::ManageMessages]);
    pump(&mut [&mut a, &mut b, &mut m]);
    let id = b.say(&chan, "gênant").unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let scope = Scope { space: sid.clone(), chan: chan.clone() };
    for of in [None, Some(a.id()), Some(m.id())] {
        let s = m.forge(&scope, now_ms(), 99, MsgOpKind::Delete { msg: id.clone(), of });
        a.get(&m.id(), &ops(&scope, vec![s]));
    }
    assert_eq!(a.texts(&chan), ["gênant"]);
    assert!(a.audit(&sid).iter().all(|e| e.action != "message_delete"));
    m.st.publish(&chan, MsgOpKind::Delete { msg: id, of: Some(b.id()) }).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    assert!(a.texts(&chan).is_empty());
    let e = a.audit(&sid).into_iter().find(|e| e.action == "message_delete").unwrap();
    assert_eq!((e.user_id, e.target_id), (m.id(), Some(b.id())));
    // Sans la permission, on n'invente pas de suppression.
    let s = b.forge(&scope, now_ms(), 99, MsgOpKind::Delete { msg: format!("m{}", "0".repeat(32)), of: Some(m.id()) });
    a.get(&b.id(), &ops(&scope, vec![s]));
    assert_eq!(a.audit(&sid).iter().filter(|e| e.action == "message_delete").count(), 1);
}

// =============================================================== par les commandes, avec le réseau

struct Full {
    app: Arc<App>,
    _dir: tempfile::TempDir,
    id: String,
}

const PW: &str = "un mot de passe";

impl Full {
    async fn empty() -> Full {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        Full { app, _dir: dir, id: String::new() }
    }
    async fn new(name: &str) -> Full {
        let mut p = Full::empty().await;
        p.id = p.call("createIdentity", json!({ "username": name, "displayName": name, "password": PW })).await["userId"].as_str().unwrap().into();
        p
    }
    async fn run(&self, m: &str, a: Value) -> Result<Value, String> {
        self.app.dispatch(m, a).await.map_err(|e| e.0)
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.run(m, a).await.unwrap_or_else(|e| panic!("{m} : {e}"))
    }
    async fn say(&self, chan: &Value, t: &str) -> Result<Value, String> {
        self.run("sendMessage", json!({ "channelId": chan, "content": t, "filePaths": [] })).await
    }
    async fn count(&self, chan: &Value) -> usize {
        self.run("listMessages", json!({ "channelId": chan, "limit": 100 })).await.map_or(0, |v| v["messages"].as_array().unwrap().len())
    }
    async fn new_server(&self, name: &str) -> Value {
        self.call("createServer", json!({ "name": name, "template": "none", "separateIdentity": null })).await["id"].clone()
    }
    async fn folders(&self) -> Value {
        self.call("getServerFolders", json!({})).await
    }
    async fn order(&self) -> Vec<Value> {
        self.call("listServers", json!({})).await.as_array().unwrap().iter().map(|s| s["id"].clone()).collect()
    }
    async fn timeout_until(&self, sid: &Value, user: &Value) -> Value {
        let l = self.call("listServers", json!({})).await;
        let s = l.as_array().unwrap().iter().find(|s| s["id"] == *sid).unwrap();
        s["members"].as_array().unwrap().iter().find(|m| m["userId"] == *user).unwrap()["timeoutUntil"].clone()
    }
}

async fn until<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(40), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

async fn relay() -> (declined_relay::server::RunningRelay, tempfile::TempDir, String) {
    use declined_relay::server::{self, Config, MailboxService, ManualClock};
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::local_test(dir.path().to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    let run = server::start(c, Arc::new(ManualClock::new(1_900_000_000)), true).await.unwrap();
    let code = MailboxService::create_pairing_code(run.service.data_dir(), 1_900_000_000, 15).unwrap();
    let ticket = format!("{}{}#{}#{code}", declined_relay::common::TICKET_PREFIX, run.public_url, run.endpoint.id().to_z32());
    (run, dir, ticket)
}

/// Une exclusion de quelques secondes, ici sur une identité séparée : elle finit toute seule.
#[tokio::test(flavor = "multi_thread")]
async fn a_short_exclusion_ends_by_itself() {
    let (_r, _d, ticket) = relay().await;
    let (a, b) = (Full::new("alice").await, Full::new("bob").await);
    b.call("addRelay", json!({ "ticket": ticket, "label": "" })).await;
    let sid = b.new_server("Club").await;
    let code = b.call("createServerInvite", json!({ "serverId": sid, "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    let s = a.call("joinServer", json!({ "code": code, "wordsConfirmed": true, "separateIdentity": { "username": "zoe", "displayName": "Zoé" } })).await;
    let chan = |k: &str| s["channels"].as_array().unwrap().iter().find(|c| c["kind"] == k).unwrap()["id"].clone();
    let (text, voice) = (chan("text"), chan("voice"));
    a.say(&text, "bonjour").await.unwrap();
    until("reçu", || async { b.count(&text).await == 1 }).await;
    let zoe = b.call("listMessages", json!({ "channelId": text, "limit": 5 })).await["messages"][0]["authorId"].clone();
    let me = json!(a.id);

    b.call("timeoutMember", json!({ "serverId": sid, "userId": zoe, "seconds": 8 })).await;
    until("exclue", || async { a.timeout_until(&sid, &me).await.is_number() }).await;
    assert!(a.say(&text, "encore").await.unwrap_err().contains("exclu temporairement"));
    assert!(a.run("joinVoice", json!({ "channelId": voice })).await.is_err());
    assert_eq!(a.count(&text).await, 1, "elle lit toujours");
    until("terminée", || async { a.timeout_until(&sid, &me).await.is_null() && b.timeout_until(&sid, &zoe).await.is_null() }).await;
    a.say(&text, "me revoilà").await.unwrap();
    until("reçu après", || async { b.count(&text).await == 2 }).await;

    let log = b.call("listAuditLog", json!({ "serverId": sid, "action": "member_timeout", "limit": 10 })).await;
    assert_eq!((log["entries"][0]["targetId"].clone(), log["hasMore"].as_bool()), (zoe, Some(false)));
    assert!(a.run("listAuditLog", json!({ "serverId": sid, "limit": 10 })).await.is_err(), "sans permission, rien");
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_stay_here_and_never_betray_a_hidden_server() {
    let a = Full::new("alice").await;
    let mut s = Vec::new();
    for n in ["Un", "Deux", "Trois", "Quatre"] {
        s.push(a.new_server(n).await);
    }
    // Le cinquième appartient à une identité séparée : la colonne n'en fait pas une affaire.
    s.push(a.call("createServer", json!({ "name": "Cinq", "template": "none", "separateIdentity": { "username": "zoe", "displayName": "Zoé" } })).await["id"].clone());
    a.call("reorderServers", json!({ "serverIds": s })).await;
    assert_eq!(a.order().await, s);
    let folder = |id: &str, name: &str, l: Vec<&Value>| json!({ "id": id, "name": name, "color": "#5865f2", "serverIds": l, "open": true });
    a.call("setServerFolders", json!({ "folders": [folder("f1", "Jeux", vec![&s[0], &s[1]]), folder("f2", "Famille", vec![&s[2], &s[4], &s[3]])] })).await;
    let all = a.folders().await;
    assert_eq!((all.as_array().unwrap().len(), all[1]["serverIds"].as_array().unwrap().len()), (2, 3));

    a.call("setHiddenCode", json!({ "current": null, "code": "1789" })).await;
    for h in [&s[1], &s[4]] {
        a.call("hideConversation", json!({ "id": h, "hidden": true })).await;
    }
    a.call("closeHidden", json!({})).await;
    let shown = a.folders().await;
    let text = shown.to_string();
    assert!(!text.contains("Jeux") && !text.contains(s[1].as_str().unwrap()) && !text.contains(s[4].as_str().unwrap()), "{text}");
    assert_eq!(shown[0]["serverIds"], json!([s[2], s[3]]));

    // Pendant ce temps : on renomme un dossier et on change l'ordre.
    a.call("setServerFolders", json!({ "folders": [folder("f2", "Proches", vec![&s[2], &s[3]])] })).await;
    a.call("reorderServers", json!({ "serverIds": [s[2], s[3], s[0]] })).await;
    assert_eq!(a.order().await, [s[2].clone(), s[3].clone(), s[0].clone()]);
    a.call("openHidden", json!({ "code": "1789" })).await;
    let back = a.folders().await;
    let by = |id: &str| back.as_array().unwrap().iter().find(|f| f["id"] == id).cloned().unwrap_or_else(|| panic!("{id} perdu : {back}"));
    assert_eq!((by("f1")["name"].clone(), by("f1")["serverIds"].clone()), (json!("Jeux"), json!([s[0], s[1]])));
    assert_eq!((by("f2")["name"].clone(), by("f2")["serverIds"].clone()), (json!("Proches"), json!([s[2], s[4], s[3]])));
    let order = a.order().await;
    let at = |x: &Value| order.iter().position(|o| o == x).unwrap();
    assert!(order.len() == 5 && at(&s[1]) == at(&s[0]) + 1, "juste après celui qui le précédait");

    // Verrouillé puis rouvert, et dans le fichier de secours.
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    a.call("openHidden", json!({ "code": "1789" })).await;
    assert_eq!(a.folders().await, back);
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("secours.declined");
    a.app.paths.allow(&path);
    a.call("exportBackup", json!({ "path": path, "backupPassword": PW, "includeMessages": false })).await;
    a.call("lock", json!({})).await;
    let b = Full::empty().await;
    b.app.paths.allow(&path);
    b.call("importBackup", json!({ "path": path, "backupPassword": PW, "newPassword": PW })).await;
    b.call("openHidden", json!({ "code": "1789" })).await;
    assert_eq!(b.folders().await, back);

    // Un serveur supprimé sort de son dossier.
    b.call("deleteServer", json!({ "serverId": s[0] })).await;
    assert!(!b.folders().await.to_string().contains("Jeux"));
    assert!(b.run("setServerFolders", json!({ "folders": [folder("f9", &"x".repeat(33), vec![&s[2], &s[3]])] })).await.is_err());
}
