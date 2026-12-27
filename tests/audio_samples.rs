use std::path::Path;

use spektherum::core::audio::{AudioDecoder, AudioError, probe_audio};

struct Expected {
    error: AudioError,
    codec_prefix: &'static str,
    bit_rate: i64,
    sample_rate: u32,
    bits_per_sample: u32,
    channels: usize,
    min_duration: f64,
    max_duration: f64,
    min_samples: usize,
    max_samples: usize,
}

#[test]
fn probe_and_decode_audio_samples() {
    let samples_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
    let cases: &[(&str, Expected)] = &[
        (
            "no.file",
            Expected {
                error: AudioError::CannotOpenFile,
                codec_prefix: "",
                bit_rate: 0,
                sample_rate: 0,
                bits_per_sample: 0,
                channels: 0,
                min_duration: 0.0,
                max_duration: 0.0,
                min_samples: 0,
                max_samples: 0,
            },
        ),
        (
            "1ch-96000Hz-24bps.flac",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "FLAC",
                bit_rate: 0,
                sample_rate: 96000,
                bits_per_sample: 24,
                channels: 1,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 9600,
                max_samples: 9600,
            },
        ),
        (
            "2ch-48000Hz-16bps.flac",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "FLAC",
                bit_rate: 0,
                sample_rate: 48000,
                bits_per_sample: 16,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 4800,
                max_samples: 4800,
            },
        ),
        (
            "1ch-96000Hz-24bps.ape",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "Monkey",
                bit_rate: 0,
                sample_rate: 96000,
                bits_per_sample: 24,
                channels: 1,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 9600,
                max_samples: 9600,
            },
        ),
        (
            "2ch-48000Hz-16bps.ape",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "Monkey",
                bit_rate: 0,
                sample_rate: 48000,
                bits_per_sample: 16,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 4800,
                max_samples: 4800,
            },
        ),
        (
            "2ch-44100Hz-16bps.m4a",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "ALAC",
                bit_rate: 0,
                sample_rate: 44100,
                bits_per_sample: 16,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 4410,
                max_samples: 4410,
            },
        ),
        (
            "1ch-96000Hz-24bps.wv",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "WavPack",
                bit_rate: 0,
                sample_rate: 96000,
                bits_per_sample: 24,
                channels: 1,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 9600,
                max_samples: 9600,
            },
        ),
        (
            "2ch-48000Hz-16bps.wv",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "WavPack",
                bit_rate: 0,
                sample_rate: 48000,
                bits_per_sample: 16,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 4800,
                max_samples: 4800,
            },
        ),
        (
            "2ch-44100Hz-16bps.wav",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "PCM",
                bit_rate: 0,
                sample_rate: 44100,
                bits_per_sample: 16,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 4410,
                max_samples: 4410,
            },
        ),
        // MP3 Xing duration is ~0.1306s on FFmpeg <8 and 0.1s on FFmpeg >=8.
        (
            "2ch-44100Hz-128cbr.mp3",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "MP3",
                bit_rate: 128000,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.136,
                min_samples: 4410,
                max_samples: 5760,
            },
        ),
        (
            "2ch-44100Hz-320cbr.mp3",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "MP3",
                bit_rate: 320000,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.136,
                min_samples: 4410,
                max_samples: 5760,
            },
        ),
        (
            "2ch-44100Hz-V0.mp3",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "MP3",
                bit_rate: 201329,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.136,
                min_samples: 4410,
                max_samples: 5760,
            },
        ),
        (
            "2ch-44100Hz-V2.mp3",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "MP3",
                bit_rate: 150124,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.136,
                min_samples: 4410,
                max_samples: 5760,
            },
        ),
        (
            "2ch-44100Hz-q100.m4a",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "AAC",
                bit_rate: 159649,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.118,
                max_duration: 0.129,
                min_samples: 4410,
                max_samples: 5120,
            },
        ),
        (
            "2ch-44100Hz-q5.ogg",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "Vorbis",
                bit_rate: 160000,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.095,
                max_duration: 0.105,
                min_samples: 4200,
                max_samples: 4500,
            },
        ),
        (
            "2ch-44100Hz.dts",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "DCA",
                bit_rate: 1411200,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.115,
                max_duration: 0.125,
                min_samples: 5120,
                max_samples: 5120,
            },
        ),
        (
            "2ch-44100Hz.ac3",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "ATSC A/52",
                bit_rate: 192000,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.099,
                max_duration: 0.110,
                min_samples: 4608,
                max_samples: 4608,
            },
        ),
        (
            "2ch-44100Hz-std.mpc",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "Musepack",
                bit_rate: 0,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.0,
                max_duration: 0.005,
                min_samples: 5760,
                max_samples: 5760,
            },
        ),
        (
            "2ch-44100Hz-v1.wma",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "Windows Media Audio 1",
                bit_rate: 128000,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.133,
                max_duration: 0.143,
                min_samples: 4096,
                max_samples: 4096,
            },
        ),
        (
            "2ch-44100Hz-v2.wma",
            Expected {
                error: AudioError::Ok,
                codec_prefix: "Windows Media Audio 2",
                bit_rate: 128000,
                sample_rate: 44100,
                bits_per_sample: 0,
                channels: 2,
                min_duration: 0.133,
                max_duration: 0.143,
                min_samples: 4096,
                max_samples: 4096,
            },
        ),
    ];

    for (name, exp) in cases {
        let info = probe_audio(&samples_dir.join(name), 0);
        assert_eq!(info.error, exp.error, "error mismatch for {name}");
        assert!(
            info.codec_name.starts_with(exp.codec_prefix),
            "codec mismatch for {name}: got {:?}, expected prefix {:?}",
            info.codec_name,
            exp.codec_prefix
        );
        assert_eq!(info.bit_rate, exp.bit_rate, "bitrate mismatch for {name}");
        assert_eq!(
            info.sample_rate, exp.sample_rate,
            "sample_rate mismatch for {name}"
        );
        assert_eq!(
            info.bits_per_sample, exp.bits_per_sample,
            "bps mismatch for {name}"
        );
        assert_eq!(info.channels, exp.channels, "channels mismatch for {name}");
        assert!(
            info.duration >= exp.min_duration && info.duration <= exp.max_duration,
            "duration mismatch for {name}: got {}, expected {}..={}",
            info.duration,
            exp.min_duration,
            exp.max_duration
        );

        if exp.error.is_ok() {
            let mut decoder = AudioDecoder::open(&info, 0)
                .unwrap_or_else(|e| panic!("failed to open decoder for {name}: {e:?}"));
            let mut buf = Vec::new();
            let mut total = 0usize;
            let mut power = 0.0f64;
            while decoder.read_samples(&mut buf) > 0 {
                total += buf.len();
                for &v in &buf {
                    power += (v as f64) * (v as f64);
                }
            }
            assert!(
                total >= exp.min_samples && total <= exp.max_samples,
                "samples mismatch for {name}: got {total}, expected {}..={}",
                exp.min_samples,
                exp.max_samples
            );
            // All test samples in tests/samples are silent tracks
            let avg_power = power / (total.max(1) as f64);
            assert!(
                avg_power < 1e-4,
                "unexpected non-silent power for {name}: {avg_power}"
            );
        }
    }
}
