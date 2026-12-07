//! Bundles the TypeScript of the web UI with esbuild. The bundles are the
//! app, the markdown editor, and the service worker of the PWA. The server
//! embeds the bundles, so the `cairn` binary serves the whole app.
//!
//! esbuild comes from `flake.nix`. The environment variable `ESBUILD` can
//! name another esbuild program.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The folder of the web UI. A change in it builds the bundles again.
const WEB_DIR: &str = "web";
/// Each entry point of the TypeScript, the name of its bundle in the output
/// folder of the build, and the form of the bundle. The page loads the app
/// as a module. A service worker is a classic script in every browser, so
/// its bundle is a function that runs at once.
/// The markdown editor is its own bundle, so the app loads CodeMirror only
/// when a person edits a note.
const BUNDLES: [(&str, &str, &str); 3] = [
    ("web/src/main.ts", "app.js", "esm"),
    ("web/src/editor.ts", "editor.js", "esm"),
    ("web/worker/sw.ts", "sw.js", "iife"),
];
/// The packages that the repository keeps, such as CodeMirror. They are in
/// the layout of npm, so esbuild finds the imports between them.
/// `NODE_PATH` lets esbuild find the imports of `web/src/` too. No npm runs
/// in a build. `scripts/vendor-codemirror.sh` fetches them again.
const VENDOR_DIR: &str = "web/vendor/node_modules";
/// The environment variable that names the esbuild program.
const ESBUILD_VARIABLE: &str = "ESBUILD";
/// The esbuild program when the variable is not set.
const ESBUILD: &str = "esbuild";
/// The oldest JavaScript that the bundles need. Browsers from 2023 on run
/// it.
const TARGET: &str = "es2022";

fn main() {
    // The server embeds the icons with `include_bytes!`, so the compiler
    // follows them. This script does not read them.
    println!("cargo::rerun-if-changed={WEB_DIR}");
    println!("cargo::rerun-if-env-changed={ESBUILD_VARIABLE}");

    let out_dir =
        PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR for a build script"));
    let vendor = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR")
            .expect("cargo sets CARGO_MANIFEST_DIR for a build script"),
    )
    .join(VENDOR_DIR);
    let esbuild = env::var_os(ESBUILD_VARIABLE).unwrap_or_else(|| OsString::from(ESBUILD));
    for (entry, bundle, format) in BUNDLES {
        bundle_one(&esbuild, &vendor, entry, &out_dir.join(bundle), format);
    }
}

/// Bundles one entry point into one file. `vendor` is the folder of the
/// packages that the repository keeps.
fn bundle_one(esbuild: &OsString, vendor: &Path, entry: &str, bundle: &Path, format: &str) {
    let mut outfile = OsString::from("--outfile=");
    outfile.push(bundle);
    let status = Command::new(esbuild)
        .env("NODE_PATH", vendor)
        .arg(entry)
        .arg("--bundle")
        .arg("--minify")
        .arg(format!("--format={format}"))
        .arg(format!("--target={TARGET}"))
        .arg("--log-level=warning")
        .arg(outfile)
        .status();
    match status {
        Ok(status) if status.success() => {}
        Ok(status) => panic!("esbuild could not bundle {entry}: {status}"),
        Err(error) => panic!(
            "cannot run {}: {error}. The web UI needs esbuild. Run the build in `nix develop`, \
             or set {ESBUILD_VARIABLE} to the esbuild program.",
            esbuild.to_string_lossy()
        ),
    }
}
