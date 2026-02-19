//! Minimal glTF 2.0 + GLB writer.
//!
//! We build the JSON document with `serde_json` and write a single-buffer GLB.

use serde::Serialize;

use crate::flatbuffers::Result;

#[derive(Debug, Clone)]
pub struct Glb {
    pub json: serde_json::Value,
    pub bin: Vec<u8>,
}

fn pad_to_4(v: &mut Vec<u8>, pad_byte: u8) {
    while v.len() % 4 != 0 {
        v.push(pad_byte);
    }
}

pub fn write_glb(path: &std::path::Path, glb: &Glb) -> Result<()> {
    let mut json_bytes = serde_json::to_vec(&glb.json).expect("json serialize");
    pad_to_4(&mut json_bytes, b' ');
    let mut bin_bytes = glb.bin.clone();
    pad_to_4(&mut bin_bytes, 0);

    let json_len = json_bytes.len() as u32;
    let bin_len = bin_bytes.len() as u32;
    let total_len = 12 + 8 + json_len + 8 + bin_len;

    let mut out = Vec::with_capacity(total_len as usize);
    out.extend_from_slice(&0x46546C67u32.to_le_bytes()); // 'glTF'
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());

    // JSON chunk
    out.extend_from_slice(&json_len.to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // 'JSON'
    out.extend_from_slice(&json_bytes);

    // BIN chunk
    out.extend_from_slice(&bin_len.to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes()); // 'BIN\0'
    out.extend_from_slice(&bin_bytes);

    std::fs::write(path, out).map_err(|_| crate::flatbuffers::FbError::InvalidRoot)
}

/// glTF JSON structures (subset).

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generator: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Buffer {
    pub byte_length: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferView {
    pub buffer: u32,
    pub byte_offset: u32,
    pub byte_length: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessor {
    pub buffer_view: u32,
    pub component_type: u32,
    pub count: u32,
    #[serde(rename = "type")]
    pub accessor_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Vec<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Vec<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub nodes: Vec<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Primitive {
    pub attributes: serde_json::Map<String, serde_json::Value>,
    pub indices: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mesh {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub primitives: Vec<Primitive>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PbrMetallicRoughness {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_color_factor: Option<[f32; 4]>,
    pub metallic_factor: f32,
    pub roughness_factor: f32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub pbr_metallic_roughness: PbrMetallicRoughness,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extras: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    pub inverse_bind_matrices: u32,
    pub joints: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<u32>,
}

/// Helper to build the binary blob and corresponding buffer views/accessors.
#[derive(Debug, Default)]
pub struct BinBuilder {
    pub bin: Vec<u8>,
    pub buffer_views: Vec<BufferView>,
    pub accessors: Vec<Accessor>,
}

impl BinBuilder {
    pub fn align4(&mut self) {
        pad_to_4(&mut self.bin, 0);
    }

    fn push_bytes(&mut self, bytes: &[u8], target: Option<u32>) -> u32 {
        self.align4();
        let byte_offset = self.bin.len() as u32;
        self.bin.extend_from_slice(bytes);
        let byte_length = bytes.len() as u32;
        let bv = self.buffer_views.len() as u32;
        self.buffer_views.push(BufferView { buffer: 0, byte_offset, byte_length, target });
        bv
    }

    pub fn push_f32_scalar_accessor(&mut self, values: &[f32]) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for v in values {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let bv = self.push_bytes(&bytes, None);

        let (min, max) = values.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(mn, mx), &v| {
            (mn.min(v), mx.max(v))
        });
        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5126,
            count: values.len() as u32,
            accessor_type: "SCALAR".to_string(),
            min: Some(vec![min]),
            max: Some(vec![max]),
            normalized: None,
        });
        acc
    }

    pub fn push_f32_vec2_accessor(&mut self, values: &[[f32; 2]]) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 8);
        for v in values {
            bytes.extend_from_slice(&v[0].to_le_bytes());
            bytes.extend_from_slice(&v[1].to_le_bytes());
        }
        let bv = self.push_bytes(&bytes, Some(34962));

        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5126,
            count: values.len() as u32,
            accessor_type: "VEC2".to_string(),
            min: None,
            max: None,
            normalized: None,
        });
        acc
    }

    pub fn push_f32_vec3_accessor(&mut self, values: &[[f32; 3]]) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 12);
        for v in values {
            bytes.extend_from_slice(&v[0].to_le_bytes());
            bytes.extend_from_slice(&v[1].to_le_bytes());
            bytes.extend_from_slice(&v[2].to_le_bytes());
        }
        let bv = self.push_bytes(&bytes, Some(34962));

        let mut minv = [f32::INFINITY; 3];
        let mut maxv = [f32::NEG_INFINITY; 3];
        for v in values {
            for i in 0..3 {
                minv[i] = minv[i].min(v[i]);
                maxv[i] = maxv[i].max(v[i]);
            }
        }

        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5126,
            count: values.len() as u32,
            accessor_type: "VEC3".to_string(),
            min: Some(minv.to_vec()),
            max: Some(maxv.to_vec()),
            normalized: None,
        });
        acc
    }

    pub fn push_f32_vec4_accessor(&mut self, values: &[[f32; 4]]) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 16);
        for v in values {
            for i in 0..4 {
                bytes.extend_from_slice(&v[i].to_le_bytes());
            }
        }
        let bv = self.push_bytes(&bytes, Some(34962));

        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5126,
            count: values.len() as u32,
            accessor_type: "VEC4".to_string(),
            min: None,
            max: None,
            normalized: None,
        });
        acc
    }

    pub fn push_u8_vec4_accessor(&mut self, values: &[[u8; 4]], normalized: bool, target: u32) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for v in values {
            bytes.extend_from_slice(v);
        }
        let bv = self.push_bytes(&bytes, Some(target));

        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5121,
            count: values.len() as u32,
            accessor_type: "VEC4".to_string(),
            min: None,
            max: None,
            normalized: Some(normalized),
        });
        acc
    }

    pub fn push_u16_vec4_accessor(&mut self, values: &[[u16; 4]], target: u32) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 8);
        for v in values {
            for &c in v {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        let bv = self.push_bytes(&bytes, Some(target));

        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5123,
            count: values.len() as u32,
            accessor_type: "VEC4".to_string(),
            min: None,
            max: None,
            normalized: Some(false),
        });
        acc
    }

    pub fn push_u16_indices_accessor(&mut self, values: &[u16]) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 2);
        for &v in values {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let bv = self.push_bytes(&bytes, Some(34963));

        let (min, max) = values.iter().fold((u16::MAX, 0u16), |(mn, mx), &v| (mn.min(v), mx.max(v)));
        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5123,
            count: values.len() as u32,
            accessor_type: "SCALAR".to_string(),
            min: Some(vec![min as f32]),
            max: Some(vec![max as f32]),
            normalized: None,
        });
        acc
    }

    pub fn push_mat4_accessor(&mut self, values: &[[f32; 16]]) -> u32 {
        let mut bytes = Vec::with_capacity(values.len() * 64);
        for m in values {
            for v in m {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let bv = self.push_bytes(&bytes, Some(34962));

        let acc = self.accessors.len() as u32;
        self.accessors.push(Accessor {
            buffer_view: bv,
            component_type: 5126,
            count: values.len() as u32,
            accessor_type: "MAT4".to_string(),
            min: None,
            max: None,
            normalized: None,
        });
        acc
    }
}

/// Top-level glTF document subset.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gltf {
    pub asset: Asset,
    pub scene: u32,
    pub scenes: Vec<Scene>,
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub skins: Vec<Skin>,
    pub buffers: Vec<Buffer>,
    pub buffer_views: Vec<BufferView>,
    pub accessors: Vec<Accessor>,
}
