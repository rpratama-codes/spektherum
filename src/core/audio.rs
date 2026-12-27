use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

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
    duration: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProbeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    codec_long_name: Option<String>,
    sample_rate: Option<String>,
    channels: Option<usize>,
    bits_per_sample: Option<u32>,
    bits_per_raw_sample: Option<String>,
    bit_rate: Option<String>,
    duration: Option<String>,
    time_base: Option<String>,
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

    let output = match Command::new("ffprobe")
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

    let mut bit_rate = s
        .bit_rate
        .as_deref()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);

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
        let mut child = Command::new("ffmpeg")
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
}
