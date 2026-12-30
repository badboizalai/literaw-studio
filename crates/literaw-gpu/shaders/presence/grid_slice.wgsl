// CHG-0076: take the full-image grid slices at tile-local coordinates.
@group(0) @binding(2) var veil_grid: texture_2d<f32>;
@group(0) @binding(3) var clarity_grid: texture_3d<f32>;

const VEIL_SIGMA_RANGE = 0.04; // JointBilateral::SIGMA_R
const VEIL_WEIGHT_FLOOR = 0.001; // MIN_RANGE_WEIGHT in the CPU veil
const CLARITY_RANGE = vec2<f32>(-12.0, 10.0);
const CLARITY_RANGE_STEP = 0.5;

fn haze_veil(pixel: vec2<u32>, luminance: f32) -> f32 {
    let edge = vec2<i32>(textureDimensions(veil_grid)) - vec2<i32>(1);
    let full = vec2<f32>(pp.roi.xy + pixel);
    let pos = clamp((full + 0.5) / pp.atmos.w - 0.5, vec2<f32>(0.0), vec2<f32>(edge));
    let lo = vec2<i32>(pos);
    let t = fract(pos);
    let lightness = pow(luminance, 1.0 / 3.0);
    var sum = vec2<f32>(0.0);
    for (var n = 0; n < 4; n++) {
        let offset = vec2<i32>(n & 1, n >> 1u);
        let cell = textureLoad(veil_grid, min(lo + offset, edge), 0).rg;
        let w = select(1.0 - t, t, offset == vec2<i32>(1));
        let range = (cell.y - lightness) / VEIL_SIGMA_RANGE;
        let weight = w.x * w.y * (exp(-0.5 * range * range) + VEIL_WEIGHT_FLOOR);
        sum += weight * vec2<f32>(cell.x, 1.0);
    }
    return sum.x / sum.y;
}

fn clarity_range_coord(ell: f32) -> f32 {
    return (clamp(ell, CLARITY_RANGE.x, CLARITY_RANGE.y) - CLARITY_RANGE.x) / CLARITY_RANGE_STEP;
}

fn clarity_base(pixel: vec2<u32>, ell: f32) -> f32 {
    let xy = vec2<f32>(pp.roi.xy + pixel) / pp.grid.z;
    let pos = vec3<f32>(xy, clarity_range_coord(ell));
    let lo = vec3<i32>(pos);
    let t = fract(pos);
    let edge = vec3<i32>(textureDimensions(clarity_grid)) - vec3<i32>(1);
    var sum = vec2<f32>(0.0);
    for (var n = 0; n < 8; n++) {
        let offset = vec3<i32>(n & 1, (n >> 1u) & 1, n >> 2u);
        let w = select(1.0 - t, t, offset == vec3<i32>(1));
        sum += w.x * w.y * w.z * textureLoad(clarity_grid, min(lo + offset, edge), 0).rg;
    }
    if (sum.y > 0.0) { return sum.x / sum.y; }
    return ell;
}
