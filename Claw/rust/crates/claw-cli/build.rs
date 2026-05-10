fn main() {
    #[cfg(feature = "gui")]
    {
        // 编译时把 index.html 复制到 dist，让 Tauri 能读到最新版本
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let src = std::path::Path::new(&manifest_dir).join("src/gui/index.html");
        let dist_dir = std::path::Path::new(&manifest_dir).join("src/gui/dist");
        let dst = dist_dir.join("index.html");
        std::fs::create_dir_all(&dist_dir).unwrap();
        std::fs::copy(&src, &dst).unwrap();
        // 告诉 cargo：index.html 变化时重新运行 build.rs
        println!("cargo:rerun-if-changed=src/gui/index.html");

        tauri_build::build();
    }
    #[cfg(not(feature = "gui"))]
    {
        println!("cargo:rerun-if-changed=build.rs");
    }
}
