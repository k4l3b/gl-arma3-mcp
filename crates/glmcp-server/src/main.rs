//! GravisLudum Arma 3 MCP Server: stdio MCP server that executes SQF in running Arma 3 instances.
//! stdout carries the MCP protocol; diagnostics go to stderr only.

use anyhow::Context;
use clap::Parser;
use glmcp_server::instances::{InstanceSpec, parse_instance};
use glmcp_server::tools::ArmaServer;
use rmcp::ServiceExt;

#[derive(Parser)]
#[command(version, about = "MCP server that executes SQF in running Arma 3 instances")]
struct Args {
    /// Game instance: name=host:port[,token=secret]. Repeatable; the first is the default.
    /// Default: local=127.0.0.1:9500
    #[arg(long = "instance", value_parser = parse_instance)]
    instances: Vec<InstanceSpec>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = Args::parse();
    if args.instances.is_empty() {
        args.instances.push(parse_instance("local=127.0.0.1:9500").expect("valid default"));
    }
    for i in &args.instances {
        eprintln!("glmcp-arma3-server: instance {} -> {}", i.name, i.addr);
    }
    let service = ArmaServer::new(args.instances)
        .serve(rmcp::transport::stdio())
        .await
        .context("starting MCP server on stdio")?;
    service.waiting().await?;
    Ok(())
}
