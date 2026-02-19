mod flatbuffers;
mod gfbmdl;
mod glb;
mod math;

use std::path::PathBuf;

use crate::flatbuffers::Result;
use crate::glb::{Asset, BinBuilder, Buffer, Gltf, Material as GltfMaterial, Mesh as GltfMesh, Node, PbrMetallicRoughness, Primitive, Scene, Skin};

fn usage() -> ! {
    eprintln!("Usage: gfbmdl-rs <input.gfbmdl> <output.glb>");
    std::process::exit(2)
}

fn parse_args() -> (PathBuf, PathBuf) {
    let mut args = std::env::args().skip(1);
    let input = args.next().unwrap_or_else(|| usage());
    let output = args.next().unwrap_or_else(|| usage());
    if args.next().is_some() {
        usage();
    }
    (PathBuf::from(input), PathBuf::from(output))
}

fn read_f32(buf: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(buf[at..at + 4].try_into().unwrap())
}
fn read_u16(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(buf[at..at + 2].try_into().unwrap())
}

#[derive(Default)]
struct VertexStreams {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv0: Vec<[f32; 2]>,
    uv1: Option<Vec<[f32; 2]>>,
    colors: Option<Vec<[f32; 4]>>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
}

fn parse_mesh_vertices(mesh: &gfbmdl::Mesh) -> Result<(usize, VertexStreams)> {
    let mut stride = 0usize;
    let mut offsets: Vec<usize> = Vec::with_capacity(mesh.attributes.len());
    for a in &mesh.attributes {
        offsets.push(stride);
        let esz = gfbmdl::attribute_elem_size(a.buffer_format)?;
        stride += (a.element_count as usize) * esz;
    }
    if stride == 0 {
        return Err(crate::flatbuffers::FbError::InvalidData("mesh stride = 0"));
    }
    if mesh.data.len() % stride != 0 {
        // Some files might have padding; clamp.
    }
    let vcount = mesh.data.len() / stride;

    let mut out = VertexStreams::default();
    out.positions.reserve(vcount);
    out.normals.reserve(vcount);
    out.uv0.reserve(vcount);
    out.joints.reserve(vcount);
    out.weights.reserve(vcount);

    let mut has_uv1 = false;
    let mut has_color = false;
    let mut has_joints = false;
    let mut has_weights = false;

    // First pass: detect optional streams
    for a in &mesh.attributes {
        match a.vertex_type {
            4 => has_uv1 = true,
            7 => has_color = true,
            11 => has_joints = true,
            12 => has_weights = true,
            _ => {}
        }
    }
    if has_uv1 {
        out.uv1 = Some(Vec::with_capacity(vcount));
    }
    if has_color {
        out.colors = Some(Vec::with_capacity(vcount));
    }

    for vi in 0..vcount {
        let base = vi * stride;
        let mut joints = [0u16; 4];
        let mut weights = [0f32; 4];

        for (ai, a) in mesh.attributes.iter().enumerate() {
            let off = base + offsets[ai];
            match a.vertex_type {
                0 => {
                    // position float3
                    if a.buffer_format != 0 || a.element_count < 3 {
                        return Err(crate::flatbuffers::FbError::InvalidData("unexpected position format"));
                    }
                    out.positions.push([read_f32(&mesh.data, off), read_f32(&mesh.data, off + 4), read_f32(&mesh.data, off + 8)]);
                }
                1 => {
                    // normal half4 typically
                    let n = match a.buffer_format {
                        1 => {
                            let x = gfbmdl::decode_half(read_u16(&mesh.data, off));
                            let y = gfbmdl::decode_half(read_u16(&mesh.data, off + 2));
                            let z = gfbmdl::decode_half(read_u16(&mesh.data, off + 4));
                            [x, y, z]
                        }
                        0 => [read_f32(&mesh.data, off), read_f32(&mesh.data, off + 4), read_f32(&mesh.data, off + 8)],
                        _ => return Err(crate::flatbuffers::FbError::InvalidData("unexpected normal format")),
                    };
                    out.normals.push(n);
                }
                3 | 4 => {
                    // UVs (usually half2)
                    let u = match a.buffer_format {
                        1 => gfbmdl::decode_half(read_u16(&mesh.data, off)),
                        0 => read_f32(&mesh.data, off),
                        _ => return Err(crate::flatbuffers::FbError::InvalidData("unexpected uv format")),
                    };
                    let v = match a.buffer_format {
                        1 => gfbmdl::decode_half(read_u16(&mesh.data, off + 2)),
                        0 => read_f32(&mesh.data, off + 4),
                        _ => 0.0,
                    };
                    if a.vertex_type == 3 {
                        out.uv0.push([u, v]);
                    } else {
                        if let Some(ref mut uv1) = out.uv1 {
                            uv1.push([u, v]);
                        }
                    }
                }
                7 => {
                    // Color byte4 -> float4 (0..1)
                    if let Some(ref mut cols) = out.colors {
                        cols.push([
                            (mesh.data[off] as f32) / 255.0,
                            (mesh.data[off + 1] as f32) / 255.0,
                            (mesh.data[off + 2] as f32) / 255.0,
                            (mesh.data[off + 3] as f32) / 255.0,
                        ]);
                    }
                }
                11 => {
                    // Bone IDs bytes -> u16 (matches reference)
                    joints = [
                        mesh.data[off] as u16,
                        mesh.data[off + 1] as u16,
                        mesh.data[off + 2] as u16,
                        mesh.data[off + 3] as u16,
                    ];
                }
                12 => {
                    // Weights bytes-as-float; normalize sum to 1.0
                    let mut ws = [mesh.data[off], mesh.data[off + 1], mesh.data[off + 2], mesh.data[off + 3]];
                    let mut wsf = [0.0f32; 4];
                    let mut sum = 0.0;
                    for i in 0..4 {
                        wsf[i] = (ws[i] as f32) / 255.0;
                        sum += wsf[i];
                    }
                    if sum > 0.0 {
                        for i in 0..4 {
                            wsf[i] /= sum;
                        }
                    } else {
                        wsf[0] = 1.0;
                    }
                    weights = wsf;
                }
                _ => {
                    // ignore
                }
            }
        }

        if !has_joints {
            joints = [0, 0, 0, 0];
        }
        if !has_weights {
            weights = [1.0, 0.0, 0.0, 0.0];
        }
        out.joints.push(joints);
        out.weights.push(weights);
    }

    // Ensure required streams exist even if absent.
    if out.normals.len() != vcount {
        out.normals.resize(vcount, [0.0, 0.0, 1.0]);
    }
    if out.uv0.len() != vcount {
        out.uv0.resize(vcount, [0.0, 0.0]);
    }

    Ok((vcount, out))
}

fn build_glb(model: &gfbmdl::Model, name: &str) -> Result<(glb::Glb, serde_json::Value)> {
    // Nodes: 0 = ModelRoot, 1..=bones, then mesh nodes.
    let mut nodes: Vec<Node> = Vec::new();
    nodes.push(Node {
        name: Some("ModelRoot".to_string()),
        translation: None,
        rotation: None,
        scale: None,
        children: Some(Vec::new()),
        mesh: None,
        skin: None,
    });

    // Bone nodes
    for b in &model.bones {
        let q = math::quat_from_euler_xyz(b.rotation_euler[0], b.rotation_euler[1], b.rotation_euler[2]);
        nodes.push(Node {
            name: Some(b.name.clone()),
            translation: Some(b.translation),
            rotation: Some(q),
            scale: Some(b.scale),
            children: None,
            mesh: None,
            skin: None,
        });
    }

    // Build bone hierarchy (children lists)
    for (i, b) in model.bones.iter().enumerate() {
        let node_idx = 1 + i;
        if b.parent >= 0 {
            let p = 1 + (b.parent as usize);
            let ch = nodes[p].children.get_or_insert_with(Vec::new);
            ch.push(node_idx as u32);
        } else {
            // root bone under ModelRoot
            nodes[0].children.as_mut().unwrap().push(node_idx as u32);
        }
    }

    // Compute inverse bind matrices for all bones
    let mut local_mats: Vec<[f32; 16]> = Vec::with_capacity(model.bones.len());
    for b in &model.bones {
        let q = math::quat_from_euler_xyz(b.rotation_euler[0], b.rotation_euler[1], b.rotation_euler[2]);
        local_mats.push(math::mat4_from_trs(b.translation, q, b.scale));
    }
    let mut world_mats: Vec<Option<[f32; 16]>> = vec![None; model.bones.len()];
    fn world_for(i: usize, bones: &[gfbmdl::Bone], local: &[[f32; 16]], world: &mut [Option<[f32; 16]>]) -> Result<[f32; 16]> {
        if let Some(m) = world[i] {
            return Ok(m);
        }
        let m = if bones[i].parent >= 0 {
            let p = bones[i].parent as usize;
            let pw = world_for(p, bones, local, world)?;
            math::mat4_mul(pw, local[i])
        } else {
            local[i]
        };
        world[i] = Some(m);
        Ok(m)
    }

    let mut inv_bind: Vec<[f32; 16]> = Vec::with_capacity(model.bones.len());
    for i in 0..model.bones.len() {
        let w = world_for(i, &model.bones, &local_mats, &mut world_mats)?;
        inv_bind.push(math::mat4_invert_affine(w)?);
    }

    let mut bin = BinBuilder::default();

    // Inverse bind matrices accessor
    let inv_bind_acc = bin.push_mat4_accessor(&inv_bind);

    // Materials
    let mut materials: Vec<GltfMaterial> = Vec::with_capacity(model.materials.len());
    for m in &model.materials {
        let extras = serde_json::json!({
            "scaleU": m.uv_scale_u,
            "scaleV": m.uv_scale_v,
            "translateU": m.uv_translate_u,
            "translateV": m.uv_translate_v,
        });
        materials.push(GltfMaterial {
            name: Some(m.name.clone()),
            pbr_metallic_roughness: PbrMetallicRoughness {
                base_color_factor: Some([1.0, 1.0, 1.0, 1.0]),
                metallic_factor: 0.0,
                roughness_factor: 1.0,
            },
            extras: Some(extras),
        });
    }

    // Meshes
    let mut meshes: Vec<GltfMesh> = Vec::with_capacity(model.meshes.len());
    let mut total_vertices = 0usize;
    let mut total_prims = 0usize;
    for (mi, mesh) in model.meshes.iter().enumerate() {
        let (_vcount, streams) = parse_mesh_vertices(mesh)?;
        total_vertices += streams.positions.len();

        // Accessors per mesh attributes
        let pos_acc = bin.push_f32_vec3_accessor(&streams.positions);
        let nrm_acc = bin.push_f32_vec3_accessor(&streams.normals);
        let uv0_acc = bin.push_f32_vec2_accessor(&streams.uv0);
        let uv1_acc = streams.uv1.as_ref().map(|u| bin.push_f32_vec2_accessor(u));
        let col_acc = streams.colors.as_ref().map(|c| bin.push_f32_vec4_accessor(c));
        let jnt_acc = bin.push_u16_vec4_accessor(&streams.joints, 34962);
        let wgt_acc = bin.push_f32_vec4_accessor(&streams.weights);

        let mut primitives: Vec<Primitive> = Vec::new();
        for poly in &mesh.polygons {
            total_prims += 1;
            let idx_acc = bin.push_u16_indices_accessor(&poly.faces);
            let mut attrs = serde_json::Map::new();
            attrs.insert("POSITION".to_string(), serde_json::json!(pos_acc));
            attrs.insert("NORMAL".to_string(), serde_json::json!(nrm_acc));
            attrs.insert("TEXCOORD_0".to_string(), serde_json::json!(uv0_acc));
            if let Some(a) = uv1_acc {
                attrs.insert("TEXCOORD_1".to_string(), serde_json::json!(a));
            }
            if let Some(a) = col_acc {
                attrs.insert("COLOR_0".to_string(), serde_json::json!(a));
            }
            attrs.insert("JOINTS_0".to_string(), serde_json::json!(jnt_acc));
            attrs.insert("WEIGHTS_0".to_string(), serde_json::json!(wgt_acc));

            primitives.push(Primitive {
                attributes: attrs,
                indices: idx_acc,
                material: Some(poly.material_index),
                mode: Some(4),
            });
        }

        meshes.push(GltfMesh {
            name: Some(format!("Mesh_{mi}")),
            primitives,
        });
    }

    // One skin
    let joints: Vec<u32> = (0..model.bones.len()).map(|i| (1 + i) as u32).collect();
    let skeleton = model
        .bones
        .iter()
        .enumerate()
        .find(|(_, b)| b.parent < 0)
        .map(|(i, _)| (1 + i) as u32);

    let skins = vec![Skin { inverse_bind_matrices: inv_bind_acc, joints: joints.clone(), skeleton }];

    // Mesh nodes via groups
    for (gi, g) in model.groups.iter().enumerate() {
        let bone_node = 1 + (g.bone_index as usize);
        if bone_node >= nodes.len() {
            continue;
        }
        let mesh_node_idx = nodes.len() as u32;
        nodes.push(Node {
            name: Some(format!("Group_{gi}_Mesh_{}", g.mesh_index)),
            translation: None,
            rotation: None,
            scale: None,
            children: None,
            mesh: Some(g.mesh_index),
            skin: Some(0),
        });
        let ch = nodes[bone_node].children.get_or_insert_with(Vec::new);
        ch.push(mesh_node_idx);
    }

    // Ensure ModelRoot has at least something
    if nodes[0].children.as_ref().map(|c| c.is_empty()).unwrap_or(true) {
        nodes[0].children = Some((1..=model.bones.len() as u32).collect());
    }

    let gltf = Gltf {
        asset: Asset { version: "2.0".to_string(), generator: Some("gfbmdl-rs".to_string()) },
        scene: 0,
        scenes: vec![Scene { nodes: vec![0] }],
        nodes,
        meshes,
        materials,
        skins,
        buffers: vec![Buffer { byte_length: bin.bin.len() as u32 }],
        buffer_views: bin.buffer_views,
        accessors: bin.accessors,
    };

    let json = serde_json::to_value(&gltf).expect("gltf to value");

    let summary = serde_json::json!({
        "ok": true,
        "name": name,
        "version": model.version,
        "bones": model.bones.len(),
        "materials": model.materials.len(),
        "meshes": model.meshes.len(),
        "groups": model.groups.len(),
        "vertices": total_vertices,
        "primitives": total_prims,
    });

    Ok((glb::Glb { json, bin: bin.bin }, summary))
}

fn run() -> Result<()> {
    let (input, output) = parse_args();
    let bytes = std::fs::read(&input).map_err(|_| crate::flatbuffers::FbError::InvalidRoot)?;

    let model = gfbmdl::parse_gfbmdl(&bytes)?;
    let name = input.file_stem().and_then(|s| s.to_str()).unwrap_or("model");

    let (doc, summary) = build_glb(&model, name)?;

    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    glb::write_glb(&output, &doc)?;

    // stdout summary
    let mut summary = summary;
    if let Some(obj) = summary.as_object_mut() {
        obj.insert("output".to_string(), serde_json::Value::String(output.to_string_lossy().to_string()));
    }
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1)
    }
}
