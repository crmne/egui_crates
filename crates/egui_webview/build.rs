//! Checks for the build tools that the `cef` feature needs, and tells the crate which CEF
//! archive the build used.
//!
//! On Windows and macOS, `cef-dll-sys` builds CEF's C++ wrapper with `CMake` and Ninja. Without
//! them it fails with an opaque `CMake` error, so we report the missing tool and how to install
//! it instead. On Linux it builds no wrapper and needs neither.
//!
//! Cargo does not order this script before the one in `cef-dll-sys`, but this one has nothing
//! to compile and nothing to download, so in practice it fails first.

use std::env;
use std::path::Path;

/// A build tool that the `cef` feature requires.
struct Tool {
    /// The name of the executable.
    name: &'static str,

    /// The environment variable that points at the executable instead, if any.
    env_override: Option<&'static str>,

    /// How to install it with Homebrew.
    brew: &'static str,

    /// How to install it with apt.
    apt: &'static str,

    /// How to install it with winget.
    winget: &'static str,
}

// TODO(emilk): remove `ninja` when `cef-dll-sys` no longer requires it:
// https://github.com/tauri-apps/cef-rs/pull/525
const TOOLS: &[Tool] = &[
    Tool {
        name: "cmake",
        env_override: Some("CMAKE"),
        brew: "brew install cmake",
        apt: "sudo apt install cmake",
        winget: "winget install Kitware.CMake",
    },
    Tool {
        name: "ninja",
        env_override: None,
        brew: "brew install ninja",
        apt: "sudo apt install ninja-build",
        winget: "winget install Ninja-build.Ninja",
    },
];

fn main() {
    cfg_aliases::cfg_aliases! {
        // CEF renders the page off screen, on the desktop platforms that CEF supports.
        cef_backend: { all(feature = "cef", any(target_os = "linux", target_os = "macos", target_os = "windows")) },

        // The page is an embedded view of the platform: an `<iframe>`.
        platform_backend: { target_arch = "wasm32" },
    }

    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=DOCS_RS");
    println!("cargo::rerun-if-env-changed=PATH");
    for tool in TOOLS {
        if let Some(env_override) = tool.env_override {
            println!("cargo::rerun-if-env-changed={env_override}");
        }
    }

    let has_cef = env::var_os("CARGO_FEATURE_CEF").is_some();
    let is_wasm = env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|arch| arch == "wasm32");
    // docs.rs builds with `cef/dox`, which builds nothing.
    let is_docs_rs = env::var_os("DOCS_RS").is_some();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    // `cef-dll-sys` builds no C++ wrapper on Linux.
    let is_linux = target_os == "linux";
    if !has_cef || is_wasm {
        return;
    }
    if is_docs_rs {
        // There is no CEF at build time, so there is no archive to name.
        println!("cargo::rustc-env=EGUI_WEBVIEW_CEF_ARCHIVE=");
        println!("cargo::rustc-env=EGUI_WEBVIEW_CEF_SHA1=");
        return;
    }

    if !is_linux {
        for tool in TOOLS {
            if !is_available(tool) {
                let Tool { name, .. } = tool;
                let install = install_command(tool);
                println!(
                    "cargo::error=The `cef` feature of `egui_webview` requires `{name}`, which \
                     was not found on `PATH`. Install it with `{install}`."
                );
            }
        }
    }

    println!("cargo::rerun-if-env-changed=DEP_CEF_DLL_WRAPPER_CEF_DIR");
    // `cef-dll-sys` tells us where it put CEF at build time.
    let Some(cef_dir) = env::var_os("DEP_CEF_DLL_WRAPPER_CEF_DIR") else {
        println!("cargo::error=`cef-dll-sys` didn't report where it put CEF");
        return;
    };
    export_archive(Path::new(&cef_dir));
}

/// Tells the crate which CEF archive `cef-dll-sys` downloaded, and its SHA-1. The app downloads
/// the same archive when it installs CEF at run time, so it gets the CEF that the bindings were
/// made for.
fn export_archive(cef_dir: &Path) {
    let path = cef_dir.join("archive.json");
    println!("cargo::rerun-if-changed={}", path.display());
    // Without the file, the crate still builds. It just can't install CEF at run time.
    let json = std::fs::read_to_string(&path).unwrap_or_default();
    let name = json_string(&json, "name").unwrap_or_default();
    let sha1 = json_string(&json, "sha1").unwrap_or_default();
    println!("cargo::rustc-env=EGUI_WEBVIEW_CEF_ARCHIVE={name}");
    println!("cargo::rustc-env=EGUI_WEBVIEW_CEF_SHA1={sha1}");
}

/// The string value of `key` in the flat JSON object `json`. It doesn't handle escapes, which
/// file names and hashes don't have.
fn json_string<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let (_, after_key) = json.split_once(&format!("\"{key}\""))?;
    let (_, after_quote) = after_key.split_once(':')?.1.split_once('"')?;
    Some(after_quote.split_once('"')?.0)
}

fn is_available(tool: &Tool) -> bool {
    let has_override = tool
        .env_override
        .is_some_and(|env_override| env::var_os(env_override).is_some());

    has_override || is_on_path(tool.name)
}

fn is_on_path(name: &str) -> bool {
    let file_name = format!("{name}{}", env::consts::EXE_SUFFIX);

    env::var_os("PATH")
        .is_some_and(|paths| env::split_paths(&paths).any(|dir| dir.join(&file_name).is_file()))
}

/// The install command for the OS that runs the build.
fn install_command(tool: &Tool) -> &'static str {
    let Tool {
        brew, apt, winget, ..
    } = tool;

    match env::consts::OS {
        "macos" => brew,
        "windows" => winget,
        _ => apt,
    }
}
