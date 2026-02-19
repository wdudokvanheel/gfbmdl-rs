//! `.gfbmdl` FlatBuffers parser (minimal, based on Python converter vtable offsets).

use half::f16;

use crate::flatbuffers::{FbError, FlatBuffer, Result, Table, Vector};

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    pub parent: i32, // -1 => root
    pub scale: [f32; 3],
    pub rotation_euler: [f32; 3],
    pub translation: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    pub uv_scale_u: f32,
    pub uv_scale_v: f32,
    pub uv_translate_u: f32,
    pub uv_translate_v: f32,
}

#[derive(Debug, Clone)]
pub struct MeshAttribute {
    pub vertex_type: u32,
    pub buffer_format: u32,
    pub element_count: u32,
}

#[derive(Debug, Clone)]
pub struct MeshPolygon {
    pub material_index: u32,
    pub faces: Vec<u16>,
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub polygons: Vec<MeshPolygon>,
    pub attributes: Vec<MeshAttribute>,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Group {
    pub bone_index: u32,
    pub mesh_index: u32,
}

#[derive(Debug, Clone)]
pub struct Model {
    pub version: u32,
    pub bones: Vec<Bone>,
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub groups: Vec<Group>,
}

fn read_vec3(fb: FlatBuffer<'_>, pos: usize) -> Result<[f32; 3]> {
    Ok([fb.f32(pos)?, fb.f32(pos + 4)?, fb.f32(pos + 8)?])
}

fn read_mat_float_values(fb: FlatBuffer<'_>, values_vec: Vector<'_>) -> Result<std::collections::HashMap<String, f32>> {
    use std::collections::HashMap;
    let mut out = HashMap::new();
    for i in 0..values_vec.len() {
        let t = values_vec.table_at(i)?;
        let name = t.get_string(4)?.unwrap_or_else(|| format!("Value{i}"));
        let v = t.get_f32(6, 0.0)?;
        out.insert(name, v);
    }
    Ok(out)
}

pub fn parse_gfbmdl(bytes: &[u8]) -> Result<Model> {
    let fb = FlatBuffer::new(bytes);
    let root = fb.root_table()?; // Model

    let version = root.get_u32(4, 0)?;

    // Bones at voffset 22
    let bones_vec = root.get_vector(22)?.ok_or(FbError::InvalidRoot)?;
    let mut bones = Vec::with_capacity(bones_vec.len());
    for i in 0..bones_vec.len() {
        let b: Table<'_> = bones_vec.table_at(i)?;
        let name = b.get_string(4)?.unwrap_or_else(|| format!("bone_{i}"));
        let parent = b.get_i32(8, 0)?;
        let scale = match b.get_struct_pos(14)? {
            Some(p) => read_vec3(fb, p)?,
            None => [1.0, 1.0, 1.0],
        };
        let rotation_euler = match b.get_struct_pos(16)? {
            Some(p) => read_vec3(fb, p)?,
            None => [0.0, 0.0, 0.0],
        };
        let translation = match b.get_struct_pos(18)? {
            Some(p) => read_vec3(fb, p)?,
            None => [0.0, 0.0, 0.0],
        };
        bones.push(Bone { name, parent, scale, rotation_euler, translation });
    }

    // Materials at voffset 16 (vector of tables)
    let mats_vec = root.get_vector(16)?.ok_or(FbError::InvalidRoot)?;
    let mut materials = Vec::with_capacity(mats_vec.len());
    for i in 0..mats_vec.len() {
        let m = mats_vec.table_at(i)?;
        let name = m.get_string(4)?.unwrap_or_else(|| format!("mat_{i}"));
        let vals = if let Some(v) = m.get_vector(30)? {
            read_mat_float_values(fb, v)?
        } else {
            Default::default()
        };
        let uv_scale_u = *vals.get("ColorUVScaleU").unwrap_or(&1.0);
        let uv_scale_v = *vals.get("ColorUVScaleV").unwrap_or(&1.0);
        let uv_translate_u = *vals.get("ColorUVTranslateU").unwrap_or(&0.0);
        let uv_translate_v = *vals.get("ColorUVTranslateV").unwrap_or(&0.0);
        materials.push(Material { name, uv_scale_u, uv_scale_v, uv_translate_u, uv_translate_v });
    }

    // Groups at voffset 18
    let groups_vec = root.get_vector(18)?.unwrap_or(Vector { fb, data_pos: 0, len: 0 });
    let mut groups = Vec::with_capacity(groups_vec.len());
    for i in 0..groups_vec.len() {
        let g = groups_vec.table_at(i)?;
        let bone_index = g.get_u32(4, 0)?;
        let mesh_index = g.get_u32(6, 0)?;
        groups.push(Group { bone_index, mesh_index });
    }

    // Meshes at voffset 20
    let meshes_vec = root.get_vector(20)?.ok_or(FbError::InvalidRoot)?;
    let mut meshes = Vec::with_capacity(meshes_vec.len());
    for mi in 0..meshes_vec.len() {
        let m = meshes_vec.table_at(mi)?;

        let polys_vec = m.get_vector(4)?.unwrap_or(Vector { fb, data_pos: 0, len: 0 });
        let mut polygons = Vec::with_capacity(polys_vec.len());
        for pi in 0..polys_vec.len() {
            let p = polys_vec.table_at(pi)?;
            let material_index = p.get_u32(4, 0)?;
            let faces_vec = p.get_vector(6)?.ok_or(FbError::InvalidRoot)?;
            let mut faces = Vec::with_capacity(faces_vec.len());
            for fi in 0..faces_vec.len() {
                faces.push(faces_vec.u16_at(fi)?);
            }
            polygons.push(MeshPolygon { material_index, faces });
        }

        let attrs_vec = m.get_vector(6)?.unwrap_or(Vector { fb, data_pos: 0, len: 0 });
        let mut attributes = Vec::with_capacity(attrs_vec.len());
        for ai in 0..attrs_vec.len() {
            let a = attrs_vec.table_at(ai)?;
            let vertex_type = a.get_u32(4, 0)?;
            let buffer_format = a.get_u32(6, 0)?;
            let element_count = a.get_u32(8, 0)?;
            attributes.push(MeshAttribute { vertex_type, buffer_format, element_count });
        }

        let data_vec = m.get_vector(8)?.ok_or(FbError::InvalidRoot)?;
        let data = data_vec.bytes_at(0, data_vec.len())?.to_vec();

        meshes.push(Mesh { polygons, attributes, data });
    }

    Ok(Model { version, bones, materials, meshes, groups })
}

pub fn attribute_elem_size(buffer_format: u32) -> Result<usize> {
    Ok(match buffer_format {
        0 => 4, // Float
        1 => 2, // Half
        3 => 1, // Byte
        5 => 2, // Short
        8 => 1, // BytesAsFloat
        _ => return Err(FbError::InvalidData("unknown buffer_format")),
    })
}

pub fn decode_half(h: u16) -> f32 {
    f16::from_bits(h).to_f32()
}
