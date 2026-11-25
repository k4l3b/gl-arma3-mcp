//! `--instance name=host:port[,token=secret]` parsing.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceSpec {
    pub name: String,
    /// `host:port`, resolved at connect time.
    pub addr: String,
    pub token: Option<String>,
    /// Why this Instance can't be used (e.g. an unexpanded `${VAR}` Token). Every request to it
    /// fails with this message; the other Instances keep working. Never holds a Token value.
    pub problem: Option<String>,
}

pub fn parse_instance(s: &str) -> Result<InstanceSpec, String> {
    let mut parts = s.split(',');
    let head = parts.next().unwrap_or_default();
    let (name, addr) =
        head.split_once('=').ok_or_else(|| format!("expected name=host:port, got {s:?}"))?;
    if name.trim().is_empty() {
        return Err(format!("instance name is empty in {s:?}"));
    }
    let (host, port) = addr.rsplit_once(':').ok_or_else(|| format!("missing port in {addr:?}"))?;
    if host.is_empty() || port.parse::<u16>().is_err() {
        return Err(format!("invalid host:port {addr:?}"));
    }
    let mut token = None;
    let mut problem = None;
    for opt in parts {
        match opt.split_once('=') {
            // Claude Code passes an empty variable as is, and PowerShell turns an unquoted
            // `${GLMCP_TOKEN}` into its own (empty) variable before Claude Code sees it.
            Some(("token", "")) => {
                problem = Some(
                    "token is empty: if you used ${VAR}, the variable is empty or unset, or \
                     PowerShell expanded it (use single quotes)"
                        .to_string(),
                );
                token = None;
            }
            Some(("token", value)) => {
                problem = unexpanded_variable(value).map(|var| {
                    format!(
                        "token is an unexpanded variable ${{{var}}}: set it as a Windows user \
                         environment variable and restart Claude Code"
                    )
                });
                token = Some(value.to_string());
            }
            _ => return Err(format!("unknown instance option {opt:?} (supported: token=...)")),
        }
    }
    Ok(InstanceSpec { name: name.trim().to_string(), addr: addr.to_string(), token, problem })
}

/// The variable name when `value` is `${NAME}` or `${NAME:-default}` that the MCP client did not
/// expand. Only the name is returned: a default may be the secret itself.
fn unexpanded_variable(value: &str) -> Option<&str> {
    let inner = value.strip_prefix("${")?.strip_suffix('}')?;
    let name = inner.split_once(":-").map_or(inner, |(name, _)| name);
    let mut chars = name.chars();
    let first = chars.next()?;
    let valid = (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic() {
        assert_eq!(
            parse_instance("local=127.0.0.1:9500").unwrap(),
            InstanceSpec {
                name: "local".into(),
                addr: "127.0.0.1:9500".into(),
                token: None,
                problem: None
            }
        );
    }

    #[test]
    fn parses_token() {
        let s = parse_instance("server=localhost:9501,token=a=b").unwrap();
        assert_eq!(s.addr, "localhost:9501");
        assert_eq!(s.token.as_deref(), Some("a=b"));
    }

    #[test]
    fn an_unexpanded_variable_misconfigures_the_instance() {
        let s = parse_instance("server=127.0.0.1:9501,token=${GLMCP_TOKEN}").unwrap();
        assert_eq!(
            s.problem.as_deref(),
            Some(
                "token is an unexpanded variable ${GLMCP_TOKEN}: set it as a Windows user \
                 environment variable and restart Claude Code"
            )
        );
    }

    #[test]
    fn an_unexpanded_variable_with_a_default_names_only_the_variable() {
        let s = parse_instance("server=127.0.0.1:9501,token=${GLMCP_TOKEN:-hunter2}").unwrap();
        let problem = s.problem.unwrap();
        assert!(
            problem.starts_with("token is an unexpanded variable ${GLMCP_TOKEN}:"),
            "{problem}"
        );
        assert!(!problem.contains("hunter2"), "{problem}");
    }

    #[test]
    fn a_token_that_only_looks_like_a_variable_is_a_token() {
        for token in ["${}", "${1A}", "${A B}", "x${A}", "${A}x", "$GLMCP_TOKEN"] {
            let s = parse_instance(&format!("server=127.0.0.1:9501,token={token}")).unwrap();
            assert_eq!(s.problem, None, "{token}");
            assert_eq!(s.token.as_deref(), Some(token));
        }
    }

    #[test]
    fn an_empty_token_misconfigures_the_instance() {
        let s = parse_instance("server=127.0.0.1:9501,token=").unwrap();
        assert_eq!(s.token, None);
        assert_eq!(
            s.problem.as_deref(),
            Some(
                "token is empty: if you used ${VAR}, the variable is empty or unset, or \
                 PowerShell expanded it (use single quotes)"
            )
        );
    }

    #[test]
    fn rejects_missing_name() {
        assert!(parse_instance("127.0.0.1:9500").is_err());
        assert!(parse_instance("=127.0.0.1:9500").is_err());
    }

    #[test]
    fn rejects_bad_port() {
        assert!(parse_instance("local=127.0.0.1").is_err());
        assert!(parse_instance("local=127.0.0.1:99999").is_err());
    }

    #[test]
    fn rejects_unknown_option() {
        assert!(parse_instance("local=127.0.0.1:9500,foo=bar").is_err());
    }
}
