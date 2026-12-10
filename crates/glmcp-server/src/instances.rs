//! `--instance name=host:port[,token=secret]` parsing.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceSpec {
    pub name: String,
    /// `host:port`, resolved at connect time.
    pub addr: String,
    pub token: TokenSetting,
}

/// What `--instance` says about the Token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenSetting {
    /// No `token=`: `hello` carries none.
    None,
    /// The secret sent in `hello`.
    Set(String),
    /// A `token=` that can't work (e.g. an unexpanded `${VAR}`). Every request to this Instance
    /// fails with this message and nothing is sent; the other Instances keep working. Never
    /// holds a Token value.
    Misconfigured(String),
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
    let mut token = TokenSetting::None;
    for opt in parts {
        match opt.split_once('=') {
            Some(("token", value)) => token = token_setting(value),
            _ => return Err(format!("unknown instance option {opt:?} (supported: token=...)")),
        }
    }
    Ok(InstanceSpec { name: name.trim().to_string(), addr: addr.to_string(), token })
}

fn token_setting(value: &str) -> TokenSetting {
    if value.is_empty() {
        // Claude Code passes an empty variable as is, and PowerShell turns an unquoted
        // `${GLMCP_TOKEN}` into its own (empty) variable before Claude Code sees it.
        return TokenSetting::Misconfigured(
            "token is empty: if you used ${VAR}, the variable is empty, or PowerShell expanded it \
             (use single quotes)"
                .into(),
        );
    }
    match unexpanded_variable(value) {
        Some(var) => TokenSetting::Misconfigured(format!(
            "token is an unexpanded variable ${{{var}}}: set it as a Windows user environment \
             variable and restart your MCP client"
        )),
        None => TokenSetting::Set(value.to_string()),
    }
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

    fn token_of(s: &str) -> TokenSetting {
        parse_instance(s).unwrap().token
    }

    #[test]
    fn parses_basic() {
        assert_eq!(
            parse_instance("local=127.0.0.1:9500").unwrap(),
            InstanceSpec {
                name: "local".into(),
                addr: "127.0.0.1:9500".into(),
                token: TokenSetting::None
            }
        );
    }

    #[test]
    fn parses_token() {
        let s = parse_instance("server=localhost:9501,token=a=b").unwrap();
        assert_eq!(s.addr, "localhost:9501");
        assert_eq!(s.token, TokenSetting::Set("a=b".into()));
    }

    #[test]
    fn an_unexpanded_variable_misconfigures_the_instance() {
        assert_eq!(
            token_of("server=127.0.0.1:9501,token=${GLMCP_TOKEN}"),
            TokenSetting::Misconfigured(
                "token is an unexpanded variable ${GLMCP_TOKEN}: set it as a Windows user \
                 environment variable and restart your MCP client"
                    .into()
            )
        );
    }

    #[test]
    fn an_unexpanded_variable_with_a_default_names_only_the_variable() {
        let TokenSetting::Misconfigured(problem) =
            token_of("server=127.0.0.1:9501,token=${GLMCP_TOKEN:-hunter2}")
        else {
            panic!("expected misconfigured");
        };
        assert!(
            problem.starts_with("token is an unexpanded variable ${GLMCP_TOKEN}:"),
            "{problem}"
        );
        assert!(!problem.contains("hunter2"), "{problem}");
    }

    #[test]
    fn a_token_that_only_looks_like_a_variable_is_a_token() {
        for token in ["${}", "${1A}", "${A B}", "x${A}", "${A}x", "$GLMCP_TOKEN"] {
            assert_eq!(
                token_of(&format!("server=127.0.0.1:9501,token={token}")),
                TokenSetting::Set(token.into()),
                "{token}"
            );
        }
    }

    #[test]
    fn an_empty_token_misconfigures_the_instance() {
        assert_eq!(
            token_of("server=127.0.0.1:9501,token="),
            TokenSetting::Misconfigured(
                "token is empty: if you used ${VAR}, the variable is empty, or PowerShell \
                 expanded it (use single quotes)"
                    .into()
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
