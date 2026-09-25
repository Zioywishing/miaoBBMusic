fn main() {
    let protoc = protoc_bin_vendored::protoc_bin_path().expect("vendored protoc");
    let proto_root = std::path::PathBuf::from("../proto");
    let schema = proto_root.join("miaobb/v1/hybrid.proto");

    let playback = proto_root.join("miaobb/v2/playback.proto");
    println!("cargo:rerun-if-changed={}", schema.display());
    println!("cargo:rerun-if-changed={}", playback.display());
    let mut config = prost_build::Config::new();
    config.protoc_executable(protoc);
    config.type_attribute(".", "#[derive(serde::Serialize, serde::Deserialize)]");
    config.type_attribute(".", "#[serde(rename_all = \"camelCase\")]");
    config
        .compile_protos(&[schema, playback], &[proto_root])
        .expect("compile Hybrid contracts");
}
