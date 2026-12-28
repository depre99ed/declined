//! La voix d'abord : pendant un appel qui souffre, les fichiers ralentissent d'eux-mêmes.
//!
//! La vidéo se règle déjà sur ce que la voix lui laisse (voir `voice::media`). Les fichiers, eux, passent par d'autres
//! liaisons et prenaient toute la place. Ici, chaque morceau attend son tour : plus l'appel souffre, plus l'attente
//! est longue ; dès qu'il va mieux, elle fond. Jamais d'arrêt complet : un transfert finit toujours. Et si la gêne ne
//! vient pas des fichiers, ils avancent quand même.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::voice::media::Hub;

/// Taille d'un morceau : assez petit pour ne pas boucher une connexion modeste d'un seul coup.
pub const PIECE: usize = 64 << 10;
const REVIEW: Duration = Duration::from_millis(500);
/// Attente par mégaoctet, au pire : environ 1,4 Mbit/s pour tous les fichiers ensemble.
const MOST: f64 = 6.0;

pub struct Calm {
    hub: Arc<Mutex<Hub>>,
    /// Dernier bilan, et l'attente par mégaoctet (secondes).
    pace: Mutex<(Instant, f64)>,
    /// Un seul morceau à la fois quand il faut attendre : quatre transferts ne vont pas quatre fois plus vite.
    turn: tokio::sync::Mutex<()>,
}

/// `strain` : 0 l'appel va bien, 1 il souffre, 2 on s'entend mal.
fn next(wait: f64, strain: u8) -> f64 {
    match strain {
        0 if wait < 0.05 => 0.0,
        0 => wait * 0.8,
        1 => (wait * 1.25).max(0.2).min(MOST / 3.0).max(wait.min(MOST / 3.0)),
        _ => (wait * 2.0).clamp(0.8, MOST),
    }
}

impl Calm {
    pub fn new(hub: Arc<Mutex<Hub>>) -> Self {
        Calm { hub, pace: Mutex::new((Instant::now(), 0.0)), turn: tokio::sync::Mutex::new(()) }
    }

    fn wait(&self) -> f64 {
        let mut p = self.pace.lock().unwrap();
        if p.0.elapsed() >= REVIEW {
            let strain = self.hub.lock().unwrap().strain();
            *p = (Instant::now(), next(p.1, strain));
        }
        p.1
    }

    /// À appeler avant chaque morceau de [`PIECE`] octets. Rend la main tout de suite hors appel, ou si tout va bien.
    pub async fn turn(&self) {
        let wait = self.wait();
        if wait > 0.0 {
            let _one = self.turn.lock().await;
            tokio::time::sleep(Duration::from_secs_f64(wait * PIECE as f64 / (1 << 20) as f64)).await;
        }
    }

    /// Les fichiers sont-ils ralentis en ce moment ?
    #[cfg(test)]
    pub fn slowed(&self) -> bool {
        self.pace.lock().unwrap().1 > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_slow_down_with_the_call_and_recover() {
        let run = |from: f64, strain: u8, n: usize| (0..n).fold(from, |w, _| next(w, strain));
        assert_eq!(run(0.0, 0, 10), 0.0, "rien à ménager");
        assert!(run(0.0, 2, 1) >= 0.8 && run(0.0, 2, 8) == MOST, "vite, mais jamais à l'arrêt");
        assert!((0.2..=MOST / 3.0).contains(&run(0.0, 1, 30)));
        assert!(run(MOST, 1, 1) <= MOST && run(MOST, 0, 40) == 0.0, "tout revient en vingt secondes");
    }
}
