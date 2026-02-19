use crate::flatbuffers::{FbError, Result};

pub fn quat_from_euler_xyz(rx: f32, ry: f32, rz: f32) -> [f32; 4] {
    // Euler XYZ: rotate about X then Y then Z.
    // Quaternion multiplication is applied right-to-left for successive rotations.
    let (sx, cx) = (0.5 * rx).sin_cos();
    let (sy, cy) = (0.5 * ry).sin_cos();
    let (sz, cz) = (0.5 * rz).sin_cos();

    let qx = [sx, 0.0, 0.0, cx];
    let qy = [0.0, sy, 0.0, cy];
    let qz = [0.0, 0.0, sz, cz];

    quat_mul(quat_mul(qz, qy), qx)
}

#[inline]
pub fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    // (ax,ay,az,aw) * (bx,by,bz,bw)
    let (ax, ay, az, aw) = (a[0], a[1], a[2], a[3]);
    let (bx, by, bz, bw) = (b[0], b[1], b[2], b[3]);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

#[inline]
pub fn quat_conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

#[inline]
pub fn mat4_mul(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    // Column-major matrices.
    let mut out = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = a[0 * 4 + r] * b[c * 4 + 0]
                + a[1 * 4 + r] * b[c * 4 + 1]
                + a[2 * 4 + r] * b[c * 4 + 2]
                + a[3 * 4 + r] * b[c * 4 + 3];
        }
    }
    out
}

pub fn mat4_from_trs(t: [f32; 3], q: [f32; 4], s: [f32; 3]) -> [f32; 16] {
    // Column-major.
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let x2 = x + x;
    let y2 = y + y;
    let z2 = z + z;

    let xx = x * x2;
    let yy = y * y2;
    let zz = z * z2;
    let xy = x * y2;
    let xz = x * z2;
    let yz = y * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;

    let m00 = (1.0 - (yy + zz)) * s[0];
    let m01 = (xy + wz) * s[0];
    let m02 = (xz - wy) * s[0];

    let m10 = (xy - wz) * s[1];
    let m11 = (1.0 - (xx + zz)) * s[1];
    let m12 = (yz + wx) * s[1];

    let m20 = (xz + wy) * s[2];
    let m21 = (yz - wx) * s[2];
    let m22 = (1.0 - (xx + yy)) * s[2];

    [
        m00, m01, m02, 0.0, // col0: R column 0 * sx
        m10, m11, m12, 0.0, // col1: R column 1 * sy
        m20, m21, m22, 0.0, // col2: R column 2 * sz
        t[0], t[1], t[2], 1.0, // col3: translation
    ]
}

pub fn mat4_invert_affine(m: [f32; 16]) -> Result<[f32; 16]> {
    // m is column-major affine: last row = [0 0 0 1].
    let a00 = m[0];
    let a01 = m[4];
    let a02 = m[8];
    let a10 = m[1];
    let a11 = m[5];
    let a12 = m[9];
    let a20 = m[2];
    let a21 = m[6];
    let a22 = m[10];

    let det = a00 * (a11 * a22 - a12 * a21) - a01 * (a10 * a22 - a12 * a20) + a02 * (a10 * a21 - a11 * a20);
    if det.abs() < 1e-12 {
        return Err(FbError::InvalidData("non-invertible matrix"));
    }
    let inv_det = 1.0 / det;

    let i00 = (a11 * a22 - a12 * a21) * inv_det;
    let i01 = (a02 * a21 - a01 * a22) * inv_det;
    let i02 = (a01 * a12 - a02 * a11) * inv_det;

    let i10 = (a12 * a20 - a10 * a22) * inv_det;
    let i11 = (a00 * a22 - a02 * a20) * inv_det;
    let i12 = (a02 * a10 - a00 * a12) * inv_det;

    let i20 = (a10 * a21 - a11 * a20) * inv_det;
    let i21 = (a01 * a20 - a00 * a21) * inv_det;
    let i22 = (a00 * a11 - a01 * a10) * inv_det;

    let tx = m[12];
    let ty = m[13];
    let tz = m[14];

    let itx = -(i00 * tx + i01 * ty + i02 * tz);
    let ity = -(i10 * tx + i11 * ty + i12 * tz);
    let itz = -(i20 * tx + i21 * ty + i22 * tz);

    Ok([
        i00, i10, i20, 0.0,
        i01, i11, i21, 0.0,
        i02, i12, i22, 0.0,
        itx, ity, itz, 1.0,
    ])
}
