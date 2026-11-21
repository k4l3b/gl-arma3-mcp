//! Embeds a Windows icon and version resource in `glmcp-arma3-server.exe`, so Explorer shows the
//! logo and Properties → Details shows the Product. FileVersion/ProductVersion come from
//! `CARGO_PKG_VERSION` (ADR-0006).

use std::path::PathBuf;

const LOGO_PNG: &str = "../../art/logo.png";

fn main() {
    println!("cargo:rerun-if-changed={LOGO_PNG}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let png = std::fs::read(LOGO_PNG).expect("reading art/logo.png");
    let ico = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("logo.ico");
    std::fs::write(&ico, ico_from_png(&png)).expect("writing logo.ico");

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico.to_str().unwrap())
        .set("ProductName", "GravisLudum Arma 3 MCP")
        .set("FileDescription", "GravisLudum Arma 3 MCP Server")
        .set("CompanyName", "GravisLudum")
        .set("LegalCopyright", "© 2026 GravisLudum")
        .set("OriginalFilename", "glmcp-arma3-server.exe");
    // Only the exe: the crate's lib and test binaries need no resource.
    res.compile_for("glmcp-arma3-server")
        .expect("compiling the version resource (needs the Windows SDK's rc.exe)");
}

/// A one-image `.ico` holding the PNG as is (PNG entries are valid ICO images since Windows Vista),
/// so the PNG in `art/` stays the only source of the logo.
fn ico_from_png(png: &[u8]) -> Vec<u8> {
    // The PNG's IHDR chunk holds its width and height (big-endian) at bytes 16..24.
    let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
    assert!(width <= 256 && height <= 256, "art/logo.png must be at most 256×256 for an icon");
    // In an ICO directory entry, 0 means 256.
    let side = |n: u32| if n == 256 { 0 } else { n as u8 };
    let mut ico = Vec::with_capacity(22 + png.len());
    ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]); // reserved, type 1 (icon), one image
    ico.extend_from_slice(&[side(width), side(height), 0, 0]); // size, no palette, reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // colour planes
    ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes()); // image data right after this header
    ico.extend_from_slice(png);
    ico
}
