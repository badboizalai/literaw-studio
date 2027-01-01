// Appended to clone.wgsl. Solve -Δu = -Δ(g - I) with u = f - I,
// a zero Dirichlet exterior, and a five-point stencil (Pérez et al., 2003).
struct Cell {
    rhs: vec3<f32>,
    diag: f32,
    value: vec3<f32>,
    edges: u32,
    residual: vec3<f32>,
    _pad: f32,
}

@group(0) @binding(4) var<storage, read_write> grid: array<Cell>;

const DIR = array<vec2<i32>, 4>(
    vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1),
);

fn contains(level: Level, at: vec2<i32>) -> bool {
    return all(at >= vec2<i32>(0)) && all(at < vec2<i32>(level.size));
}

fn index(level: Level, at: vec2<i32>) -> u32 {
    return level.start + u32(at.y) * level.size.x + u32(at.x);
}

fn in_domain(level: Level, at: vec2<i32>) -> bool {
    return contains(level, at) && grid[index(level, at)].diag > 0.0;
}

fn masked(at: vec2<i32>) -> bool {
    return contains(p.fine, at) && alpha[image_index(vec2<u32>(at) + p.origin)] > 0.01;
}

fn guide(at: vec2<i32>) -> vec3<f32> {
    return source(at) - pixel(at);
}

@compute @workgroup_size(8, 8)
fn init_fine(@builtin(global_invocation_id) id: vec3<u32>) {
    let xy = vec2<i32>(id.xy);
    if (!masked(xy)) { return; }
    let at = xy + vec2<i32>(p.origin);
    let i = index(p.fine, xy);
    var rhs = 4.0 * guide(at);
    var edges = 0u;
    for (var k = 0u; k < 4u; k++) {
        rhs -= guide(at + DIR[k]);
        if (masked(xy + DIR[k])) { edges |= 1u << k; }
    }
    grid[i].diag = 4.0;
    grid[i].rhs = rhs;
    grid[i].edges = edges;
}

@compute @workgroup_size(8, 8)
fn init_coarse(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= p.coarse.size)) { return; }
    let xy = vec2<i32>(id.xy);
    let at = 2 * xy + 1;
    if (!in_domain(p.fine, at)) { return; }
    let j = index(p.coarse, xy);
    // Vertex-centered coarse grid. A boundary half a coarse cell away
    // contributes 2 to the diagonal; an active bridge connects coarse cells.
    var diag = grid[index(p.fine, at)].diag;
    var edges = 0u;
    for (var k = 0u; k < 4u; k++) {
        let step = DIR[k];
        if (!in_domain(p.fine, at + step)) {
            diag += 1.0;
        } else if (contains(p.coarse, xy + step) && in_domain(p.fine, at + 2 * step)) {
            edges |= 1u << k;
        }
    }
    grid[j].diag = diag;
    grid[j].edges = edges;
}

fn neighbors(at: vec2<i32>, cell: Cell) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var k = 0u; k < 4u; k++) {
        if ((cell.edges & (1u << k)) != 0u) {
            sum += grid[index(p.fine, at + DIR[k])].value;
        }
    }
    return sum;
}

fn relax_color(id: vec2<u32>, color: u32) {
    let xy = vec2<i32>(id);
    if (((id.x + id.y) & 1u) != color || !in_domain(p.fine, xy)) { return; }
    let i = index(p.fine, xy);
    let cell = grid[i];
    grid[i].value = (cell.rhs + neighbors(xy, cell)) / cell.diag;
}

// Separate dispatches ensure each phase sees all writes of the opposite colour.
@compute @workgroup_size(8, 8)
fn red(@builtin(global_invocation_id) id: vec3<u32>) { relax_color(id.xy, 0u); }

@compute @workgroup_size(8, 8)
fn black(@builtin(global_invocation_id) id: vec3<u32>) { relax_color(id.xy, 1u); }

fn residual(at: vec2<i32>, cell: Cell) -> vec3<f32> {
    return cell.rhs + neighbors(at, cell) - cell.diag * cell.value;
}

@compute @workgroup_size(8, 8)
fn fine_residual(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    if (!in_domain(p.fine, at)) { return; }
    let i = index(p.fine, at);
    grid[i].residual = residual(at, grid[i]);
}

fn residual_at(at: vec2<i32>) -> vec3<f32> {
    if (!contains(p.fine, at)) { return vec3<f32>(0.0); }
    return grid[index(p.fine, at)].residual;
}

@compute @workgroup_size(8, 8)
fn restrict_residual(@builtin(global_invocation_id) id: vec3<u32>) {
    let xy = vec2<i32>(id.xy);
    if (!in_domain(p.coarse, xy)) { return; }
    let at = 2 * xy + 1;
    var rhs = residual_at(at);
    for (var k = 0u; k < 4u; k++) {
        rhs += 0.5 * residual_at(at + DIR[k]);
    }
    // Full weighting times four for the grid spacing of the unscaled Laplacian.
    rhs += 0.25 * (residual_at(at - 1) + residual_at(at + 1)
        + residual_at(at + vec2<i32>(-1, 1)) + residual_at(at + vec2<i32>(1, -1)));
    let j = index(p.coarse, xy);
    grid[j].rhs = rhs;
    grid[j].value = vec3<f32>(0.0);
}

fn coarse_value(at: vec2<i32>) -> vec3<f32> {
    if (!contains(p.coarse, at)) { return vec3<f32>(0.0); }
    return grid[index(p.coarse, at)].value;
}

@compute @workgroup_size(8, 8)
fn prolongate(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = vec2<i32>(id.xy);
    if (!in_domain(p.fine, at)) { return; }
    let base = (at - 1) >> vec2<u32>(1);
    let f = 0.5 * vec2<f32>(vec2<u32>(1u) - (id.xy & vec2<u32>(1u)));
    let top = mix(coarse_value(base), coarse_value(base + vec2<i32>(1, 0)), f.x);
    let bottom = mix(coarse_value(base + vec2<i32>(0, 1)), coarse_value(base + 1), f.x);
    grid[index(p.fine, at)].value += mix(top, bottom, f.y);
}

@compute @workgroup_size(1)
fn solve_coarse() {
    // Coarsest side ≤ 8. Store only the upper band of the symmetric
    // positive definite matrix, so the direct solve needs no pivoting.
    let w = p.fine.size.x;
    let n = w * p.fine.size.y;
    var a: array<array<f32, 9>, 64>;
    var b: array<vec3<f32>, 64>;
    for (var i = 0u; i < n; i++) {
        let cell = grid[p.fine.start + i];
        a[i][0] = select(1.0, cell.diag, cell.diag > 0.0);
        if ((cell.edges & 2u) != 0u) { a[i][1] = -1.0; }
        if ((cell.edges & 8u) != 0u) { a[i][w] = -1.0; }
        b[i] = cell.rhs;
    }
    for (var i = 0u; i < n; i++) {
        let end = min(n, i + w + 1u);
        for (var j = i + 1u; j < end; j++) {
            let factor = a[i][j - i] / a[i][0];
            for (var k = j; k < end; k++) {
                a[j][k - j] -= factor * a[i][k - i];
            }
            b[j] -= factor * b[i];
        }
    }
    for (var k = n; k > 0u; k--) {
        let i = k - 1u;
        let end = min(n, i + w + 1u);
        for (var j = i + 1u; j < end; j++) {
            b[i] -= a[i][j - i] * b[j];
        }
        b[i] /= a[i][0];
        grid[p.fine.start + i].value = b[i];
    }
}

var<workgroup> squared_residual: array<vec3<f32>, 64>;
var<workgroup> squared_rhs: array<vec3<f32>, 64>;

@compute @workgroup_size(8, 8)
fn norms(
    @builtin(global_invocation_id) id: vec3<u32>,
    @builtin(local_invocation_index) lane: u32,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let xy = vec2<i32>(id.xy);
    var r = vec3<f32>(0.0);
    var b = vec3<f32>(0.0);
    if (in_domain(p.fine, xy)) {
        let cell = grid[index(p.fine, xy)];
        r = residual(xy, cell);
        b = cell.rhs;
    }
    squared_residual[lane] = r * r;
    squared_rhs[lane] = b * b;
    for (var stride = 32u; stride > 0u; stride >>= 1u) {
        workgroupBarrier();
        if (lane < stride) {
            squared_residual[lane] += squared_residual[lane + stride];
            squared_rhs[lane] += squared_rhs[lane + stride];
        }
    }
    if (lane == 0u) {
        let i = 2u * (group.y * groups.x + group.x);
        output[i] = vec4<f32>(squared_residual[0], 0.0);
        output[i + 1u] = vec4<f32>(squared_rhs[0], 0.0);
    }
}

@compute @workgroup_size(8, 8)
fn blend_roi(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= p.size)) { return; }
    let i = image_index(id.xy);
    let dst = image[i];
    let at = vec2<i32>(id.xy) - vec2<i32>(p.origin);
    output[i] = dst;
    if (in_domain(p.fine, at)) {
        output[i] = vec4<f32>(dst.rgb + alpha[i] * grid[index(p.fine, at)].value, dst.a);
    }
}
