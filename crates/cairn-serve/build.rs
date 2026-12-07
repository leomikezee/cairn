//! Bundles the TypeScript of the web UI with esbuild. The server embeds the
//! bundle, so the `cairn` binary serves the whole app.
//!
//! esbuild comes from `flake.nix`. The environment variable `ESBUILD` can
//! name another esbuild program.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

/// The folder of the web UI. A change in it builds the bundle again.
const WEB_DIR: &str = "web";
/// The entry point of the TypeScript.
const ENTRY: &str = "web/src/main.ts";
/// The name of the bundle in the output folder of the build.
const BUNDLE: &str = "app.js";
/// The environment variable that names the esbuild program.
const ESBUILD_VARIABLE: &str = "ESBUILD";
/// The esbuild program when the variable is not set.
const ESBUILD: &str = "esbuild";
/// The oldest JavaScript that the bundle needs. Browsers from 2023 on run
/// it.
const TARGET: &str = "es2022";

fn main() {
    println!("cargo::rerun-if-changed={WEB_DIR}");
    println!("cargo::rerun-if-env-changed={ESBUILD_VARIABLE}");

    let out_dir = env::var_os("OUT_DIR").expect("cargo sets OUT_DIR for a build script");
    let bundle = PathBuf::from(out_dir).join(BUNDLE);
    let esbuild = env::var_os(ESBUILD_VARIABLE).unwrap_or_else(|| OsString::from(ESBUILD));

    let mut outfile = OsString::from("--outfile=");
    outfile.push(&bundle);
    let status = Command::new(&esbuild)
        .arg(ENTRY)
        .arg("--bundle")
        .arg("--minify")
        .arg("--format=esm")
        .arg(format!("--target={TARGET}"))
        .arg("--log-level=warning")
        .arg(outfile)
        .status();
    match status {
        Ok(status) if status.success() => {}
        Ok(status) => panic!("esbuild could not bundle {ENTRY}: {status}"),
        Err(error) => panic!(
            "cannot run {}: {error}. The web UI needs esbuild. Run the build in `nix develop`, \
             or set {ESBUILD_VARIABLE} to the esbuild program.",
            esbuild.to_string_lossy()
        ),
    }
}
