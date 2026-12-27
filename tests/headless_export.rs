use std::path::Path;

use spektherum::cli::run_headless_png;
use spektherum::config::Preferences;

#[test]
fn headless_export_writes_valid_png() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/2ch-48000Hz-16bps.flac");
    let out =
        std::env::temp_dir().join(format!("spektherum_export_test_{}.png", std::process::id()));
    let _ = std::fs::remove_file(&out);

    let prefs = Preferences::default();
    run_headless_png(&sample, &out, 640, 400, &prefs).expect("headless PNG export should succeed");

    let img = image::open(&out).expect("output should be a valid PNG image");
    assert_eq!(img.width(), 640);
    assert_eq!(img.height(), 400);

    let _ = std::fs::remove_file(&out);
}

#[test]
fn headless_export_rejects_same_input_and_output_path() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/2ch-48000Hz-16bps.flac");
    let prefs = Preferences::default();
    let err = run_headless_png(&sample, &sample, 640, 400, &prefs)
        .expect_err("exporting over the input file must fail");
    assert!(err.contains("is same as FILE"));
}
