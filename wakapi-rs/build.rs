//! Copies the Vue frontend build (`frontend/dist`) into OUT_DIR so
//! `include_dir!` can embed it into the binary. When the frontend has not
//! been built yet, a placeholder index.html is embedded so `cargo build`
//! keeps working (the parity harness does not build the frontend).

use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=frontend/dist");
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let dest = Path::new(&out_dir).join("spa");

    let src = Path::new("frontend/dist");
    let has_dist = src.is_dir() && src.join("index.html").is_file();

    let _ = fs::remove_dir_all(&dest);
    if has_dist {
        fs::create_dir_all(&dest).unwrap();
        copy_dir(src, &dest);
    } else {
        fs::create_dir_all(&dest).unwrap();
        fs::write(
            dest.join("index.html"),
            "<!doctype html><html><body><h1>wakapi-rs: frontend/dist not built</h1>\
             <p>Run <code>cd frontend &amp;&amp; npm install &amp;&amp; npm run build</code> \
             and rebuild the server.</p></body></html>",
        )
        .unwrap();
    }
    println!("cargo:rerun-if-changed=frontend");
}

fn copy_dir(src: &Path, dest: &Path) {
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dest.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir_all(&target).unwrap();
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
