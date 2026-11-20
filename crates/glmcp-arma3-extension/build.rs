//! Stamps the Product version into the DLL's Windows version resource: Arma's RPT prints it on
//! the `CallExtension loaded: glmcp (...) [x.y.z]` line, which otherwise reads `[0.0.0]`.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set("FileDescription", "GravisLudum Arma 3 MCP Server extension")
        .set("ProductName", "gl-arma3-mcp")
        .set("OriginalFilename", "glmcp_x64.dll");
    res.compile().expect("compile the Windows version resource");
}
