//! Compression de vidéos avec FFmpeg, s'il est installé (`ffmpeg` et `ffprobe` dans le PATH) :
//! image à l'endroit, réduite, réencodée en H.264 et AAC dans un fichier MP4. La taille et les
//! débits viennent du cœur partagé. Les métadonnées de l'original (lieu, appareil) ne sont pas
//! recopiées.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use bergamote_core::video::{self, Level, Plan, Source};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Ffmpeg {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    /// Encodeur H.264 disponible : celui de référence, sinon celui des distributions qui l'excluent.
    encoder: &'static str,
    /// Sait ramener une vidéo HDR en couleurs standard.
    tone_mapping: bool,
}

/// Ce qu'on a lu d'une vidéo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub source: Source,
    pub channels: u32,
    pub hdr: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoError {
    Cancelled,
    Unreadable,
    Write,
}

/// Une vidéo HDR (HLG ou PQ) ramenée en couleurs standard, que tous les lecteurs affichent bien.
const TONE_MAPPING: &str = "zscale=t=linear:npl=203,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,";

impl Ffmpeg {
    /// Cherche FFmpeg dans le PATH, avec de quoi encoder en H.264 et en AAC.
    pub fn find() -> Option<Self> {
        let path = std::env::var_os("PATH")?;
        let program = |name: &str| std::env::split_paths(&path).map(|folder| folder.join(name)).find(|path| path.is_file());
        let (ffmpeg, ffprobe) = (program("ffmpeg")?, program("ffprobe")?);
        let names = |kind: &str| -> Option<Vec<String>> {
            let listing = Command::new(&ffmpeg).args(["-hide_banner", kind]).stdin(Stdio::null()).output().ok()?;
            Some(String::from_utf8_lossy(&listing.stdout).lines().filter_map(|line| line.split_whitespace().nth(1)).map(str::to_owned).collect())
        };
        let encoders = names("-encoders")?;
        let has = |list: &[String], name: &str| list.iter().any(|known| known == name);
        let encoder = ["libx264", "libopenh264"].into_iter().find(|name| has(&encoders, name))?;
        if !has(&encoders, "aac") {
            return None;
        }
        let filters = names("-filters").unwrap_or_default();
        Some(Self { ffmpeg, ffprobe, encoder, tone_mapping: has(&filters, "zscale") && has(&filters, "tonemap") })
    }

    /// Dimensions à l'endroit, cadence, durée, son. `None` si ce n'est pas une vidéo lisible.
    pub fn probe(&self, path: &Path) -> Option<Info> {
        let output = Command::new(&self.ffprobe)
            .args(["-v", "error", "-show_entries"])
            .arg("format=duration:stream=codec_type,width,height,avg_frame_rate,channels,color_transfer:stream_disposition=attached_pic:stream_side_data=rotation")
            .args(["-of", "json"])
            .arg(file_url(path))
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let size = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
        output.status.success().then(|| read_info(&serde_json::from_slice(&output.stdout).ok()?, size))?
    }

    /// Écrit la vidéo compressée dans `output`. `progress` reçoit la part accomplie, de 0 à 1.
    pub fn compress(&self, path: &Path, output: &Path, info: &Info, plan: &Plan, progress: &dyn Fn(f64), cancelled: &AtomicBool) -> Result<(), VideoError> {
        let tone_mapping = if info.hdr && self.tone_mapping { TONE_MAPPING } else { "" };
        let rate = plan.video_bitrate;
        let mut command = Command::new(&self.ffmpeg);
        command.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(file_url(path));
        // La première piste vidéo (pas une pochette) et la première piste sonore, s'il y en a une.
        command.args(["-map", "0:V:0"]);
        command.args(["-vf", &format!("{tone_mapping}scale={}:{}:flags=lanczos,setsar=1,format=yuv420p", plan.width, plan.height)]);
        command.args(["-c:v", self.encoder, "-b:v", &rate.to_string(), "-maxrate", &(rate / 2 * 3).to_string(), "-bufsize", &(rate * 2).to_string()]);
        if self.encoder == "libx264" {
            command.args(["-preset", "medium", "-profile:v", "high"]);
        }
        if plan.audio_bitrate > 0 {
            let mono = info.channels == 1;
            let bitrate = if mono { plan.audio_bitrate / 2 } else { plan.audio_bitrate };
            command.args(["-map", "0:a:0", "-c:a", "aac", "-ar", "48000", "-ac", if mono { "1" } else { "2" }, "-b:a", &bitrate.to_string()]);
        }
        command.args(["-map_metadata", "-1", "-map_chapters", "-1", "-movflags", "+faststart", "-f", "mp4"]);
        command.args(["-stats_period", "0.2", "-progress", "pipe:1"]).arg(file_url(output));
        let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| VideoError::Write)?;

        // Les messages d'erreur sont lus à part : un tube plein bloquerait FFmpeg.
        let errors = child.stderr.take().map(|mut stderr| {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = stderr.read_to_string(&mut text);
                text
            })
        });
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if cancelled.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    break;
                }
                if let (Some(time), true) = (line.strip_prefix("out_time_us=").and_then(|time| time.trim().parse::<f64>().ok()), info.source.duration > 0.0) {
                    progress((time / 1e6 / info.source.duration).clamp(0.0, 0.999));
                }
            }
        }
        let status = child.wait();
        let messages = errors.and_then(|thread| thread.join().ok()).unwrap_or_default();
        if cancelled.load(Ordering::Relaxed) {
            return Err(VideoError::Cancelled);
        }
        if status.is_ok_and(|status| status.success()) {
            progress(1.0);
            return Ok(());
        }
        // Disque plein, dossier protégé… ou vidéo abîmée.
        let writing = ["No space left", "Permission denied", "Read-only"].iter().any(|reason| messages.contains(reason));
        Err(if writing { VideoError::Write } else { VideoError::Unreadable })
    }
}

/// Vidéo à produire pour ce niveau, ou `None` s'il n'y a rien à gagner.
pub fn plan(info: &Info, level: &str) -> Option<Plan> {
    video::plan(&info.source, Level::from_id(level).unwrap_or(Level::Medium))
}

/// `file:` devant le chemin : un nom comme « 12:30.mp4 » n'est pas pris pour un protocole, ni
/// « -y.mp4 » pour une option.
fn file_url(path: &Path) -> OsString {
    let mut url = OsString::from("file:");
    url.push(path);
    url
}

fn read_info(probe: &Value, size: u64) -> Option<Info> {
    let streams = probe["streams"].as_array()?;
    let of_type = |kind: &'static str| streams.iter().filter(move |stream| stream["codec_type"] == kind);
    let video = of_type("video").find(|stream| stream["disposition"]["attached_pic"] != 1)?;
    let side = |name: &str| video[name].as_u64().and_then(|value| u32::try_from(value).ok()).filter(|value| *value > 0);
    let (mut width, mut height) = (side("width")?, side("height")?);
    // Un téléphone filme souvent couché, avec une rotation d'un quart de tour.
    let rotation = video["side_data_list"].as_array().into_iter().flatten().find_map(|data| data["rotation"].as_f64()).unwrap_or(0.0);
    if (rotation / 90.0).round() as i64 % 2 != 0 {
        (width, height) = (height, width);
    }
    let frame_rate = video["avg_frame_rate"].as_str().and_then(|rate| rate.split_once('/')).and_then(|(images, seconds)| {
        let (images, seconds) = (images.parse::<f64>().ok()?, seconds.parse::<f64>().ok()?);
        (seconds > 0.0).then_some(images / seconds)
    });
    let audio = of_type("audio").next();
    Some(Info {
        source: Source {
            width,
            height,
            frame_rate: frame_rate.unwrap_or(0.0),
            duration: probe["format"]["duration"].as_str().and_then(|duration| duration.parse().ok()).unwrap_or(0.0),
            size,
            has_audio: audio.is_some(),
        },
        channels: audio.and_then(|stream| stream["channels"].as_u64()).unwrap_or(0) as u32,
        hdr: matches!(video["color_transfer"].as_str(), Some("arib-std-b67" | "smpte2084")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_ffprobe_says() {
        let probe: Value = serde_json::from_str(
            r#"{"streams":[
                {"codec_type":"video","width":600,"height":600,"avg_frame_rate":"0/0","disposition":{"attached_pic":1}},
                {"codec_type":"audio","channels":1,"avg_frame_rate":"0/0","disposition":{"attached_pic":0}},
                {"codec_type":"video","width":3840,"height":2160,"avg_frame_rate":"30000/1001","color_transfer":"arib-std-b67","disposition":{"attached_pic":0},"side_data_list":[{"rotation":-90}]}
            ],"format":{"duration":"12.500000"}}"#,
        )
        .unwrap();
        let info = read_info(&probe, 1000).unwrap();
        assert_eq!((info.source.width, info.source.height), (2160, 3840), "la pochette est ignorée, la rotation appliquée");
        assert!((info.source.frame_rate - 29.97).abs() < 0.01);
        assert_eq!((info.source.duration, info.source.size, info.source.has_audio, info.channels, info.hdr), (12.5, 1000, true, 1, true));
        // Ni image, ni dimensions : pas une vidéo.
        for wrong in [r#"{}"#, r#"{"streams":[]}"#, r#"{"streams":[{"codec_type":"audio"}]}"#, r#"{"streams":[{"codec_type":"video","width":0,"height":0}]}"#] {
            assert_eq!(read_info(&serde_json::from_str(wrong).unwrap(), 0), None, "{wrong}");
        }
        assert_eq!(file_url(Path::new("/tmp/12:30.mp4")), OsString::from("file:/tmp/12:30.mp4"));
    }
}
