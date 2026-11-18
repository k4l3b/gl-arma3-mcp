//! `--instance name=host:port[,token=secret]` parsing.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceSpec {
    pub name: String,
    /// `host:port`, resolved at connect time.
    pub addr: String,
    pub token: Option<String>,
}

pub fn parse_instance(s: &str) -> Result<InstanceSpec, String> {
    let mut parts = s.split(',');
    let head = parts.next().unwrap_or_default();
    let (name, addr) = head
        .split_once('=')
        .ok_or_else(|| format!("expected name=host:port, got {s:?}"))?;
    if name.trim().is_empty() {
        return Err(format!("instance name is empty in {s:?}"));
    }
    let (host, port) =
        addr.rsplit_once(':').ok_or_else(|| format!("missing port in {addr:?}"))?;
    if host.is_empty() || port.parse::<u16>().is_err() {
        return Err(format!("invalid host:port {addr:?}"));
    }
    let mut token = None;
    for opt in parts {
        match opt.split_once('=') {
            Some(("token", value)) if !value.is_empty() => token = Some(value.to_string()),
            _ => return Err(format!("unknown instance option {opt:?} (supported: token=...)")),
        }
    }
    Ok(InstanceSpec { name: name.trim().to_string(), addr: addr.to_string(), token })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic() {
        assert_eq!(
            parse_instance("local=127.0.0.1:9500").unwrap(),
            InstanceSpec { name: "local".into(), addr: "127.0.0.1:9500".into(), token: None }
        );
    }

    #[test]
    fn parses_token() {
        let s = parse_instance("server=localhost:9501,token=a=b").unwrap();
        assert_eq!(s.addr, "localhost:9501");
        assert_eq!(s.token.as_deref(), Some("a=b"));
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
