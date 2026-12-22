//! cargo run --release -- [avant|apres] [filtre] > traces.json
//! Fait passer un appel simulé (voix, caméra, écran) à travers le réseau simulé et note tout ce qui arrive.
//! La lecture (tampon de gigue réel, module TypeScript) se mesure ensuite avec `node lecture.ts traces.json`.
mod avant;
#[path = "../../../crates/declined-core/src/engine/voice/media.rs"]
mod media;
mod reseau;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use declined_crypto::{CallKey, FrameCrypter};
use iroh::endpoint::{ConnectOptions, Connection, presets};
use iroh::{Endpoint, EndpointAddr, RelayMode, SecretKey, TransportAddr};
use reseau::{Reseau, Sens};
use serde_json::{Value, json};

const ALPN: &[u8] = b"declined/call/1";
const UA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const UB: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

#[derive(Clone)]
enum Hub {
    Avant(Arc<Mutex<avant::Hub>>),
    Apres(Arc<Mutex<media::Hub>>),
}

impl Hub {
    fn send(&self, f: &[u8], rt: &tokio::runtime::Handle) {
        match self {
            Hub::Avant(h) => h.lock().unwrap().send(f, rt),
            Hub::Apres(h) => h.lock().unwrap().send(f, rt),
        }
    }
    fn prepare(&self, uid: &str, mine: &CallKey, theirs: &CallKey, sink: Sink) {
        match self {
            Hub::Avant(h) => {
                let mut h = h.lock().unwrap();
                h.keys(uid, mine, theirs);
                h.sink = Some(sink);
            }
            Hub::Apres(h) => {
                let mut h = h.lock().unwrap();
                h.set_key(mine);
                h.add_key(uid, theirs);
                h.sink = Some(sink);
                h.is_direct = |_| true;
            }
        }
    }
    fn attach(&self, uid: &str, c: Connection) {
        match self {
            Hub::Avant(h) => avant::attach(h, uid, c),
            Hub::Apres(h) => media::attach(h, uid, c),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Voix,
    Tout,
}

struct Cas {
    nom: &'static str,
    duree: f64,
    sens: Sens,
}

fn cas() -> Vec<Cas> {
    let base = Sens { delai: 20.0, gigue: 3.0, rafale: 1.0, debit: vec![(0.0, 40_000.0)], file: 200.0, ..Default::default() };
    let p = |nom, perte, rafale| Cas { nom, duree: 30.0, sens: Sens { perte, rafale, ..base.clone() } };
    let g = |nom, gigue| Cas { nom, duree: 30.0, sens: Sens { gigue, ..base.clone() } };
    let c = |nom, d| Cas { nom, duree: 34.0, sens: Sens { coupures: vec![(10_000.0, d)], ..base.clone() } };
    vec![
        p("parfait", 0.0, 1.0),
        p("perte 2 %", 0.02, 1.0),
        p("perte 5 %", 0.05, 1.0),
        p("perte 10 %", 0.10, 1.0),
        p("perte 20 %", 0.20, 1.0),
        p("rafales 5 %", 0.05, 4.0),
        p("rafales 10 %", 0.10, 4.0),
        g("gigue 50 ms", 50.0),
        g("gigue 150 ms", 150.0),
        Cas { nom: "loin 5 %", duree: 30.0, sens: Sens { delai: 75.0, gigue: 20.0, perte: 0.05, ..base.clone() } },
        Cas { nom: "débit 3 Mbit/s", duree: 30.0, sens: Sens { debit: vec![(0.0, 3_000.0)], ..base.clone() } },
        Cas { nom: "débit 1 Mbit/s", duree: 30.0, sens: Sens { debit: vec![(0.0, 1_000.0)], file: 400.0, ..base.clone() } },
        Cas { nom: "débit en chute", duree: 45.0, sens: Sens { debit: vec![(0.0, 20_000.0), (12_000.0, 2_000.0), (24_000.0, 600.0), (34_000.0, 20_000.0)], file: 300.0, ..base.clone() } },
        c("coupure 2 s", 2_000.0),
        c("coupure 5 s", 5_000.0),
        c("coupure 10 s", 10_000.0),
    ]
}

async fn endpoint(net: &Reseau, seed: u8) -> Endpoint {
    let k = SecretKey::from_bytes(&[seed; 32]);
    Endpoint::builder(presets::Minimal)
        .secret_key(k.clone())
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Disabled)
        .clear_ip_transports()
        .clear_address_lookup()
        .add_custom_transport(net.transport(k.public()))
        .bind()
        .await
        .expect("bind")
}

/// Trame de l'interface : [type][drapeaux][horodatage µs][charge].
fn trame(kind: u8, key: bool, ts_us: u64, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(10 + payload.len());
    f.push(kind);
    f.push(key as u8);
    f.extend_from_slice(&ts_us.to_be_bytes());
    f.extend_from_slice(payload);
    f
}

fn demande(camera: u32, ecran: u32) -> Vec<u8> {
    [camera.to_be_bytes(), ecran.to_be_bytes()].concat()
}

/// Émetteur vidéo simulé : tailles d'images d'un encodeur réel en débit variable.
struct Video {
    kind: u8,
    fps: f64,
    debit: f64,
    seq: u16,
    due: f64,
    last_key: f64,
    want: bool,
    /// Image clé systématique toutes les N ms.
    chaque: f64,
    bits: f64,
    n: u64,
}

impl Video {
    fn new(kind: u8, fps: f64, debit: f64, chaque: f64) -> Self {
        Video { kind, fps, debit, seq: 0, due: 0.0, last_key: -1e9, want: true, chaque, bits: 0.0, n: 0 }
    }
    fn image(&mut self, now: f64) -> Option<(bool, Vec<u8>)> {
        if now < self.due || self.debit < 1.0 {
            return None;
        }
        self.due = (now - 1000.0 / self.fps).max(self.due) + 1000.0 / self.fps;
        let key = (self.want && now - self.last_key > if self.chaque > 1e9 { 500.0 } else { 1000.0 }) || now - self.last_key > self.chaque;
        if key {
            self.want = false;
            self.last_key = now;
        }
        let moy = self.debit / 8.0 / self.fps;
        self.n = self.n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let bruit = 0.6 + 0.8 * ((self.n >> 40) as f64 / (1u64 << 24) as f64);
        // Une image clé pèse ~8 images ; l'encodeur rembourse ensuite ce dépassement.
        let mut taille = if key { moy * 8.0 } else { (moy * bruit - self.bits * 0.1).max(moy * 0.3) };
        self.bits += taille - moy;
        taille = taille.max(120.0);
        let mut p = vec![0x55u8; taille as usize];
        p[0] = 0x10 | key as u8;
        p[1..3].copy_from_slice(&self.seq.to_be_bytes());
        self.seq = self.seq.wrapping_add(1);
        Some((key, p))
    }
}

/// Réception vidéo : même règle que FrameReorder (images dans l'ordre, 220 ms d'attente, image clé demandée).
#[derive(Default)]
struct Recu {
    attente: BTreeMap<u32, (bool, f64)>,
    suivant: Option<u32>,
    haut: u32,
    trou: Option<f64>,
    demande: f64,
    /// Patience devant une image manquante (ms).
    patience: f64,
    manques: u32,
    affichees: Vec<(f64, f64)>,
    octets: u64,
}

impl Recu {
    fn image(&mut self, seq: u16, key: bool, ts: f64, now: f64, n: usize) -> bool {
        self.octets += n as u64;
        let mut ext = (self.haut & !0xffff) + seq as u32;
        if self.haut == 0 {
            ext += 0x10000;
        } else if ext + 0x8000 < self.haut {
            ext += 0x10000;
        } else if ext > self.haut + 0x8000 {
            ext -= 0x10000;
        }
        self.haut = self.haut.max(ext);
        match self.suivant {
            Some(s) if ext < s => return false,
            None if !key => return self.ask(now),
            _ => {}
        }
        if key {
            self.attente.retain(|k, _| *k > ext);
            self.suivant = Some(ext);
        }
        self.attente.insert(ext, (key, ts));
        while let Some((_, t)) = self.suivant.and_then(|s| self.attente.remove(&s)) {
            self.affichees.push((t, now));
            self.suivant = self.suivant.map(|s| s + 1);
        }
        self.trou = if self.attente.is_empty() { None } else { self.trou.or(Some(now)) };
        self.verifie(now)
    }
    fn verifie(&mut self, now: f64) -> bool {
        if self.trou.is_some_and(|t| now - t >= self.patience.max(220.0)) {
            self.manques += 1;
            self.attente.clear();
            self.suivant = None;
            self.trou = None;
            return self.ask(now);
        }
        false
    }
    fn ask(&mut self, now: f64) -> bool {
        if now - self.demande < if self.patience > 0.0 { 400.0 } else { 1000.0 } {
            return false;
        }
        self.demande = now;
        true
    }
    fn bilan(&self, debut: f64, fin: f64) -> Value {
        let v: Vec<_> = self.affichees.iter().filter(|(_, a)| *a >= debut && *a < fin).collect();
        let mut lat: Vec<f64> = v.iter().map(|(t, a)| a - t).collect();
        lat.sort_by(f64::total_cmp);
        let q = |p: f64| lat.get((lat.len() as f64 * p) as usize).copied().unwrap_or(0.0).round();
        let (mut gel, mut long, mut prec) = (0.0, 0.0f64, debut);
        for a in v.iter().map(|(_, a)| *a).chain([fin]) {
            if a - prec > 250.0 {
                gel += a - prec;
            }
            long = long.max(a - prec);
            prec = a;
        }
        json!({ "ips": (v.len() as f64 / (fin - debut) * 10_000.0).round() / 10.0, "retard50": q(0.5), "retard95": q(0.95), "gel": (gel / (fin - debut) * 1000.0).round() / 10.0, "gelMax": long.round(), "abandons": self.manques, "kbps": (self.octets as f64 * 8.0 / fin).round() })
    }
}

#[derive(Default)]
struct Journal {
    /// Voix reçue par B : (numéro, émission ms, arrivée ms, copies embarquées, début, fin).
    audio: Vec<(u32, f64, f64, u8, bool, bool)>,
    video: BTreeMap<u8, Recu>,
    mesures: Vec<Value>,
}

async fn essai(apres: bool, mode: Mode, c: &Cas) -> Value {
    let net = Reseau::new();
    let (ea, eb) = (endpoint(&net, 1).await, endpoint(&net, 2).await);
    // Délais déjà en place pour la connexion ; pertes et limites arrivent avec l'appel.
    let calme = Sens { delai: c.sens.delai, gigue: c.sens.gigue, rafale: 1.0, debit: vec![(0.0, 40_000.0)], file: 200.0, ..Default::default() };
    net.regle(ea.id(), eb.id(), calme.clone(), 1);
    net.regle(eb.id(), ea.id(), calme, 2);
    let to = EndpointAddr::new(eb.id()).with_addrs([TransportAddr::Custom(reseau::addr(eb.id()))]);
    let accept = {
        let eb = eb.clone();
        tokio::spawn(async move {
            let inc = eb.accept().await.unwrap();
            if apres {
                let sc = eb.create_server_config_builder(vec![ALPN.to_vec()]).set_transport_config(media::transport()).build();
                inc.accept_with(Arc::new(sc)).unwrap().await.unwrap()
            } else {
                inc.accept().unwrap().await.unwrap()
            }
        })
    };
    let opt = if apres { ConnectOptions::new().with_transport_config(media::transport()) } else { ConnectOptions::new() };
    let ca = ea.connect_with_opts(to, ALPN, opt).await.unwrap().await.unwrap();
    let cb = accept.await.unwrap();
    let new = || if apres { Hub::Apres(Default::default()) } else { Hub::Avant(Default::default()) };
    let (ha, hb) = (new(), new());
    let (ka, kb) = (CallKey::generate(0), CallKey::generate(0));
    let rt = tokio::runtime::Handle::current();
    let j = Arc::new(Mutex::new(Journal::default()));
    let t0 = Arc::new(Mutex::new(Instant::now()));
    // Comme l'interface : 200 ms + 4 allers-retours, entre 220 et 900 ms.
    let attente = (200.0 + 4.0 * (2.0 * c.sens.delai + c.sens.gigue)).clamp(220.0, 900.0);
    let locales = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let compte = locales.clone();
    // Ce que l'interface d'Alice reçoit : demandes d'image clé, mesures du cœur.
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    ha.prepare(UB, &ka, &kb, Arc::new(move |f| drop(tx.send(f))));
    let sb = {
        let (j, hb, rt, t0) = (j.clone(), Arc::new(Mutex::new(None::<Hub>)), rt.clone(), t0.clone());
        let slot = hb.clone();
        let sink: Sink = Arc::new(move |f| {
            let now = t0.lock().unwrap().elapsed().as_secs_f64() * 1000.0;
            let f = &f[32..];
            if f.len() < 13 {
                return;
            }
            let ts = u64::from_be_bytes(f[2..10].try_into().unwrap()) as f64 / 1000.0;
            let p = &f[10..];
            let mut ask = None;
            {
                let mut j = j.lock().unwrap();
                match f[0] {
                    0 => {
                        let seq = u16::from_be_bytes([p[0], p[1]]) as u32;
                        let k = if p[2] & 4 == 0 { 0 } else if apres { p[4] } else { 1 };
                        j.audio.push((seq, ts, now, k, p[2] & 1 != 0, p[2] & 2 != 0));
                    }
                    k @ (1 | 2) => {
                        let seq = u16::from_be_bytes([p[1], p[2]]);
                        if {
                            let v = j.video.entry(k).or_default();
                            if apres {
                                v.patience = attente;
                            }
                            v
                        }.image(seq, f[1] & 1 != 0, ts, now, f.len()) {
                            ask = Some(k);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(k) = ask {
                // La trame arrive sous le verrou du Hub : on répond depuis une autre tâche.
                if let Some(h) = slot.lock().unwrap().clone() {
                    let rt2 = rt.clone();
                    rt.spawn_blocking(move || h.send(&trame(9, false, 0, &[k]), &rt2));
                }
            }
        });
        (sink, hb)
    };
    hb.prepare(UA, &kb, &ka, sb.0);
    *sb.1.lock().unwrap() = Some(hb.clone());
    ha.attach(UB, ca.clone());
    hb.attach(UA, cb.clone());
    tokio::time::sleep(Duration::from_millis(300)).await;
    net.regle(ea.id(), eb.id(), c.sens.clone(), 11);
    net.regle(eb.id(), ea.id(), c.sens.clone(), 22);
    *t0.lock().unwrap() = net.depart();

    let duree = c.duree * 1000.0;
    // Voix de B vers A : trafic dans l'autre sens, comme en vrai.
    let voix = |hub: Hub, rt: tokio::runtime::Handle, rx: Option<std::sync::mpsc::Receiver<Vec<u8>>>, video: bool, t0: Instant, j: Option<Arc<Mutex<Journal>>>| {
        let compte = compte.clone();
        std::thread::spawn(move || {
            let mut cams = if !video {
                vec![]
            } else if apres {
                vec![Video::new(1, 30.0, 0.0, 1e12), Video::new(2, 30.0, 0.0, 1e12)]
            } else {
                vec![Video::new(1, 30.0, 1_800_000.0, 4000.0), Video::new(2, 30.0, 4_500_000.0, 4000.0)]
            };
            if apres && !video {
                hub.send(&trame(media::LOCAL, false, 0, &demande(0, 0)), &rt);
            }
            let (mut seq, mut k, mut n, mut parle) = (0u32, 1u8, 0u64, false);
            let mut debit_voix = 40_000u32;
            let mut sonde = 0.0;
            loop {
                let now = t0.elapsed().as_secs_f64() * 1000.0;
                if now > duree {
                    return;
                }
                while let Some(f) = rx.as_ref().and_then(|r| r.try_recv().ok()) {
                    let zero = f.len() > 32 && f[..32].iter().all(|b| *b == 0);
                    let body = &f[32..];
                    match body[0] {
                        // (Avant : la demande venue du cœur, d'identité nulle, était ignorée par l'interface.)
                        9 if !zero || apres => {
                            if zero {
                                compte.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                            cams.iter_mut().filter(|c| c.kind == body[10]).for_each(|c| c.want = true)
                        }
                        t if apres && t == media::LOCAL => {
                            let r = &body[10..];
                            let w = |i: usize| u32::from_be_bytes(r[i..i + 4].try_into().unwrap());
                            (debit_voix, k) = (w(8), r[12]);
                            for c in cams.iter_mut() {
                                c.debit = w(if c.kind == 1 { 0 } else { 4 }) as f64;
                                // Même échelle que l'interface : débit, puis définition, puis images/s.
                                c.fps = if c.debit < 250_000.0 { 15.0 } else { 30.0 };
                            }
                            if let Some(j) = &j {
                                let h = |i: usize| u16::from_be_bytes([r[i], r[i + 1]]);
                                j.lock().unwrap().mesures.push(json!([now.round(), h(47), h(49), w(0), w(4), k, debit_voix]));
                            }
                        }
                        _ => {}
                    }
                }
                if apres && now >= sonde {
                    sonde = now + 250.0;
                    let v = if video { (1_800_000, 4_500_000) } else { (0, 0) };
                    hub.send(&trame(media::LOCAL, false, 0, &demande(v.0, v.1)), &rt);
                }
                // Prises de parole de 4 s, silences de 0,6 s.
                let due = n as f64 * 20.0;
                if now >= due {
                    let pos = n % 230;
                    let on = pos < 200;
                    if on {
                        let red = if parle { k.min(pos as u8 % 200) } else { 0 };
                        let one = (debit_voix / 400) as usize;
                        let mut p = Vec::new();
                        p.extend_from_slice(&(seq as u16).to_be_bytes());
                        p.push((pos == 0) as u8 | ((pos == 199) as u8) << 1 | ((red > 0) as u8) << 2);
                        p.push(100);
                        if red > 0 {
                            p.push(red);
                        }
                        p.resize(p.len() + (one + 2) * red as usize + one, 0x33);
                        hub.send(&trame(0, true, (now * 1000.0) as u64, &p), &rt);
                        seq += 1;
                    }
                    parle = on;
                    n += 1;
                }
                for c in cams.iter_mut() {
                    if let Some((key, p)) = c.image(now) {
                        hub.send(&trame(c.kind, key, (now * 1000.0) as u64, &p), &rt);
                    }
                }
                std::thread::sleep(Duration::from_micros(500));
            }
        })
    };
    let start = *t0.lock().unwrap();
    let ta = voix(ha.clone(), rt.clone(), Some(rx), mode == Mode::Tout, start, Some(j.clone()));
    let tb = voix(hb.clone(), rt.clone(), None, false, start, None);
    while start.elapsed().as_secs_f64() * 1000.0 < duree + 500.0 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let now = start.elapsed().as_secs_f64() * 1000.0;
        let ask: Vec<u8> = j.lock().unwrap().video.iter_mut().filter_map(|(k, r)| r.verifie(now).then_some(*k)).collect();
        for k in ask {
            hb.send(&trame(9, false, 0, &[k]), &rt);
        }
    }
    let _ = (ta.join(), tb.join());
    let (n, o, p) = net.compte(ea.id(), eb.id());
    let j = j.lock().unwrap();
    let fin = duree;
    let reprise = |t: f64, l: Vec<f64>| l.into_iter().find(|a| *a >= t).map(|a| (a - t).round());
    let coupe = c.sens.coupures.first().map(|(d, l)| d + l);
    json!({
        "cas": c.nom, "mode": if mode == Mode::Voix { "voix" } else { "voix+caméra+écran" }, "version": if apres { "après" } else { "avant" },
        "duree": duree, "coupure": c.sens.coupures.first(),
        "audio": j.audio, "video": j.video.iter().map(|(k, r)| (if *k == 1 { "camera" } else { "ecran" }.to_string(), r.bilan(1000.0, fin))).collect::<BTreeMap<_, _>>(),
        "repriseVoix": coupe.and_then(|t| reprise(t, j.audio.iter().filter(|a| a.1 >= t - 40.0).map(|a| a.2).collect())),
        "repriseImage": coupe.and_then(|t| reprise(t, j.video.values().next().map(|r| r.affichees.iter().filter(|x| x.0 >= t - 40.0).map(|x| x.1).collect()).unwrap_or_default())),
        "mesures": j.mesures, "sautees": locales.load(std::sync::atomic::Ordering::Relaxed),
        "reseau": { "paquets": n, "kbps": (o as f64 * 8.0 / duree).round(), "perdus": p, "occupe": net.retard() },
        "coupee": ca.close_reason().map(|r| r.to_string()),
    })
}

/// `banc-appels cout` : temps de chiffrement par trame, en µs (médiane et 99e centile), sur un seul fil.
fn cout() {
    let key = CallKey::generate(1);
    for (nom, taille) in [("voix, 100 o", 100), ("voix avec 2 copies, 300 o", 300), ("image caméra, 7,5 Ko", 7_500), ("image écran, 19 Ko", 19_000), ("image clé, 150 Ko", 150_000)] {
        let (mut a, mut b) = (FrameCrypter::new(&key, 1), FrameCrypter::new(&key, 2));
        let f = vec![7u8; taille];
        let (mut t1, mut t2) = (Vec::new(), Vec::new());
        for _ in 0..5000 {
            let t = Instant::now();
            let ct = a.encrypt_frame(&f).unwrap();
            t1.push(t.elapsed().as_nanos() as f64 / 1000.0);
            let t = Instant::now();
            let pt = b.decrypt_frame(&ct).unwrap();
            t2.push(t.elapsed().as_nanos() as f64 / 1000.0);
            assert_eq!(pt.1.len(), taille);
        }
        t1.sort_by(f64::total_cmp);
        t2.sort_by(f64::total_cmp);
        println!("{nom:<28} chiffrer {:>7.1} (p99 {:>7.1})   déchiffrer {:>7.1} (p99 {:>7.1})", t1[2500], t1[4950], t2[2500], t2[4950]);
    }
}

// Jamais de priorité haute ici : avec les boucles du banc, elle a figé tout Windows (21/12/2026).
// Lancer par `python outils/doux.py`, seul, pour des mesures propres.
#[tokio::main(worker_threads = 4)]
async fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|x| x == "cout") {
        return cout();
    }
    let apres = a.first().is_some_and(|x| x == "apres");
    let filtre = a.get(1).cloned().unwrap_or_default();
    let sem = Arc::new(tokio::sync::Semaphore::new(2));
    let mut set = tokio::task::JoinSet::new();
    for (i, mode) in [Mode::Voix, Mode::Tout].into_iter().enumerate() {
        for (n, c) in cas().into_iter().enumerate() {
            let nom = format!("{} {}", if mode == Mode::Voix { "voix" } else { "tout" }, c.nom);
            if !nom.contains(&filtre) {
                continue;
            }
            let sem = sem.clone();
            set.spawn(async move {
                let _p = sem.acquire_owned().await.unwrap();
                // Une mesure faite pendant que le PC était saturé ne vaut rien : on la refait.
                let mut v = essai(apres, mode, &c).await;
                for _ in 0..1 {
                    if v["reseau"]["occupe"].as_f64().unwrap_or(0.0) < 400.0 {
                        break;
                    }
                    v = essai(apres, mode, &c).await;
                }
                eprintln!("{} {}", c.nom, v["reseau"]["occupe"]);
                (i * 100 + n, v)
            });
        }
    }
    let mut out = BTreeMap::new();
    while let Some(r) = set.join_next().await {
        let (k, v) = r.unwrap();
        out.insert(k, v);
    }
    println!("{}", serde_json::to_string(&out.into_values().collect::<Vec<_>>()).unwrap());
}
