//! GravisLudum Arma 3 MCP Server: stdio MCP server that executes SQF in running Arma 3 instances.
//! stdout carries the MCP protocol; diagnostics go to stderr only (or to the `--log-dir` file).

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::Parser;
use glmcp_protocol::log::Log;
use glmcp_server::instances::{InstanceSpec, TokenSetting, parse_instance};
use glmcp_server::tools::ArmaServer;
use rmcp::ServiceExt;

#[derive(Parser)]
#[command(version, about = "MCP server that executes SQF in running Arma 3 instances")]
struct Args {
    /// Game instance: name=host:port[,token=secret]. Repeatable; the first is the default.
    /// Default: local=127.0.0.1:9500
    #[arg(long = "instance", value_parser = parse_instance)]
    instances: Vec<InstanceSpec>,

    /// Write a log file (glmcp_mcp_<date>_<time>_<pid>.log) in this folder, created if missing.
    /// A relative path is relative to the working directory. Default: no log file.
    #[arg(long = "log-dir", value_name = "PATH")]
    log_dir: Option<PathBuf>,
}

/// How long to wait at exit for queued log lines to reach the file.
const LOG_FLUSH_MAX: Duration = Duration::from_secs(2);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = Args::parse();
    if args.instances.is_empty() {
        args.instances.push(parse_instance("local=127.0.0.1:9500").expect("valid default"));
    }
    for i in &args.instances {
        eprintln!("glmcp-arma3-server: instance {} -> {}", i.name, i.addr);
        if let TokenSetting::Misconfigured(problem) = &i.token {
            eprintln!("glmcp-arma3-server: instance {} misconfigured: {problem}", i.name);
        }
    }
    let log = open_log(args.log_dir.as_deref());
    log.event(|| started_line(&args.instances));

    let result = serve(args.instances, log.clone()).await;
    match &result {
        Ok(()) => log.event(|| "stopped".into()),
        Err(e) => log.event(|| format!("stopped: {e:#}")),
    }
    // Blocks this thread, which is fine: the MCP service has already stopped.
    log.flush(LOG_FLUSH_MAX);
    result
}

async fn serve(instances: Vec<InstanceSpec>, log: Log) -> anyhow::Result<()> {
    let service = ArmaServer::new(instances, log)
        .serve(rmcp::transport::stdio())
        .await
        .context("starting MCP server on stdio")?;
    service.waiting().await?;
    Ok(())
}

/// Best-effort: a log that cannot be opened is reported on stderr and the server keeps going.
fn open_log(dir: Option<&std::path::Path>) -> Log {
    let Some(dir) = dir else { return Log::disabled() };
    let pid = std::process::id().to_string();
    match Log::open(dir, "mcp", chrono::Local::now(), Some(&pid)) {
        Ok(log) => log,
        Err(e) => {
            eprintln!("glmcp-arma3-server: cannot open log file in {}: {e}", dir.display());
            Log::disabled()
        }
    }
}

/// Never includes a Token value, only whether one is set, or why the Instance is misconfigured.
fn started_line(instances: &[InstanceSpec]) -> String {
    let list: Vec<_> = instances
        .iter()
        .map(|i| match &i.token {
            TokenSetting::None => format!("{}={} token=no", i.name, i.addr),
            TokenSetting::Set(_) => format!("{}={} token=yes", i.name, i.addr),
            TokenSetting::Misconfigured(why) => {
                format!("{}={} misconfigured: {why}", i.name, i.addr)
            }
        })
        .collect();
    format!("mcp server {} started; instances: {}", env!("CARGO_PKG_VERSION"), list.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_dir_is_optional() {
        let args = Args::try_parse_from(["glmcp-arma3-server"]).unwrap();
        assert_eq!(args.log_dir, None);
    }

    #[test]
    fn log_dir_takes_a_path() {
        let args =
            Args::try_parse_from(["glmcp-arma3-server", "--log-dir", r"E:\logs dir"]).unwrap();
        assert_eq!(args.log_dir, Some(PathBuf::from(r"E:\logs dir")));
    }

    #[test]
    fn log_dir_needs_a_value() {
        assert!(Args::try_parse_from(["glmcp-arma3-server", "--log-dir"]).is_err());
    }

    #[test]
    fn started_line_never_has_the_token() {
        let specs = [
            parse_instance("local=127.0.0.1:9500").unwrap(),
            parse_instance("server=127.0.0.1:9501,token=hunter2").unwrap(),
        ];
        let line = started_line(&specs);
        assert!(line.ends_with(
            "started; instances: local=127.0.0.1:9500 token=no, server=127.0.0.1:9501 token=yes"
        ));
        assert!(!line.contains("hunter2"), "{line}");
    }

    #[test]
    fn started_line_names_a_misconfigured_instance() {
        let specs = [parse_instance("server=127.0.0.1:9501,token=").unwrap()];
        let line = started_line(&specs);
        assert!(
            line.ends_with(
                "started; instances: server=127.0.0.1:9501 misconfigured: token is empty: if you \
                 used ${VAR}, the variable is empty, or PowerShell expanded it (use single quotes)"
            ),
            "{line}"
        );
    }
}
