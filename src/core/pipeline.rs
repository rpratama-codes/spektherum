use std::f32::consts::PI;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::core::audio::{AudioDecoder, AudioInfo, IntervalSpec, probe_audio};
use crate::core::fft::FftPlan;

pub const DEFAULT_FFT_BITS: u32 = 11;
pub const MIN_FFT_BITS: u32 = 8;
pub const MAX_FFT_BITS: u32 = 14;
pub const MIN_RANGE: i32 = -140;
pub const MAX_RANGE: i32 = 0;
pub const DEFAULT_URANGE: i32 = 0;
pub const DEFAULT_LRANGE: i32 = -120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowFunction {
    #[default]
    Hann,
    Hamming,
    BlackmanHarris,
}

impl WindowFunction {
    pub fn next(self) -> Self {
        match self {
            WindowFunction::Hann => WindowFunction::Hamming,
            WindowFunction::Hamming => WindowFunction::BlackmanHarris,
            WindowFunction::BlackmanHarris => WindowFunction::Hann,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            WindowFunction::Hann => WindowFunction::BlackmanHarris,
            WindowFunction::Hamming => WindowFunction::Hann,
            WindowFunction::BlackmanHarris => WindowFunction::Hamming,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            WindowFunction::Hann => "Hann",
            WindowFunction::Hamming => "Hamming",
            WindowFunction::BlackmanHarris => "Blackman-Harris",
        }
    }

    fn coeff(self, i: usize, coss: &[f32], n: usize) -> f32 {
        match self {
            WindowFunction::Hann => 0.5 * (1.0 - coss[i]),
            WindowFunction::Hamming => 0.53836 - 0.46164 * coss[i],
            WindowFunction::BlackmanHarris => {
                let period = (n - 1).max(1);
                0.35875 - 0.48829 * coss[i] + 0.14128 * coss[(2 * i) % period]
                    - 0.01168 * coss[(3 * i) % period]
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub path: PathBuf,
    pub stream: usize,
    pub channel: usize,
    pub window_function: WindowFunction,
    pub fft_bits: u32,
    pub samples: usize,
}

#[derive(Debug, Clone)]
pub struct PipelineMeta {
    pub info: AudioInfo,
    pub stream: usize,
    pub channel: usize,
    pub fft_size: usize,
    pub window_function: WindowFunction,
}

impl PipelineMeta {
    pub fn description(&self, show_detailed_description: bool) -> String {
        format_description(
            &self.info,
            self.stream,
            self.channel,
            self.fft_size,
            self.window_function,
            show_detailed_description,
        )
    }
}

/// Format the stream properties line displayed above the spectrogram.
pub fn format_description(
    info: &AudioInfo,
    stream: usize,
    channel: usize,
    nfft: usize,
    window_function: WindowFunction,
    show_detailed_description: bool,
) -> String {
    let mut items: Vec<String> = Vec::new();

    if !info.codec_name.is_empty() {
        items.push(info.codec_name.clone());
    }
    if info.bit_rate > 0 {
        items.push(format!("{} kbps", (info.bit_rate + 500) / 1000));
    }
    if info.sample_rate > 0 {
        items.push(format!("{} Hz", info.sample_rate));
    }
    if info.bits_per_sample > 0 && info.bit_rate == 0 {
        if info.bits_per_sample == 1 {
            items.push("1 bit".to_string());
        } else {
            items.push(format!("{} bits", info.bits_per_sample));
        }
    }
    if info.channels > 0 {
        items.push(format!("channel {} / {}", channel + 1, info.channels));
    }
    if show_detailed_description && info.error.is_ok() {
        items.push(format!("W:{nfft}"));
        items.push(format!("F:{}", window_function.name()));
    }

    let desc = items.join(", ");
    let error_string = info.error.message();

    if desc.is_empty() {
        error_string.to_string()
    } else if stream < info.streams && info.streams != 1 {
        format!("Stream {} / {}: {}", stream + 1, info.streams, desc)
    } else if !error_string.is_empty() {
        format!("{error_string}: {desc}")
    } else {
        desc
    }
}

#[derive(Debug, Clone)]
pub enum PipelineEvent {
    Metadata(Box<PipelineMeta>),
    Columns(Vec<(usize, Vec<f32>)>),
    Finished,
}

/// Run the full Spektherum analysis pipeline, calling `on_event` with metadata, batched
/// spectrogram columns, and completion. Respects `cancel` for immediate abort.
pub fn run_pipeline<F>(config: &PipelineConfig, cancel: &Arc<AtomicBool>, mut on_event: F)
where
    F: FnMut(PipelineEvent),
{
    let info = probe_audio(&config.path, config.stream);
    let mut plan = FftPlan::new(config.fft_bits);
    let nfft = plan.input_size();
    let bands = plan.output_size();

    let safe_channel = if info.channels > 0 {
        config.channel.min(info.channels - 1)
    } else {
        0
    };

    let meta = PipelineMeta {
        info: info.clone(),
        stream: config.stream,
        channel: safe_channel,
        fft_size: nfft,
        window_function: config.window_function,
    };

    if cancel.load(Ordering::Relaxed) {
        return;
    }

    on_event(PipelineEvent::Metadata(Box::new(meta)));

    if !info.error.is_ok() || config.samples == 0 {
        on_event(PipelineEvent::Finished);
        return;
    }

    let mut decoder = match AudioDecoder::open(&info, safe_channel) {
        Ok(d) => d,
        Err(_) => {
            on_event(PipelineEvent::Finished);
            return;
        }
    };

    let interval = IntervalSpec::from_info(&info, config.samples);

    let cf = 2.0 * PI / (nfft as f32 - 1.0);
    let coss: Vec<f32> = (0..nfft).map(|i| (cf * i as f32).cos()).collect();
    let window: Vec<f32> = (0..nfft)
        .map(|i| config.window_function.coeff(i, &coss, nfft))
        .collect();

    // Circular buffer holding at least the most recent `nfft` frames.
    let mut ring = vec![0.0f32; nfft];
    let mut ring_pos = 0usize;

    let mut output = vec![0.0f32; bands];
    let mut sample_col = 0usize;
    let mut frames = 0i64;
    let mut num_fft = 0i64;
    let mut acc_error = 0i64;

    let mut chunk = Vec::new();
    let mut batch: Vec<(usize, Vec<f32>)> = Vec::with_capacity(16);
    const BATCH_SIZE: usize = 8;

    'outer: while decoder.read_samples(&mut chunk) > 0 {
        if cancel.load(Ordering::Relaxed) {
            return;
        }

        for &val in &chunk {
            ring[ring_pos] = val;
            ring_pos += 1;
            if ring_pos == nfft {
                ring_pos = 0;
            }
            frames += 1;

            let int_full =
                acc_error < interval.error_base && frames == interval.frames_per_interval;
            let int_over =
                acc_error >= interval.error_base && frames == 1 + interval.frames_per_interval;

            if frames % (nfft as i64) == 0 || ((int_full || int_over) && num_fft == 0) {
                let input = plan.input_mut();
                // Oldest sample in the ring is at `ring_pos`.
                let first_len = nfft - ring_pos;
                for i in 0..first_len {
                    input[i] = ring[ring_pos + i] * window[i];
                }
                for i in 0..ring_pos {
                    input[first_len + i] = ring[i] * window[first_len + i];
                }

                plan.execute();
                num_fft += 1;
                let fft_out = plan.output();
                for i in 0..bands {
                    output[i] += fft_out[i];
                }
            }

            if int_full || int_over {
                if int_over {
                    acc_error -= interval.error_base;
                } else {
                    acc_error += interval.error_per_interval;
                }

                let inv = 1.0 / (num_fft.max(1) as f32);
                for v in &mut output {
                    *v *= inv;
                }

                if sample_col == config.samples {
                    break 'outer;
                }

                batch.push((sample_col, output.clone()));
                sample_col += 1;

                if batch.len() >= BATCH_SIZE {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    on_event(PipelineEvent::Columns(std::mem::take(&mut batch)));
                }

                output.fill(0.0);
                frames = 0;
                num_fft = 0;
            }
        }
    }

    if !batch.is_empty() && !cancel.load(Ordering::Relaxed) {
        on_event(PipelineEvent::Columns(batch));
    }

    if !cancel.load(Ordering::Relaxed) {
        on_event(PipelineEvent::Finished);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::audio::{AudioError, ProbeMetadata};

    fn sample_audio_info() -> AudioInfo {
        AudioInfo {
            path: PathBuf::from("track.flac"),
            error: AudioError::Ok,
            audio_stream_index: 0,
            codec_name: "FLAC".to_string(),
            bit_rate: 0,
            sample_rate: 48_000,
            bits_per_sample: 24,
            streams: 1,
            channels: 2,
            duration: 10.0,
            time_base_num: 1,
            time_base_den: 48_000,
            probe: ProbeMetadata::default(),
        }
    }

    #[test]
    fn window_function_cycling_and_symmetry() {
        let all = [
            WindowFunction::Hann,
            WindowFunction::Hamming,
            WindowFunction::BlackmanHarris,
        ];
        for wf in all {
            assert_eq!(wf.next().prev(), wf);
            assert_eq!(wf.prev().next(), wf);
            assert!(!wf.name().is_empty());

            let n = 64usize;
            let cf = 2.0 * PI / (n as f32 - 1.0);
            let coss: Vec<f32> = (0..n).map(|i| (cf * i as f32).cos()).collect();
            let coeffs: Vec<f32> = (0..n).map(|i| wf.coeff(i, &coss, n)).collect();

            // Endpoints are small, center approaches 1.0
            assert!(coeffs[0] < 0.1, "{wf:?} start coeff {}", coeffs[0]);
            assert!(
                coeffs[n / 2] > 0.99,
                "{wf:?} center coeff {}",
                coeffs[n / 2]
            );
            // Symmetry
            for i in 0..n / 2 {
                assert!(
                    (coeffs[i] - coeffs[n - 1 - i]).abs() < 1e-4,
                    "{wf:?} asymmetry at {i}"
                );
            }
        }
    }

    #[test]
    fn format_description_variants() {
        let info = sample_audio_info();
        assert_eq!(
            format_description(&info, 0, 0, 2048, WindowFunction::Hann, false),
            "FLAC, 48000 Hz, 24 bits, channel 1 / 2"
        );
        assert_eq!(
            format_description(&info, 0, 1, 2048, WindowFunction::Hamming, true),
            "FLAC, 48000 Hz, 24 bits, channel 2 / 2, W:2048, F:Hamming"
        );

        // 1-bit DSD-like audio uses singular "1 bit"
        let mut one_bit = info.clone();
        one_bit.bits_per_sample = 1;
        assert!(
            format_description(&one_bit, 0, 0, 2048, WindowFunction::Hann, false)
                .contains("1 bit,")
        );

        // Lossy bitrate formatting and multi-stream prefix
        let mut mp3 = info.clone();
        mp3.codec_name = "MP3".to_string();
        mp3.bits_per_sample = 0;
        mp3.bit_rate = 159_649;
        mp3.streams = 3;
        assert_eq!(
            format_description(&mp3, 1, 0, 2048, WindowFunction::Hann, false),
            "Stream 2 / 3: MP3, 160 kbps, 48000 Hz, channel 1 / 2"
        );

        // Error without metadata returns bare error message
        let mut missing = info;
        missing.codec_name.clear();
        missing.sample_rate = 0;
        missing.bits_per_sample = 0;
        missing.channels = 0;
        missing.error = AudioError::CannotOpenFile;
        assert_eq!(
            format_description(&missing, 0, 0, 2048, WindowFunction::Hann, true),
            "Cannot open input file"
        );
    }

    #[test]
    fn run_pipeline_missing_file_and_cancellation() {
        let config = PipelineConfig {
            path: PathBuf::from("/nonexistent/spektherum_pipeline_missing.flac"),
            stream: 0,
            channel: 0,
            window_function: WindowFunction::Hann,
            fft_bits: DEFAULT_FFT_BITS,
            samples: 100,
        };

        // Pre-canceled pipeline emits zero events
        let canceled = Arc::new(AtomicBool::new(true));
        let mut events = Vec::new();
        run_pipeline(&config, &canceled, |ev| events.push(ev));
        assert!(events.is_empty());

        // Missing file emits Metadata(CannotOpenFile) then Finished with no Columns
        let active = Arc::new(AtomicBool::new(false));
        run_pipeline(&config, &active, |ev| events.push(ev));
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            PipelineEvent::Metadata(m) if m.info.error == AudioError::CannotOpenFile
        ));
        assert!(matches!(&events[1], PipelineEvent::Finished));
    }
}
