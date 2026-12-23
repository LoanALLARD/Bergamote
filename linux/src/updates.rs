//! La vérification des mises à jour, sans la connexion elle-même (`app/update_source.rs`) : quand
//! vérifier, quelle version proposer, quoi afficher. Rien ne s'installe tout seul : « Mettre à
//! jour » ouvre le téléchargement dans le navigateur.

use std::path::Path;

use bergamote_core::i18n::{self, Language};
use bergamote_core::update::{self, Package, Release};

use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Failed,
}

pub struct Updates {
    current: String,
    package: Package,
    status: Status,
    available: Option<Release>,
    /// La vérification en cours a été demandée : son échec s'affiche.
    asked: bool,
}

/// Le fichier qui convient à l'installation en place : le paquet pose l'app dans `/usr/bin`,
/// l'archive dans le dossier personnel (ou ailleurs).
pub fn package(executable: &Path) -> Package {
    if executable.starts_with("/usr/bin") {
        Package::LinuxDeb
    } else {
        Package::LinuxArchive
    }
}

impl Updates {
    /// Reprend la version à proposer, gardée dans les réglages jusqu'à ce qu'elle soit installée.
    pub fn new(current: &str, package: Package, settings: &Settings) -> Self {
        let available = settings.offered_update.clone().filter(|release| update::is_offered(&release.version, &release.url, current));
        Self { current: current.to_owned(), package, status: Status::Idle, available, asked: false }
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// La version à proposer, à une adresse de Bergamote.
    pub fn available(&self) -> Option<&Release> {
        self.available.as_ref()
    }

    /// Vrai si une requête doit partir. `asked` : l'utilisateur l'a demandée ; sinon une par jour,
    /// et seulement si le réglage est actif.
    pub fn begin(&mut self, asked: bool, now: i64, settings: &Settings) -> bool {
        if self.status == Status::Checking || !(asked || settings.check_updates && update::is_due(now, settings.last_update_check)) {
            return false;
        }
        self.status = Status::Checking;
        self.asked = asked;
        true
    }

    /// La réponse de GitHub, ou `None` s'il ne répond pas. Vrai si les réglages sont à enregistrer.
    pub fn finish(&mut self, answer: Option<&str>, now: i64, settings: &mut Settings) -> bool {
        let latest = answer.and_then(|answer| update::read(answer, self.package));
        self.status = match (&latest, self.asked) {
            (Some(_), _) => Status::UpToDate,
            (None, true) => Status::Failed,
            // Personne n'attend cette réponse : on réessaiera tout seul.
            (None, false) => Status::Idle,
        };
        if let Some(latest) = latest {
            self.available = Some(latest).filter(|release| update::is_offered(&release.version, &release.url, &self.current));
            settings.offered_update = self.available.clone();
        }
        if answer.is_some() {
            settings.last_update_check = now;
        }
        answer.is_some()
    }

    /// Ligne d'état des réglages.
    pub fn status_text(&self, language: Language) -> String {
        let version = [("version", self.current.as_str())];
        match self.status {
            Status::Checking => i18n::tr(language, "update.checking").to_owned(),
            Status::Failed => i18n::tr(language, "update.failed").to_owned(),
            Status::UpToDate if self.available.is_none() => i18n::format(language, "update.up_to_date", &version),
            Status::Idle | Status::UpToDate => i18n::format(language, "update.current", &version),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const HOUR: i64 = 3600;

    fn answer(version: &str) -> String {
        format!(r#"{{"tag_name":"v{version}","assets":[]}}"#)
    }

    fn updates(settings: &Settings) -> Updates {
        Updates::new("0.1.0", Package::LinuxArchive, settings)
    }

    #[test]
    fn a_newer_version_is_offered_until_it_is_installed() {
        let mut settings = Settings::default();
        let mut updates = updates(&settings);
        assert!(updates.begin(false, NOW, &settings));
        assert_eq!(updates.status(), Status::Checking);
        assert!(!updates.begin(true, NOW, &settings), "une seule requête à la fois");
        assert!(updates.finish(Some(&answer("0.2.0")), NOW, &mut settings));
        assert_eq!(updates.available().unwrap().version, "0.2.0");
        assert_eq!(updates.status_text(Language::English), "Version 0.1.0");

        // Relancée, l'app la propose toujours ; une fois installée, plus rien.
        assert!(Updates::new("0.1.0", Package::LinuxDeb, &settings).available().is_some());
        assert!(Updates::new("0.2.0", Package::LinuxDeb, &settings).available().is_none());
        // Une adresse d'ailleurs, glissée dans les réglages, n'est jamais proposée.
        settings.offered_update = Some(Release { version: "9.0.0".into(), url: "https://example.com/bergamote.deb".into(), ..Release::default() });
        assert!(Updates::new("0.1.0", Package::LinuxDeb, &settings).available().is_none());
    }

    #[test]
    fn one_request_a_day_and_none_when_turned_off() {
        let mut settings = Settings::default();
        let mut updates = updates(&settings);
        assert!(updates.begin(false, NOW, &settings));
        updates.finish(Some(&answer("0.1.0")), NOW, &mut settings);
        assert_eq!(updates.status_text(Language::French), "Version 0.1.0 : à jour");
        assert!(!updates.begin(false, NOW + 23 * HOUR, &settings));
        settings.check_updates = false;
        assert!(!updates.begin(false, NOW + 25 * HOUR, &settings));
        assert!(updates.begin(true, NOW + 25 * HOUR, &settings), "« Vérifier » marche quand même");
        assert!(!updates.finish(None, NOW + 25 * HOUR, &mut settings));
        assert_eq!(updates.status(), Status::Failed);
        settings.check_updates = true;
        assert!(updates.begin(false, NOW + 25 * HOUR, &settings));
        updates.finish(None, NOW + 25 * HOUR, &mut settings);
        assert_eq!(updates.status(), Status::Idle, "un échec que personne n'attend ne s'affiche pas");
        assert_eq!(settings.last_update_check, NOW);
    }

    #[test]
    fn the_file_matches_the_installation() {
        assert_eq!(package(Path::new("/usr/bin/bergamote")), Package::LinuxDeb);
        assert_eq!(package(Path::new("/home/camille/.local/bin/bergamote")), Package::LinuxArchive);
    }
}
