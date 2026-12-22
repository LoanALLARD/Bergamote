//! La seule connexion de l'app : demander à GitHub le numéro de la dernière version. Rien n'est
//! envoyé sur l'utilisateur ni sur ses fichiers.

use std::time::Duration;

use bergamote_core::update;

/// Une réponse de GitHub pèse quelques dizaines de Ko ; au-delà d'1 Mo, on ne la lit pas.
const MAXIMUM_SIZE: u64 = 1 << 20;

/// La réponse de GitHub, ou `None` s'il ne répond pas. Bloquant : à appeler hors du fil de
/// l'interface.
pub fn fetch() -> Option<String> {
    // Le test de bout en bout remplace l'adresse par la sienne.
    let endpoint = std::env::var("BERGAMOTE_UPDATE_URL").unwrap_or_else(|_| update::ENDPOINT.to_owned());
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).build().into();
    let mut response = agent.get(endpoint).header("User-Agent", "Bergamote").header("Accept", "application/vnd.github+json").call().ok()?;
    response.body_mut().with_config().limit(MAXIMUM_SIZE).read_to_string().ok()
}
