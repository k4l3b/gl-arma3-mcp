//! Embeds a Windows version resource in `glmcp_x64.dll`, so Explorer's Properties → Details tab
//! shows the Product. FileVersion/ProductVersion come from `CARGO_PKG_VERSION` (ADR-0006).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_version_info(winresource::VersionInfo::FILETYPE, 2) // VFT_DLL
        .set("ProductName", "GravisLudum Arma 3 MCP")
        .set("FileDescription", "GravisLudum Arma 3 MCP Extension")
        .set("CompanyName", "GravisLudum")
        .set("LegalCopyright", "© 2026 GravisLudum")
        .set("OriginalFilename", "glmcp_x64.dll");
    res.compile().expect("compiling the version resource (needs the Windows SDK's rc.exe)");
}
