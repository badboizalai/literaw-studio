//! Deterministic linear-RGB charts in [0,1], row-major `n × n`.

pub fn siemens_star(_n: usize, _spokes: u32) -> Vec<[f32; 3]> {
    unimplemented!()
}

pub fn zone_plate(_n: usize) -> Vec<[f32; 3]> {
    unimplemented!()
}

pub fn slanted_edge(_n: usize, _degrees: f64) -> Vec<[f32; 3]> {
    unimplemented!()
}

pub fn flat_gray(_n: usize, _level: f32) -> Vec<[f32; 3]> {
    unimplemented!()
}

pub fn add_noise(_img: &mut [[f32; 3]], _iso: u32, _seed: u64) {
    unimplemented!()
}
