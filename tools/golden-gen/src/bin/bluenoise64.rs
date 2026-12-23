//! Regenerates the N18 dither mask: `cargo run -p golden-gen --bin bluenoise64` at the repo root.

fn main() -> std::io::Result<()> {
    std::fs::create_dir_all("assets")?;
    std::fs::write(
        "assets/bluenoise64.r16",
        golden_gen::bluenoise::blue_noise_r16(),
    )
}
