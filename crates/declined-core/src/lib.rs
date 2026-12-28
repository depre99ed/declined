//! Cœur de l'appli : modèle exposé à l'interface, état répliqué des serveurs et des salons,
//! stockage chiffré, réseau pair-à-pair. Aucune primitive cryptographique ici (voir declined-crypto).

pub mod ids;
pub mod model;
pub mod server_state;
pub mod channel_log;
pub mod store;
pub mod net;
pub mod app;
pub mod disk;
pub mod hook_formats;
pub mod hook_http;
pub mod engine;
pub mod guard;
pub mod personas;
pub mod phone;
pub mod rich;
pub mod folders;
