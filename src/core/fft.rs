use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

/// Number of frequency bins for an FFT of `2^bits` samples.
pub fn bits_to_bands(bits: u32) -> usize {
    (1usize << (bits - 1)) + 1
}

/// Real-to-complex FFT plan computing power spectrum magnitudes in dBFS.
pub struct FftPlan {
    input_size: usize,
    output_size: usize,
    fft: Arc<dyn RealToComplex<f64>>,
    input: Vec<f32>,
    work: Vec<f64>,
    spectrum: Vec<Complex<f64>>,
    scratch: Vec<Complex<f64>>,
    output: Vec<f32>,
}

impl FftPlan {
    pub fn new(nbits: u32) -> Self {
        let input_size = 1usize << nbits;
        let output_size = bits_to_bands(nbits);
        let mut planner = RealFftPlanner::<f64>::new();
        let fft = planner.plan_fft_forward(input_size);
        let scratch = fft.make_scratch_vec();
        let spectrum = fft.make_output_vec();
        let input = vec![0.0; input_size];
        let work = vec![0.0; input_size];
        let output = vec![0.0; output_size];

        Self {
            input_size,
            output_size,
            fft,
            input,
            work,
            spectrum,
            scratch,
            output,
        }
    }

    pub fn input_size(&self) -> usize {
        self.input_size
    }

    pub fn output_size(&self) -> usize {
        self.output_size
    }

    pub fn input_mut(&mut self) -> &mut [f32] {
        &mut self.input
    }

    pub fn output(&self) -> &[f32] {
        &self.output
    }

    pub fn execute(&mut self) {
        for (dst, &src) in self.work.iter_mut().zip(self.input.iter()) {
            *dst = f64::from(src);
        }

        self.fft
            .process_with_scratch(&mut self.work, &mut self.spectrum, &mut self.scratch)
            .expect("realfft input/output sizes are valid");

        let n = self.input_size as f64;
        let n2 = n * n;

        // DC component
        let dc = self.spectrum[0].re;
        self.output[0] = (10.0 * (dc * dc / n2).log10()) as f32;

        // Nyquist component
        let nyq_idx = self.input_size / 2;
        let nyq = self.spectrum[nyq_idx].re;
        self.output[nyq_idx] = (10.0 * (nyq * nyq / n2).log10()) as f32;

        // Intermediate bins
        for i in 1..nyq_idx {
            let c = self.spectrum[i];
            self.output[i] = (10.0 * ((c.re * c.re + c.im * c.im) / n2).log10()) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const FFT_BITS_MIN: u32 = 4;
    const FFT_BITS_MAX: u32 = 15;

    #[test]
    fn test_bits_to_bands_and_nyquist() {
        assert_eq!(bits_to_bands(8), 129);
        assert_eq!(bits_to_bands(11), 1025);
        assert_eq!(bits_to_bands(14), 8193);

        // Alternating +1 / -1 puts all energy at the Nyquist bin (0.0 dB)
        let mut plan = FftPlan::new(8);
        for (i, slot) in plan.input_mut().iter_mut().enumerate() {
            *slot = if i % 2 == 0 { 1.0 } else { -1.0 };
        }
        plan.execute();
        let nyq = plan.output_size() - 1;
        assert!((plan.output()[nyq] - 0.0).abs() < 1e-5);
        assert!(plan.output()[..nyq].iter().all(|&v| v <= -1e12));
    }

    #[test]
    fn test_fft_const() {
        for nbits in FFT_BITS_MIN..=FFT_BITS_MAX {
            let mut plan = FftPlan::new(nbits);
            assert_eq!(plan.input_size(), 1 << nbits);
            assert_eq!(plan.output_size(), (1 << nbits) / 2 + 1);

            // Zero input -> silence (-inf dB)
            plan.input_mut().fill(0.0);
            plan.execute();
            assert!(plan.output().iter().all(|&v| v <= -1e12));

            // DC input -> 0.0 dB at bin 0, silence elsewhere
            plan.input_mut().fill(1.0);
            plan.execute();
            assert!((plan.output()[0] - 0.0).abs() < 1e-5);
            assert!(plan.output()[1..].iter().all(|&v| v <= -1e12));
        }
    }

    #[test]
    fn test_fft_sine() {
        for nbits in FFT_BITS_MIN..=FFT_BITS_MAX {
            let mut plan = FftPlan::new(nbits);
            let n = plan.input_size();
            let mut k = 1usize;
            while k < n / 2 {
                for (i, slot) in plan.input_mut().iter_mut().enumerate() {
                    *slot = (k as f64 * i as f64 * 2.0 * PI / n as f64).sin() as f32;
                }
                plan.execute();
                assert_eq!((plan.output()[k] * 100.0) as i32, -602);
                for (i, &val) in plan.output().iter().enumerate() {
                    if i == k {
                        continue;
                    }
                    assert!(
                        val <= -150.0,
                        "expected silence at bin {i} for k={k}, nbits={nbits}, got {val}"
                    );
                }
                k *= 2;
            }
        }
    }
}
