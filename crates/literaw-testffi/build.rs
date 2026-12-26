fn main() {
    println!("cargo:rerun-if-changed=cpp/throw.cpp");
    let mut build = cc::Build::new();
    build.cpp(true).file("cpp/throw.cpp");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Standard C++ exception handling: extern "C" noexcept invokes std::terminate -> abort().
        build.flag("/EHsc");
    }
    build.compile("literaw_testffi");
}
