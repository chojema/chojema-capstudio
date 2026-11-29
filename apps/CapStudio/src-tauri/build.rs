fn main() {
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/record_window.m");
        println!("cargo:rerun-if-changed=src/record_audio.m");
        cc::Build::new()
            .files(["src/record_window.m", "src/record_audio.m"])
            .flag("-fobjc-arc")
            .compile("capstudio_capture");
        for framework in ["Foundation", "CoreGraphics", "CoreMedia", "AVFoundation", "AudioToolbox"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,ScreenCaptureKit");
    }
    tauri_build::build()
}
