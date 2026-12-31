use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    Ok,
    CannotOpenFile,
    NoStreams,
    NoAudio,
    NoDecoder,
    NoDuration,
    NoChannels,
    CannotOpenDecoder,
}

impl AudioError {
    pub fn is_ok(self) -> bool {
        self == AudioError::Ok
    }

    pub fn message(self) -> &'static str {
        match self {
            AudioError::Ok => "",
            AudioError::CannotOpenFile => "Cannot open input file",
            AudioError::NoStreams => "Cannot find stream info",
            AudioError::NoAudio => "The file contains no audio streams",
            AudioError::NoDecoder => "Cannot find decoder",
            AudioError::NoDuration => "Unknown duration",
            AudioError::NoChannels => "No audio channels",
            AudioError::CannotOpenDecoder => "Cannot open decoder",
        }
    }
}

/// A single metadata tag extracted from `ffprobe` (preserving both raw key and display label).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeTag {
    pub key: String,
    pub label: String,
    pub value: String,
}

/// Detailed container, stream, and tag metadata extracted from `ffprobe`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProbeMetadata {
    pub format_name: String,
    pub format_long_name: String,
    pub file_size: u64,
    pub format_bit_rate: i64,
    pub total_streams: usize,
    pub codec_short_name: String,
    pub profile: String,
    pub sample_fmt: String,
    pub channel_layout: String,
    pub stream_bit_rate: i64,
    pub tags: Vec<ProbeTag>,
}

#[derive(Debug, Clone)]
pub struct AudioInfo {
    pub path: PathBuf,
    pub error: AudioError,
    pub audio_stream_index: usize,
    pub codec_name: String,
    pub bit_rate: i64,
    pub sample_rate: u32,
    pub bits_per_sample: u32,
    pub streams: usize,
    pub channels: usize,
    pub duration: f64,
    pub time_base_num: i64,
    pub time_base_den: i64,
    pub probe: ProbeMetadata,
}

impl AudioInfo {
    fn with_error(path: PathBuf, error: AudioError) -> Self {
        Self {
            path,
            error,
            audio_stream_index: 0,
            codec_name: String::new(),
            bit_rate: 0,
            sample_rate: 0,
            bits_per_sample: 0,
            streams: 0,
            channels: 0,
            duration: 0.0,
            time_base_num: 1,
            time_base_den: 1,
            probe: ProbeMetadata::default(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct ProbeOutput {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    #[serde(default)]
    format: Option<ProbeFormat>,
}

#[derive(Debug, Deserialize)]
struct ProbeFormat {
    format_name: Option<String>,
    format_long_name: Option<String>,
    duration: Option<String>,
    size: Option<String>,
    bit_rate: Option<String>,
    nb_streams: Option<usize>,
    #[serde(default)]
    tags: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct ProbeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    codec_long_name: Option<String>,
    profile: Option<String>,
    sample_fmt: Option<String>,
    sample_rate: Option<String>,
    channels: Option<usize>,
    channel_layout: Option<String>,
    bits_per_sample: Option<u32>,
    bits_per_raw_sample: Option<String>,
    bit_rate: Option<String>,
    duration: Option<String>,
    time_base: Option<String>,
    #[serde(default)]
    tags: BTreeMap<String, serde_json::Value>,
}

fn json_value_to_string(v: &serde_json::Value) -> Option<String> {
    let raw = match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => return None,
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn format_tag_label(key: &str) -> String {
    let normalized = key.trim().replace('_', " ");
    let lower = normalized.to_ascii_lowercase();
    match lower.as_str() {
        "album artist" | "albumartist" => return "Album Artist".to_string(),
        "isrc" => return "ISRC".to_string(),
        "bpm" => return "BPM".to_string(),
        _ => {}
    }

    let is_uniform_case = normalized
        .chars()
        .all(|c| !c.is_ascii_alphabetic() || c.is_ascii_lowercase())
        || normalized
            .chars()
            .all(|c| !c.is_ascii_alphabetic() || c.is_ascii_uppercase());

    if !is_uniform_case {
        return normalized;
    }

    normalized
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    format!(
                        "{}{}",
                        first.to_uppercase(),
                        chars.as_str().to_ascii_lowercase()
                    )
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn merge_probe_tags(
    format_tags: Option<&BTreeMap<String, serde_json::Value>>,
    stream_tags: &BTreeMap<String, serde_json::Value>,
) -> Vec<ProbeTag> {
    const PRIORITY_KEYS: &[&str] = &[
        "title",
        "artist",
        "album",
        "album_artist",
        "albumartist",
        "date",
        "year",
        "track",
        "disc",
        "genre",
        "composer",
        "performer",
        "publisher",
        "encoder",
        "comment",
    ];

    let mut seen = HashSet::new();
    let mut entries: Vec<(String, ProbeTag)> = Vec::new();

    for source in [format_tags, Some(stream_tags)].into_iter().flatten() {
        for (k, v) in source {
            let Some(val) = json_value_to_string(v) else {
                continue;
            };
            let trimmed_key = k.trim();
            let lower = trimmed_key.to_ascii_lowercase();
            if lower.is_empty() || !seen.insert(lower.clone()) {
                continue;
            }
            entries.push((
                lower,
                ProbeTag {
                    key: trimmed_key.to_string(),
                    label: format_tag_label(trimmed_key),
                    value: val,
                },
            ));
        }
    }

    entries.sort_by(|a, b| {
        let pa = PRIORITY_KEYS
            .iter()
            .position(|&p| p == a.0)
            .unwrap_or(usize::MAX);
        let pb = PRIORITY_KEYS
            .iter()
            .position(|&p| p == b.0)
            .unwrap_or(usize::MAX);
        pa.cmp(&pb).then_with(|| a.0.cmp(&b.0))
    });

    entries.into_iter().map(|(_, tag)| tag).collect()
}

/// Normalizes a user-edited metadata key for `ffmpeg -metadata key=value`.
/// Returns `None` if the key is empty or contains invalid characters.
pub fn normalize_metadata_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('=')
        || trimmed.contains('\0')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
    {
        return None;
    }
    let normalized = trimmed.split_whitespace().collect::<Vec<_>>().join("_");
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

fn resolve_media_tool(tool: &str) -> PathBuf {
    // 1. Check alongside the running executable (e.g. bundled inside a macOS .app).
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let bundled = dir.join(tool);
        if bundled.is_file() {
            return bundled;
        }
    }

    // 2. Respect PATH first so user/CI-installed tools take precedence.
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(tool);
            if candidate.is_file() {
                return candidate;
            }
        }
    }

    // 3. Fallback to standard macOS package manager paths when launched from Finder/LaunchServices
    // with a minimal PATH (/usr/bin:/bin:/usr/sbin:/sbin).
    #[cfg(target_os = "macos")]
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
        let candidate = Path::new(dir).join(tool);
        if candidate.is_file() {
            return candidate;
        }
    }

    PathBuf::from(tool)
}

static META_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Losslessly writes metadata `tags` to `path` via `ffmpeg` stream copy (`-c copy`)
/// using an atomic temporary file replacement in the same directory.
pub fn write_audio_metadata(path: &Path, tags: &[(String, String)]) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("File not found: {}", path.display()));
    }

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
        .ok_or_else(|| "Cannot save metadata: file has no extension".to_string())?;

    let seq = META_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(
        ".spektherum_meta_tmp_{}_{}.{ext}",
        std::process::id(),
        seq
    ));

    let mut cmd = Command::new(resolve_media_tool("ffmpeg"));
    cmd.args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(path)
        .args([
            "-map",
            "0",
            "-c",
            "copy",
            "-map_metadata",
            "-1",
            "-map_metadata:s:a",
            "-1",
        ]);

    if ext.eq_ignore_ascii_case("mp3") {
        cmd.args(["-id3v2_version", "3"]);
    }

    for (raw_key, raw_val) in tags {
        let Some(key) = normalize_metadata_key(raw_key) else {
            continue;
        };
        let val = raw_val.trim();
        if val.is_empty() {
            continue;
        }
        cmd.arg("-metadata").arg(format!("{key}={val}"));
    }

    let output = cmd
        .arg(&tmp_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to invoke ffmpeg: {e}"))?;

    if !output.status.success() {
        let _ = fs::remove_file(&tmp_path);
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            format!("ffmpeg exited with {}", output.status)
        } else {
            stderr
        };
        return Err(detail);
    }

    let tmp_meta = fs::metadata(&tmp_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to inspect output file: {e}")
    })?;
    if tmp_meta.len() == 0 {
        let _ = fs::remove_file(&tmp_path);
        return Err("ffmpeg produced an empty output file".to_string());
    }

    if let Ok(orig_meta) = fs::metadata(path) {
        let _ = fs::set_permissions(&tmp_path, orig_meta.permissions());
    }

    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to replace file: {e}"));
    }

    Ok(())
}

fn parse_time_base(tb: Option<&str>, fallback_den: u32) -> (i64, i64) {
    if let Some(s) = tb
        && let Some((num_s, den_s)) = s.split_once('/')
        && let (Ok(num), Ok(den)) = (num_s.parse::<i64>(), den_s.parse::<i64>())
        && num > 0
        && den > 0
    {
        return (num, den);
    }
    (1, fallback_den.max(1) as i64)
}

/// Probe an audio file with `ffprobe` and extract stream metadata for the given
/// 0-based audio stream index.
pub fn probe_audio(path: &Path, stream: usize) -> AudioInfo {
    if !path.is_file() {
        return AudioInfo::with_error(path.to_path_buf(), AudioError::CannotOpenFile);
    }

    let output = match Command::new(resolve_media_tool("ffprobe"))
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    {
        Ok(out) => out,
        Err(_) => return AudioInfo::with_error(path.to_path_buf(), AudioError::CannotOpenFile),
    };

    if !output.status.success() || output.stdout.is_empty() {
        return AudioInfo::with_error(path.to_path_buf(), AudioError::CannotOpenFile);
    }

    let parsed: ProbeOutput = match serde_json::from_slice(&output.stdout) {
        Ok(p) => p,
        Err(_) => return AudioInfo::with_error(path.to_path_buf(), AudioError::NoStreams),
    };

    if parsed.streams.is_empty() {
        return AudioInfo::with_error(path.to_path_buf(), AudioError::NoStreams);
    }

    let audio_streams: Vec<&ProbeStream> = parsed
        .streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("audio"))
        .collect();

    let streams_count = audio_streams.len();
    if streams_count == 0 || stream >= streams_count {
        return AudioInfo::with_error(path.to_path_buf(), AudioError::NoAudio);
    }

    let s = audio_streams[stream];

    let short_codec = s.codec_name.as_deref().unwrap_or("");
    let codec_name = s
        .codec_long_name
        .as_deref()
        .filter(|n| !n.is_empty())
        .or(s.codec_name.as_deref())
        .unwrap_or("")
        .to_string();

    if codec_name.is_empty() {
        return AudioInfo::with_error(path.to_path_buf(), AudioError::NoDecoder);
    }

    let sample_rate = s
        .sample_rate
        .as_deref()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);

    let raw_stream_bit_rate = s
        .bit_rate
        .as_deref()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let mut bit_rate = raw_stream_bit_rate;

    let mut bits_per_sample = s
        .bits_per_raw_sample
        .as_deref()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    if bits_per_sample == 0 {
        bits_per_sample = s.bits_per_sample.unwrap_or(0);
    }

    // Match Spek-X rules: these decoders set both bps and bitrate.
    if matches!(short_codec, "aac" | "musepack8" | "wmav1" | "wmav2") {
        bits_per_sample = 0;
    }
    if bits_per_sample > 0 {
        bit_rate = 0;
    }

    let channels = s.channels.unwrap_or(0);

    let duration_opt = s
        .duration
        .as_deref()
        .and_then(|v| v.parse::<f64>().ok())
        .or_else(|| {
            parsed
                .format
                .as_ref()
                .and_then(|f| f.duration.as_deref())
                .and_then(|v| v.parse::<f64>().ok())
        });

    let mut error = AudioError::Ok;
    let duration = match duration_opt {
        Some(d) if d.is_finite() => d,
        _ => {
            error = AudioError::NoDuration;
            0.0
        }
    };

    if error.is_ok() && channels == 0 {
        error = AudioError::NoChannels;
    }

    let (time_base_num, time_base_den) = parse_time_base(s.time_base.as_deref(), sample_rate);

    let fmt = parsed.format.as_ref();
    let file_size = fmt
        .and_then(|f| f.size.as_deref())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or_else(|| std::fs::metadata(path).map(|m| m.len()).unwrap_or(0));
    let format_bit_rate = fmt
        .and_then(|f| f.bit_rate.as_deref())
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let total_streams = fmt
        .and_then(|f| f.nb_streams)
        .unwrap_or(parsed.streams.len());
    let profile = s
        .profile
        .as_deref()
        .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("unknown"))
        .unwrap_or("")
        .to_string();
    let tags = merge_probe_tags(fmt.map(|f| &f.tags), &s.tags);

    let probe = ProbeMetadata {
        format_name: fmt.and_then(|f| f.format_name.clone()).unwrap_or_default(),
        format_long_name: fmt
            .and_then(|f| f.format_long_name.clone())
            .unwrap_or_default(),
        file_size,
        format_bit_rate,
        total_streams,
        codec_short_name: short_codec.to_string(),
        profile,
        sample_fmt: s.sample_fmt.clone().unwrap_or_default(),
        channel_layout: s.channel_layout.clone().unwrap_or_default(),
        stream_bit_rate: raw_stream_bit_rate,
        tags,
    };

    AudioInfo {
        path: path.to_path_buf(),
        error,
        audio_stream_index: stream,
        codec_name,
        bit_rate,
        sample_rate,
        bits_per_sample,
        streams: streams_count,
        channels,
        duration,
        time_base_num,
        time_base_den,
        probe,
    }
}

/// Computes Bresenham-style interval pacing parameters for column sampling.
pub struct IntervalSpec {
    pub frames_per_interval: i64,
    pub error_per_interval: i64,
    pub error_base: i64,
}

impl IntervalSpec {
    pub fn from_info(info: &AudioInfo, samples: usize) -> Self {
        let samples = samples.max(1) as i128;
        let rate = (info.sample_rate as i128) * (info.time_base_num as i128);
        let duration_ticks =
            (info.duration * info.time_base_den as f64 / info.time_base_num as f64) as i128;
        let error_base = samples * (info.time_base_den as i128);
        if error_base <= 0 {
            return Self {
                frames_per_interval: 0,
                error_per_interval: 0,
                error_base: 1,
            };
        }
        let numerator = duration_ticks * rate;
        let frames_per_interval = (numerator / error_base).max(0) as i64;
        let error_per_interval = (numerator % error_base).max(0) as i64;
        Self {
            frames_per_interval,
            error_per_interval,
            error_base: error_base as i64,
        }
    }
}

/// Streaming single-channel `f32` audio decoder backed by `ffmpeg`.
pub struct AudioDecoder {
    child: Child,
    reader: BufReader<ChildStdout>,
    channels: usize,
    channel: usize,
    raw_buf: Vec<u8>,
}

impl AudioDecoder {
    pub fn open(info: &AudioInfo, channel: usize) -> Result<Self, AudioError> {
        if !info.error.is_ok() {
            return Err(info.error);
        }
        if channel >= info.channels {
            return Err(AudioError::NoChannels);
        }

        let map_spec = format!("0:a:{}", info.audio_stream_index);
        let mut child = Command::new(resolve_media_tool("ffmpeg"))
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(&info.path)
            .args([
                "-map",
                &map_spec,
                "-vn",
                "-sn",
                "-dn",
                "-f",
                "f32le",
                "-acodec",
                "pcm_f32le",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| AudioError::CannotOpenDecoder)?;

        let stdout = child.stdout.take().ok_or(AudioError::CannotOpenDecoder)?;

        // Buffer aligned to whole multi-channel frames (4 bytes per f32 * channels).
        let frame_bytes = 4 * info.channels;
        let frames_per_chunk = 4096usize;
        let raw_buf = vec![0u8; frame_bytes * frames_per_chunk];

        Ok(Self {
            child,
            reader: BufReader::with_capacity(frame_bytes * frames_per_chunk, stdout),
            channels: info.channels,
            channel,
            raw_buf,
        })
    }

    /// Reads the next chunk of normalized `f32` samples for the selected channel into `out`.
    /// Returns the number of samples appended (`0` on EOF).
    pub fn read_samples(&mut self, out: &mut Vec<f32>) -> usize {
        out.clear();
        let frame_bytes = 4 * self.channels;
        let mut filled = 0usize;

        // Read at least one complete multi-channel frame (or hit EOF).
        while filled < frame_bytes {
            match self.reader.read(&mut self.raw_buf[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(_) => return 0,
            }
        }

        let complete_frames = filled / frame_bytes;
        let remainder = filled % frame_bytes;

        // If we got partial bytes of the next frame, read the rest of that single frame
        // so the stream stays frame-aligned.
        let mut extra_frame = false;
        if remainder > 0 {
            let mut tail = vec![0u8; frame_bytes];
            tail[..remainder].copy_from_slice(&self.raw_buf[filled - remainder..filled]);
            let mut pos = remainder;
            while pos < frame_bytes {
                match self.reader.read(&mut tail[pos..]) {
                    Ok(0) => break,
                    Ok(n) => pos += n,
                    Err(_) => break,
                }
            }
            if pos == frame_bytes {
                let start = self.channel * 4;
                let sample = f32::from_le_bytes([
                    tail[start],
                    tail[start + 1],
                    tail[start + 2],
                    tail[start + 3],
                ]);
                out.reserve(complete_frames + 1);
                for f in 0..complete_frames {
                    let off = f * frame_bytes + start;
                    out.push(f32::from_le_bytes([
                        self.raw_buf[off],
                        self.raw_buf[off + 1],
                        self.raw_buf[off + 2],
                        self.raw_buf[off + 3],
                    ]));
                }
                out.push(sample);
                extra_frame = true;
            }
        }

        if !extra_frame {
            let start = self.channel * 4;
            out.reserve(complete_frames);
            for f in 0..complete_frames {
                let off = f * frame_bytes + start;
                out.push(f32::from_le_bytes([
                    self.raw_buf[off],
                    self.raw_buf[off + 1],
                    self.raw_buf[off + 2],
                    self.raw_buf[off + 3],
                ]));
            }
        }

        out.len()
    }
}

impl Drop for AudioDecoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_error_ok_and_messages() {
        assert!(AudioError::Ok.is_ok());
        assert!(AudioError::Ok.message().is_empty());

        let errors = [
            AudioError::CannotOpenFile,
            AudioError::NoStreams,
            AudioError::NoAudio,
            AudioError::NoDecoder,
            AudioError::NoDuration,
            AudioError::NoChannels,
            AudioError::CannotOpenDecoder,
        ];
        for err in errors {
            assert!(!err.is_ok());
            assert!(!err.message().is_empty());
        }
    }

    #[test]
    fn parse_time_base_valid_and_fallbacks() {
        assert_eq!(parse_time_base(Some("1/48000"), 44100), (1, 48000));
        assert_eq!(parse_time_base(Some("1001/30000"), 44100), (1001, 30000));
        assert_eq!(parse_time_base(Some("0/48000"), 44100), (1, 44100));
        assert_eq!(parse_time_base(Some("1/0"), 44100), (1, 44100));
        assert_eq!(parse_time_base(Some("-1/48000"), 44100), (1, 44100));
        assert_eq!(parse_time_base(Some("invalid"), 44100), (1, 44100));
        assert_eq!(parse_time_base(None, 44100), (1, 44100));
        assert_eq!(parse_time_base(None, 0), (1, 1));
    }

    #[test]
    fn interval_spec_exact_and_fractional_pacing() {
        let mut info = AudioInfo::with_error(PathBuf::from("test.flac"), AudioError::Ok);
        info.sample_rate = 48_000;
        info.duration = 10.0;
        info.time_base_num = 1;
        info.time_base_den = 48_000;

        let exact = IntervalSpec::from_info(&info, 480);
        assert_eq!(exact.frames_per_interval, 1000);
        assert_eq!(exact.error_per_interval, 0);
        assert_eq!(exact.error_base, 480 * 48_000);

        let frac = IntervalSpec::from_info(&info, 700);
        assert_eq!(frac.frames_per_interval, 480_000 / 700);
        assert!(frac.error_per_interval > 0);
        assert!(frac.error_per_interval < frac.error_base);

        // Zero samples clamps safely to 1
        let clamped = IntervalSpec::from_info(&info, 0);
        assert_eq!(clamped.frames_per_interval, 480_000);

        // Non-positive time_base_den returns safe defaults
        info.time_base_den = 0;
        let zero_den = IntervalSpec::from_info(&info, 100);
        assert_eq!(zero_den.frames_per_interval, 0);
        assert_eq!(zero_den.error_base, 1);
    }

    #[test]
    fn probe_nonexistent_and_decoder_validation() {
        let info = probe_audio(Path::new("/nonexistent/spektherum_missing_file.flac"), 0);
        assert_eq!(info.error, AudioError::CannotOpenFile);
        assert!(matches!(
            AudioDecoder::open(&info, 0),
            Err(AudioError::CannotOpenFile)
        ));

        let mut ok_info = AudioInfo::with_error(PathBuf::from("dummy.wav"), AudioError::Ok);
        ok_info.channels = 2;
        assert!(matches!(
            AudioDecoder::open(&ok_info, 2),
            Err(AudioError::NoChannels)
        ));
    }

    #[test]
    fn merge_probe_tags_orders_and_deduplicates() {
        let mut fmt_tags = BTreeMap::new();
        fmt_tags.insert("ARTIST".to_string(), serde_json::json!("The Band"));
        fmt_tags.insert("title".to_string(), serde_json::json!(" Track One "));
        fmt_tags.insert("album_artist".to_string(), serde_json::json!("Various"));
        fmt_tags.insert("empty".to_string(), serde_json::json!("   "));
        fmt_tags.insert("custom_z".to_string(), serde_json::json!(42));

        let mut stream_tags = BTreeMap::new();
        stream_tags.insert("artist".to_string(), serde_json::json!("Duplicate"));
        stream_tags.insert("encoder".to_string(), serde_json::json!("LAME3.99r"));
        stream_tags.insert("ReplayGain".to_string(), serde_json::json!("-6.5 dB"));

        let merged = merge_probe_tags(Some(&fmt_tags), &stream_tags);
        assert_eq!(
            merged,
            vec![
                ProbeTag {
                    key: "title".to_string(),
                    label: "Title".to_string(),
                    value: "Track One".to_string(),
                },
                ProbeTag {
                    key: "ARTIST".to_string(),
                    label: "Artist".to_string(),
                    value: "The Band".to_string(),
                },
                ProbeTag {
                    key: "album_artist".to_string(),
                    label: "Album Artist".to_string(),
                    value: "Various".to_string(),
                },
                ProbeTag {
                    key: "encoder".to_string(),
                    label: "Encoder".to_string(),
                    value: "LAME3.99r".to_string(),
                },
                ProbeTag {
                    key: "custom_z".to_string(),
                    label: "Custom Z".to_string(),
                    value: "42".to_string(),
                },
                ProbeTag {
                    key: "ReplayGain".to_string(),
                    label: "ReplayGain".to_string(),
                    value: "-6.5 dB".to_string(),
                },
            ]
        );
    }

    #[test]
    fn normalize_metadata_key_cleans_and_validates() {
        assert_eq!(normalize_metadata_key("title"), Some("title".to_string()));
        assert_eq!(
            normalize_metadata_key("  Album   Artist "),
            Some("Album_Artist".to_string())
        );
        assert_eq!(normalize_metadata_key("   "), None);
        assert_eq!(normalize_metadata_key("bad=key"), None);
        assert_eq!(normalize_metadata_key("bad\nkey"), None);
    }

    #[test]
    fn write_audio_metadata_rejects_missing_file() {
        let res = write_audio_metadata(
            Path::new("/nonexistent/spektherum_meta_missing.flac"),
            &[("title".to_string(), "Test".to_string())],
        );
        assert!(res.is_err());
    }
}
