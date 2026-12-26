fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        // LLVM-MinGW uses the dynamic loader from the pinned WebView2 SDK.
        let output = std::process::Command::new(std::env::var_os("CARGO").unwrap())
            .args([
                "metadata",
                "--offline",
                "--locked",
                "--format-version",
                "1",
                "--filter-platform",
                &std::env::var("TARGET").unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let meta: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let sdk = meta["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "webview2-com-sys")
            .unwrap();
        let dll = std::path::Path::new(sdk["manifest_path"].as_str().unwrap())
            .parent()
            .unwrap()
            .join("x64/WebView2Loader.dll");
        println!("cargo:rustc-env=LUMACUE_LOADER={}", dll.display());
        println!("cargo:rustc-link-arg=-Wl,--delayload=WebView2Loader.dll");
    }
    println!("cargo:rerun-if-changed=desktop/LumaCue.ico");
    println!("cargo:rerun-if-changed=desktop/lumacue.rc");
    embed_resource::compile("desktop/lumacue.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
