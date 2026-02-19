# gfbmdl-rs

Rust tool for converting Game Freak [`.gfbmdl`](docs/FORMAT.md) 3D model files to glTF 2.0 (GLB).

## Features

- Parses `.gfbmdl` FlatBuffers binary format directly (no codegen)
- Exports standard glTF 2.0 GLB files
- Preserves full mesh data: positions, normals, UVs, indices
- Exports bone hierarchy and skeleton
- Stores per-material UV transform parameters (scale, translate) in glTF material extras
- Single-binary GLB output

## Usage

```bash
gfbmdl-rs <input.gfbmdl> <output.glb>
```

On success, prints a JSON summary to stdout.

## Format Details

The `.gfbmdl` format is a FlatBuffers-based 3D model container used by Game Freak. It contains:

- **Meshes**: Vertex buffers with positions, normals, UVs, and index buffers
- **Materials**: Named materials with texture references and UV transform parameters
- **Bones**: Full skeleton hierarchy with rest-pose transforms

UV transforms (scale/translate) are stored in glTF material `extras` so renderers can apply per-material UV adjustments at runtime.

## Building

```bash
cargo build --release
```

## Testing

```bash
cargo test
```
