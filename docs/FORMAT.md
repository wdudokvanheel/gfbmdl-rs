# GFBMDL (`.gfbmdl`) – Game Freak Binary Model (FlatBuffers) (reverse-engineered)

This document describes the **`.gfbmdl`** model format as encountered in Nintendo Switch-era Pokémon titles (e.g. *Let’s Go Pikachu/Eevee*, *Sword/Shield*). It is based on reverse-engineering and on the behavior of the parser in this repository.

A `.gfbmdl` file is a **FlatBuffers** binary. The root object is a `Model` table containing vectors of bones, materials, meshes, and groups.

> Notes
>
> - FlatBuffers is a self-describing binary *layout* (offset-based tables with vtables), but the meaning of each field is defined by the schema. This repository parses specific fields at known **vtable offsets (voffsets)**.
> - All scalar values in FlatBuffers are **little-endian** by specification.

---

## FlatBuffers refresher (minimal)

- The file begins with a u32 offset to the root table.
- A **table** contains:
  - a signed i32 offset to its **vtable** (stored just before/near the table)
  - inline scalar fields
  - u32 offsets to other objects (strings, tables, vectors)
- A **vector** is `[u32 length][elements...]` where elements are scalars or u32 offsets (for tables/strings).
- A **string** is `[u32 length][bytes...][0x00]` (UTF-8 + NUL terminator).

This document uses “voffset” to refer to the vtable field offset used by this parser.

---

## Root table: `Model`

The FlatBuffers root is a `Model` table.

### Fields (by voffset)

| voffset | Type | Name | Description |
|---:|---|---|---|
| 4  | u32 | version | Model version number |
| 16 | `[Material]` | materials | Vector of `Material` tables |
| 18 | `[Group]` | groups | Vector of `Group` tables (bone↔mesh links) |
| 20 | `[Mesh]` | meshes | Vector of `Mesh` tables |
| 22 | `[Bone]` | bones | Vector of `Bone` tables |

---

## `Bone` table

Represents a skeleton bone.

### Fields

| voffset | Type | Name | Description |
|---:|---|---|---|
| 4  | string | name | Bone name |
| 8  | i32 | parent | Parent bone index (`-1` = root) |
| 14 | struct `Vec3` | scale | Scale vector (3×f32) |
| 16 | struct `Vec3` | rotation_euler | Euler rotation vector (3×f32) |
| 18 | struct `Vec3` | translation | Translation vector (3×f32) |

### `Vec3` struct

Inline struct, 12 bytes:

```
struct Vec3 {
  f32 x;
  f32 y;
  f32 z;
}
```

---

## `Material` table

Materials provide a name and a collection of float parameters. The parser in this repo specifically extracts a few UV transform parameters by name.

### Fields

| voffset | Type | Name | Description |
|---:|---|---|---|
| 4  | string | name | Material name |
| 30 | `[MatFloat]` | values | Vector of float shader parameter entries |

### `MatFloat` table

| voffset | Type | Name | Description |
|---:|---|---|---|
| 4 | string | name | Parameter name (e.g. `ColorUVScaleU`) |
| 6 | f32 | value | Parameter value |

### Common parameter names (observed)

| Name | Meaning (typical) | Default used by parser |
|---|---|---:|
| `ColorUVScaleU` | UV scale U | 1.0 |
| `ColorUVScaleV` | UV scale V | 1.0 |
| `ColorUVTranslateU` | UV translate U | 0.0 |
| `ColorUVTranslateV` | UV translate V | 0.0 |

---

## `Group` table (bone↔mesh linkage)

A `Group` connects a bone index to a mesh index.

### Fields

| voffset | Type | Name |
|---:|---|---|
| 4 | u32 | boneIndex |
| 6 | u32 | meshIndex |

---

## `Mesh` table

A mesh contains one or more polygon groups (submeshes), a list of vertex attributes describing the vertex layout, and a raw interleaved vertex buffer.

### Fields

| voffset | Type | Name | Description |
|---:|---|---|---|
| 4 | `[MeshPolygon]` | polygons | Vector of polygon groups |
| 6 | `[MeshAttribute]` | attributes | Vector describing the vertex layout |
| 8 | `[u8]` | data | Raw interleaved vertex buffer bytes |

### `MeshPolygon` table

| voffset | Type | Name | Description |
|---:|---|---|---|
| 4 | u32 | materialIndex | Index into `Model.materials` |
| 6 | `[u16]` | faces | Triangle indices (u16) |

### `MeshAttribute` table

Describes one attribute stream in the interleaved vertex buffer.

| voffset | Type | Name | Description |
|---:|---|---|---|
| 4 | u32 | vertexType | Semantic (position/normal/UV/etc.) |
| 6 | u32 | bufferFormat | Storage format of each component |
| 8 | u32 | elementCount | Number of components (e.g. 3 for XYZ) |

#### `vertexType` enumeration (observed)

| Value | Semantic |
|---:|---|
| 0  | Position |
| 1  | Normal |
| 2  | Tangent |
| 3  | UV0 |
| 4  | UV1 |
| 7  | Color |
| 11 | BoneIndex (joint indices) |
| 12 | BoneWeight |

#### `bufferFormat` enumeration (observed)

| Value | Meaning | Bytes per component |
|---:|---|---:|
| 0 | Float | 4 |
| 1 | Half (IEEE 754 binary16) | 2 |
| 3 | Byte | 1 |
| 5 | Short | 2 |
| 8 | BytesAsFloat (normalized 0..1) | 1 |

---

## Vertex data layout (interleaved)

The vertex buffer `Mesh.data` is **interleaved**: for each vertex, attribute payloads are stored back-to-back, in the same order as `Mesh.attributes`.

### Stride

Let:

- `elem_size(format)` be the component byte size from `bufferFormat`
- `elementCount` be the number of components for that attribute

Then:

```
attribute_bytes = elementCount * elem_size(bufferFormat)
stride = sum(attribute_bytes for each attribute)
```

The parser determines vertex count as:

```
vertex_count = data.len() / stride
```

> Because this is reverse-engineered, verify that `data.len()` is divisible by `stride` and that the attribute list matches your target file.

---

## Implementation notes (useful when writing your own parser)

- Strings are standard FlatBuffers strings (u32 length + bytes + NUL).
- `Half` values (bufferFormat=1) are IEEE 754 binary16; convert to f32 for processing.
- `BytesAsFloat` (bufferFormat=8) typically implies normalized conversion:

```
float = byte / 255.0
```
