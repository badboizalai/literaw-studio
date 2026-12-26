fn main() {
    println!("cargo:rerun-if-changed=cpp/throw.cpp");
    let mut build = cc::Build::new();
    build.cpp(true).file("cpp/throw.cpp");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Enable synchronous C++ exceptions without assuming `extern "C"` is noexcept (avoids C4297).
        build.flag("/EHs");
    }
    build.compile("literaw_testffi");
}
