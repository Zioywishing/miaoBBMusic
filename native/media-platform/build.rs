use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/decoder.c");
    println!("cargo:rerun-if-env-changed=MIAOBB_FFMPEG_BUILD_DIR");
    if std::env::var_os("CARGO_FEATURE_DECODER").is_none() {
        return;
    }
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let android = std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "android";
    let build = std::env::var_os("MIAOBB_FFMPEG_BUILD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            root.join(if android {
                "target/media-toolchain/android"
            } else {
                "target/media-toolchain/linux"
            })
        });
    println!("cargo:rerun-if-changed={}",build.join("config.h").display());
    for lib in ["avfilter","avformat","avcodec","swresample","swscale","avutil"] {println!("cargo:rerun-if-changed={}",build.join(format!("lib{lib}/lib{lib}.a")).display());}
    let source = root.join("target/media-toolchain/ffmpeg-7.1.5");
    assert!(
        build.join("config.h").exists(),
        "Build the pinned media toolchain before compiling the decoder"
    );
    for variable in ["MIAOBB_VA_INCLUDE_DIR","MIAOBB_VA_LIBRARY_DIR"] {println!("cargo:rerun-if-env-changed={variable}");}
    let mut compiler = cc::Build::new();
    if let Some(path)=std::env::var_os("MIAOBB_VA_INCLUDE_DIR") {compiler.include(path);}
    compiler
        .file("src/decoder.c")
        .include(&build)
        .include(&source)
        .include(root.join("packages/plugin-contracts/include"))
        .flag_if_supported("-std=c11");
    if android && std::env::var_os("CC_aarch64_linux_android").is_none() {
        let sdk = std::env::var_os("ANDROID_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap()).join("Android/Sdk")
            });
        let ndk = std::env::var_os("ANDROID_NDK_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| sdk.join("ndk/27.0.12077973"));
        compiler.compiler(
            ndk.join("toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang"),
        );
    }
    if android {compiler.file("src/android_gpu.c");println!("cargo:rerun-if-changed=src/android_gpu.c");}
    else {compiler.file("src/linux_gpu.c").flag_if_supported("-D_GNU_SOURCE");println!("cargo:rerun-if-changed=src/linux_gpu.c");}
    compiler.compile("miaobb_decoder");
    for lib in ["avfilter", "avformat", "avcodec", "swresample", "swscale", "avutil"] {
        println!(
            "cargo:rustc-link-search=native={}",
            build.join(format!("lib{lib}")).display()
        );
        println!("cargo:rustc-link-lib=static={lib}");
    }
    println!("cargo:rustc-link-lib=m");
    println!("cargo:rustc-link-lib=dl");
    if android {for lib in ["mediandk","android","EGL","GLESv3"] {println!("cargo:rustc-link-lib={lib}");}}
    if !android {
        println!("cargo:rustc-link-lib=pthread");
        println!("cargo:rustc-link-lib=EGL");
        println!("cargo:rustc-link-lib=GLESv2");
        if std::fs::read_to_string(build.join("config.h")).unwrap_or_default().contains("#define CONFIG_LIBDRM 1") {println!("cargo:rustc-link-lib=drm");}
        if std::fs::read_to_string(build.join("config.h")).unwrap_or_default().contains("#define CONFIG_VAAPI 1") {
            for lib in ["va","va-drm"] {println!("cargo:rustc-link-lib={lib}");}
            if let Some(path)=std::env::var_os("MIAOBB_VA_LIBRARY_DIR") {println!("cargo:rustc-link-search=native={}",PathBuf::from(path).display());}
        }
    }
}
