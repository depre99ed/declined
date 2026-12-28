//! Un même compte sur plusieurs appareils (depuis la 1.1.0).
//!
//! Deux publics, jamais mélangés :
//! * mes **correspondants** reçoivent [`AccountExtra`], à la suite de ma carte, et la [`DeviceCard`] de
//!   chacun de mes appareils ajoutés ;
//! * mes **autres appareils** reçoivent des [`OwnMsg`], et eux seuls.

use serde::{Deserialize, Serialize};

use crate::wire::{BuildProof, Bytes, MailboxAddress, Scope, Signed, VoiceMsg};

/// À la suite de `CardExtra`, dans la carte d'un compte qui a (ou a eu) plusieurs appareils. Une 1.0.6
/// l'ignore : elle ne connaît que l'appareil principal, celui de la carte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountExtra {
    /// `RootPublic`.
    pub root: Bytes,
    /// `DeviceList`, signée par cette racine.
    pub list: Bytes,
}

/// Où joindre UN appareil ajouté. Toujours signée par l'identité ; elle ne vaut que si son certificat est
/// dans la liste signée par la racine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceCard {
    pub revision: u64,
    pub bundle: Bytes,
    pub relays: Vec<String>,
    pub direct: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceHello {
    /// `DeviceCard`.
    pub card: Signed,
    pub build: BuildProof,
}

/// Un choix partagé entre mes appareils (lu jusqu'où, muet, dossiers, note…). Le plus récent gagne.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reg {
    pub key: String,
    /// Horloge commune à mes appareils : jamais en retard sur ce qu'ils ont déjà vu.
    pub at: u64,
    pub value: Bytes,
}

/// Une personne, telle que l'appareil principal la connaît.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnContact {
    pub user: String,
    pub card: Signed,
    /// Ce que l'appareil principal a épinglé pour elle.
    pub account: Option<AccountExtra>,
    pub devices: Vec<DeviceHello>,
    pub official: bool,
    pub version: String,
    /// Version de ma liste d'appareils qu'elle a acceptée (0 : aucune, elle ne parle qu'au principal).
    pub knows: u64,
    /// Ses clés ont changé et les mots n'ont pas encore été comparés : rien ne passe.
    pub changed: bool,
}

/// Entre mes appareils. Accepté seulement d'un appareil de MA liste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OwnMsg {
    /// Je me présente : où me joindre, mon nom, et la liste la plus récente que j'aie.
    Hello {
        hello: DeviceHello,
        name: String,
        /// Rien de plus ancien n'est gardé ici (ms) : inutile de me l'envoyer.
        floor: i64,
        list: Bytes,
        /// Du principal : la carte du compte, telle que tout le monde la reçoit.
        card: Option<Signed>,
    },
    /// Du principal : un autre de mes appareils.
    Sibling { hello: DeviceHello, name: String },
    /// Du principal, à un appareil retiré : la liste qui le prouve. Il efface tout.
    Removed { list: Bytes },
    /// D'un appareil ajouté au principal : retire-moi.
    Leave,
    /// Du principal seulement.
    Contact(Box<OwnContact>),
    /// Appareils de mes correspondants qui me connaissent : ce qu'ils envoient m'arrive déjà.
    Met(Vec<[u8; 32]>),
    Regs(Vec<Reg>),
    /// Mes choix, par (empreinte de la clé, date) : l'autre envoie ceux qu'il a en plus récent.
    RegHave(Vec<([u8; 8], u64)>),
    /// Ce que je viens d'envoyer. `to` : personnes que cet appareil ne peut pas joindre lui-même ; le
    /// principal le leur envoie.
    Sent { payload: Bytes, to: Vec<String> },
    /// Du principal seulement : reçu d'une personne qui ne connaît pas l'appareil visé.
    Relayed { from: String, payload: Bytes },
    /// Ce qui manquait à l'autre après comparaison des journaux.
    History(Bytes),
    /// Ma présence en vocal, sur cet appareil.
    Voice { scope: Scope, msg: VoiceMsg },
    /// J'ai répondu, ou refusé : ça ne sonne plus nulle part.
    CallTaken { chan: String },
    /// État d'un de mes messages (2 : distribué, 3 : lu).
    Receipt { chan: String, msg: String, state: u8 },
    /// Baux que j'ai donnés : (personne, `LeaseGrant`).
    Leases(Vec<(String, Bytes)>),
    /// Du principal : une boîte aux lettres à toi, sur mon relais.
    Gift(String),
    /// Où me laisser ce qui m'est destiné quand je suis éteint. `n` ne fait que croître.
    Mailbox { n: u64, addr: Option<MailboxAddress> },
    /// Qui est avec moi dans l'appel que je tiens sur cet appareil : pour le reprendre ailleurs sans perdre personne.
    Room { chan: String, people: Vec<String> },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extra::{after, tail, CardExtra};
    use crate::wire::{Card, Profile};

    /// L'ordre des ajouts est figé : style du profil, puis compte. Une 1.0.6 lit les deux premiers et
    /// ignore la suite.
    #[test]
    fn the_account_follows_the_style_and_older_versions_ignore_it() {
        let card = Card { revision: 7, profile: Profile::default(), bundle: vec![1, 2, 3], relays: vec![], direct: vec![] };
        let extra = CardExtra { name: None, theme: Some([[1, 2, 3], [4, 5, 6]]) };
        let account = AccountExtra { root: vec![7; 5], list: vec![8; 9] };
        let bytes = [crate::encode(&card).unwrap(), tail(&extra), tail(&account)].concat();
        assert_eq!(crate::decode::<Card>(&bytes).unwrap(), card);
        assert_eq!(after::<Card, CardExtra>(&bytes), Some(extra.clone()));
        assert_eq!(after::<(Card, CardExtra), AccountExtra>(&bytes), Some(account));
        // Carte de la 1.0.6, avec ou sans style : pas de compte.
        let old = [crate::encode(&card).unwrap(), tail(&extra)].concat();
        assert_eq!(after::<(Card, CardExtra), AccountExtra>(&old), None);
        assert_eq!(after::<(Card, CardExtra), AccountExtra>(&crate::encode(&card).unwrap()), None);
    }
}
