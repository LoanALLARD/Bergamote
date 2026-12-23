//! Les mises à jour : quand demander à GitHub le numéro de la dernière version, comment lire sa
//! réponse, et s'il faut proposer cette version. Le cœur ne se connecte à rien : chaque
//! application fait la requête avec les outils de son système et lui confie la réponse.
//!
//! La réponse vient du réseau : on n'en garde qu'un numéro de version bien formé et une adresse
//! qui mène aux téléchargements de Bergamote, jamais ailleurs.

use serde::{Deserialize, Serialize};

/// Dernière version publiée (ni brouillon, ni préversion), en JSON.
pub const ENDPOINT: &str = "https://api.github.com/repos/LoanALLARD/Bergamote/releases/latest";

/// Toute adresse proposée à l'utilisateur commence ainsi.
const DOWNLOADS: &str = "https://github.com/LoanALLARD/Bergamote/releases/";

/// Une vérification par jour.
pub const INTERVAL: i64 = 24 * 60 * 60;

/// Le fichier qui convient à l'installation en place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    MacDiskImage,
    WindowsSetup,
    WindowsPortable,
    LinuxDeb,
    LinuxArchive,
}

impl Package {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "mac-dmg" => Some(Package::MacDiskImage),
            "windows-setup" => Some(Package::WindowsSetup),
            "windows-portable" => Some(Package::WindowsPortable),
            "linux-deb" => Some(Package::LinuxDeb),
            "linux-archive" => Some(Package::LinuxArchive),
            _ => None,
        }
    }

    /// Fin du nom du fichier dans la publication (voir `.github/workflows/release.yml`).
    /// `architecture` : celle du processeur, `x86_64` ou `aarch64`.
    fn suffix(self, architecture: &str) -> String {
        match self {
            Package::MacDiskImage => "-mac.dmg".to_owned(),
            Package::WindowsSetup => "-windows-x64-setup.exe".to_owned(),
            Package::WindowsPortable => "-windows-x64-portable.exe".to_owned(),
            Package::LinuxDeb => format!("_{}.deb", if architecture == "aarch64" { "arm64" } else { "amd64" }),
            Package::LinuxArchive => format!("-linux-{architecture}.tar.gz"),
        }
    }
}

/// Une version publiée et l'adresse où la télécharger.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// Sans le « v » : `0.2.0`.
    pub version: String,
    pub url: String,
    /// Empreinte du fichier, en hexadécimal : une app qui le télécharge elle-même ne l'exécute
    /// que s'il y correspond. Absente quand `url` est une page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Taille du fichier en octets ; 0 si elle est inconnue.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:…`
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    size: u64,
}

/// Lit la réponse de GitHub. L'adresse est celle du fichier `package`, ou la page de la version
/// s'il n'y figure pas. `None` pour une réponse illisible.
pub fn read(answer: &str, package: Package) -> Option<Release> {
    read_for(answer, package, std::env::consts::ARCH)
}

fn read_for(answer: &str, package: Package, architecture: &str) -> Option<Release> {
    let answer: Answer = serde_json::from_str(answer).ok()?;
    let (major, minor, patch) = numbers(&answer.tag_name)?;
    let suffix = package.suffix(architecture);
    let version = format!("{major}.{minor}.{patch}");
    let file = answer.assets.into_iter().find(|asset| asset.name.ends_with(&suffix) && is_trusted(&asset.browser_download_url));
    Some(match file {
        Some(asset) => Release { version, url: asset.browser_download_url, sha256: asset.digest.as_deref().and_then(sha256), size: asset.size },
        None => Release { version, url: format!("{DOWNLOADS}latest"), ..Release::default() },
    })
}

/// L'empreinte annoncée par GitHub (`sha256:…`), si elle est bien formée.
fn sha256(digest: &str) -> Option<String> {
    digest.strip_prefix("sha256:").filter(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())).map(str::to_ascii_lowercase)
}

/// Faut-il proposer cette version ? Seulement si elle est plus récente que la version en place et
/// si son adresse mène aux téléchargements de Bergamote. À vérifier aussi avant d'ouvrir une
/// adresse relue dans les réglages.
pub fn is_offered(version: &str, url: &str, current: &str) -> bool {
    matches!((numbers(version), numbers(current)), (Some(offered), Some(current)) if offered > current) && is_trusted(url)
}

/// Est-ce l'heure de vérifier ? `last_check` : dernière réponse reçue, en secondes depuis 1970 ;
/// 0 si aucune. Une date à venir (horloge reculée) ne bloque pas la vérification.
pub fn is_due(now: i64, last_check: i64) -> bool {
    last_check <= 0 || last_check > now || now - last_check >= INTERVAL
}

/// `v1.2.3`, `1.2.3` ou `1.2` ; `None` pour toute autre forme, préversions comprises.
fn numbers(version: &str) -> Option<(u32, u32, u32)> {
    let version = version.trim();
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let mut next = || match parts.next() {
        Some(part) if !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) => part.parse().ok(),
        _ => None,
    };
    let (major, minor) = (next()?, next()?);
    let patch = match version.matches('.').count() {
        1 => 0,
        2 => next()?,
        _ => return None,
    };
    Some((major, minor, patch))
}

fn is_trusted(url: &str) -> bool {
    url.strip_prefix(DOWNLOADS)
        .is_some_and(|path| !path.contains("..") && path.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"/._-+~%".contains(&byte)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La forme de la réponse de GitHub, réduite à ce qui nous sert et à un peu de ce qu'on ignore.
    fn answer(tag: &str) -> String {
        let version = tag.trim_start_matches('v');
        let assets: Vec<String> = [
            format!("bergamote-{version}-linux-x86_64.tar.gz"),
            format!("Bergamote-{version}-mac.dmg"),
            format!("Bergamote-{version}-mac.zip"),
            format!("Bergamote-{version}-windows-x64-portable.exe"),
            format!("Bergamote-{version}-windows-x64-setup.exe"),
            format!("bergamote_{version}_amd64.deb"),
            "SHA256SUMS.txt".to_owned(),
        ]
        .iter()
        .map(|name| format!(r#"{{"name":"{name}","size":12,"browser_download_url":"{DOWNLOADS}download/{tag}/{name}"}}"#))
        .collect();
        format!(r#"{{"tag_name":"{tag}","draft":false,"html_url":"{DOWNLOADS}tag/{tag}","assets":[{}]}}"#, assets.join(","))
    }

    #[test]
    fn each_installation_gets_its_file() {
        let file = |package, architecture| {
            let release = read_for(&answer("v0.2.0"), package, architecture).unwrap();
            assert_eq!(release.version, "0.2.0");
            release.url.strip_prefix(DOWNLOADS).unwrap().to_owned()
        };
        assert_eq!(file(Package::MacDiskImage, "aarch64"), "download/v0.2.0/Bergamote-0.2.0-mac.dmg");
        assert_eq!(file(Package::WindowsSetup, "x86_64"), "download/v0.2.0/Bergamote-0.2.0-windows-x64-setup.exe");
        assert_eq!(file(Package::WindowsPortable, "x86_64"), "download/v0.2.0/Bergamote-0.2.0-windows-x64-portable.exe");
        assert_eq!(file(Package::LinuxDeb, "x86_64"), "download/v0.2.0/bergamote_0.2.0_amd64.deb");
        assert_eq!(file(Package::LinuxArchive, "x86_64"), "download/v0.2.0/bergamote-0.2.0-linux-x86_64.tar.gz");
        // Pas de fichier pour ce processeur : la page de la dernière version.
        assert_eq!(file(Package::LinuxDeb, "aarch64"), "latest");
        for code in ["mac-dmg", "windows-setup", "windows-portable", "linux-deb", "linux-archive"] {
            assert!(Package::from_code(code).is_some(), "{code}");
        }
        assert_eq!(Package::from_code("zip"), None);
    }

    #[test]
    fn the_fingerprint_of_the_file_comes_along() {
        let hash = "0123456789abcdef".repeat(4);
        let with = |digest: &str| {
            let url = format!("{DOWNLOADS}download/v0.3.0/Bergamote-0.3.0-windows-x64-setup.exe");
            let answer = format!(
                r#"{{"tag_name":"v0.3.0","assets":[{{"name":"Bergamote-0.3.0-windows-x64-setup.exe","size":75385298,"digest":{digest},"browser_download_url":"{url}"}}]}}"#
            );
            read(&answer, Package::WindowsSetup).unwrap()
        };
        let release = with(&format!(r#""sha256:{}""#, hash.to_uppercase()));
        assert_eq!((release.sha256.as_deref(), release.size), (Some(hash.as_str()), 75_385_298));
        for wrong in ["null", r#""sha256:abcd""#, r#""sha512:0123""#, &format!(r#""sha256:{}""#, "z".repeat(64))] {
            assert_eq!(with(wrong).sha256, None, "{wrong}");
        }
        // Une page n'a pas d'empreinte : il n'y a rien à télécharger soi-même.
        assert_eq!(read(&answer("v0.3.0"), Package::MacDiskImage).unwrap().sha256, None);
        assert_eq!(serde_json::to_string(&Release { version: "0.3.0".into(), url: "u".into(), ..Release::default() }).unwrap(), r#"{"version":"0.3.0","url":"u"}"#);
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        let url = format!("{DOWNLOADS}latest");
        let offered = |version: &str, current: &str| is_offered(version, &url, current);
        assert!(offered("0.2.0", "0.1.0"));
        assert!(offered("0.10.0", "0.9.9"), "les nombres se comparent, pas le texte");
        assert!(offered("v1.0", "0.9.0"));
        assert!(!offered("0.1.0", "0.1.0"));
        assert!(!offered("0.1.0", "0.2.0"), "jamais de retour en arrière");
        for wrong in ["", "0.2.0-beta", "1", "1.2.3.4", "1..2", "+1.2.3", "9999999999.0.0"] {
            assert!(!offered(wrong, "0.1.0"), "{wrong}");
        }
    }

    #[test]
    fn an_answer_cannot_lead_elsewhere() {
        for url in [
            "https://example.com/Bergamote-0.2.0-mac.dmg",
            "http://github.com/LoanALLARD/Bergamote/releases/latest",
            "https://github.com/LoanALLARD/Bergamote/releases/../../../other/project",
            "https://github.com/LoanALLARD/Bergamote/releases/latest?next=https://example.com",
            "https://github.com/LoanALLARD/Bergamote/releases/latest\" & calc",
            "file:///Applications/Calculator.app",
            "",
        ] {
            assert!(!is_offered("9.0.0", url, "0.1.0"), "{url}");
        }
        // Un fichier au bon nom mais à une autre adresse est ignoré.
        let foreign = r#"{"tag_name":"v9.0.0","assets":[{"name":"Bergamote-9.0.0-mac.dmg","browser_download_url":"https://example.com/Bergamote-9.0.0-mac.dmg"}]}"#;
        assert_eq!(read(foreign, Package::MacDiskImage).unwrap().url, format!("{DOWNLOADS}latest"));
        // Réponses illisibles : rien à proposer.
        for wrong in ["", "{", "[]", r#"{"message":"API rate limit exceeded"}"#, r#"{"tag_name":"nightly","assets":[]}"#] {
            assert_eq!(read(wrong, Package::MacDiskImage), None, "{wrong}");
        }
    }

    #[test]
    fn one_check_a_day() {
        let now = 1_800_000_000;
        assert!(is_due(now, 0));
        assert!(!is_due(now, now));
        assert!(!is_due(now, now - INTERVAL + 1));
        assert!(is_due(now, now - INTERVAL));
        assert!(is_due(now, now + 3600), "horloge reculée");
    }
}
