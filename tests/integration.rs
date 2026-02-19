use std::path::{Path, PathBuf};
use std::process::Command;

fn read_glb_json(path: &Path) -> serde_json::Value {
    let bytes = std::fs::read(path).expect("read glb");
    assert!(bytes.len() >= 20);
    let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    assert_eq!(magic, 0x46546C67);
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    assert_eq!(version, 2);

    let mut off = 12;
    let json_len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
    let json_ty = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
    assert_eq!(json_ty, 0x4E4F534A);
    off += 8;
    let json_bytes = &bytes[off..off + json_len];
    let json_str = std::str::from_utf8(json_bytes).expect("utf8");
    serde_json::from_str(json_str).expect("json parse")
}

fn glb_counts(j: &serde_json::Value) -> (usize, usize, usize, usize) {
    let nodes = j["nodes"].as_array().map(|a| a.len()).unwrap_or(0);
    let meshes = j["meshes"].as_array().map(|a| a.len()).unwrap_or(0);
    let materials = j["materials"].as_array().map(|a| a.len()).unwrap_or(0);
    let accessors = j["accessors"].as_array().map(|a| a.len()).unwrap_or(0);
    (nodes, meshes, materials, accessors)
}

fn skin_bone_names(j: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    let skins = match j["skins"].as_array() {
        Some(s) if !s.is_empty() => s,
        _ => return out,
    };
    let joints = skins[0]["joints"].as_array().cloned().unwrap_or_default();
    for ji in joints {
        if let Some(idx) = ji.as_u64() {
            if let Some(name) = j["nodes"][idx as usize]["name"].as_str() {
                out.push(name.to_string());
            }
        }
    }
    out
}

fn run_case(input: &Path, reference: &Path, tag: &str) {
    let exe = env!("CARGO_BIN_EXE_gfbmdl-rs");
    let out_path: PathBuf = std::env::temp_dir().join(format!("gfbmdl_rs_{tag}.glb"));
    let status = Command::new(exe)
        .arg(input)
        .arg(&out_path)
        .status()
        .expect("run converter");
    assert!(status.success());

    let ours_json = read_glb_json(&out_path);
    let ref_json = read_glb_json(reference);

    let (on, om, oma, oa) = glb_counts(&ours_json);
    let (rn, rm, rma, ra) = glb_counts(&ref_json);

    assert_eq!(on, rn, "nodes count mismatch");
    assert_eq!(om, rm, "meshes count mismatch");
    assert_eq!(oma, rma, "materials count mismatch");
    assert_eq!(oa, ra, "accessors count mismatch");

    let ours_bones = skin_bone_names(&ours_json);
    let ref_bones = skin_bone_names(&ref_json);
    assert_eq!(ours_bones, ref_bones, "bone names mismatch");

    let ours_size = std::fs::metadata(&out_path).unwrap().len() as f64;
    let ref_size = std::fs::metadata(reference).unwrap().len() as f64;
    let ratio = ours_size / ref_size;
    assert!(ratio > 0.9 && ratio < 1.1, "file size ratio {ratio} out of range");
}

#[test]
fn converts_pikachu_025() {
    run_case(
        Path::new("/home/serenity/workspace/poke3d/assets/025/mdl/pm0025_00.gfbmdl"),
        Path::new("/tmp/poke3d_reference/025_model.glb"),
        "025",
    );
}

#[test]
fn converts_charmander_004() {
    run_case(
        Path::new("/home/serenity/workspace/poke3d/assets/004/mdl/pm0004_00.gfbmdl"),
        Path::new("/tmp/poke3d_reference/004_model.glb"),
        "004",
    );
}
