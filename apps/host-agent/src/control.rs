use anyhow::{Result, bail};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};

const MAX_CONTROL_LINE_BYTES: usize = 2_048;

pub async fn wait_for_shutdown() -> Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        if line.len() > MAX_CONTROL_LINE_BYTES {
            bail!("Host Agent control line exceeded the fixed size limit");
        }
        if is_shutdown_command(&line) {
            return Ok(());
        }
    }
    Ok(())
}

fn is_shutdown_command(line: &str) -> bool {
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    object.len() == 1 && object.get("type").and_then(Value::as_str) == Some("shutdown")
}

#[cfg(test)]
mod tests {
    use super::is_shutdown_command;

    #[test]
    fn accepts_only_the_exact_typed_shutdown_envelope() {
        assert!(is_shutdown_command(r#"{"type":"shutdown"}"#));
        assert!(!is_shutdown_command(r#"{"type":"shutdown","pid":1}"#));
        assert!(!is_shutdown_command(r#"{"type":"restart"}"#));
        assert!(!is_shutdown_command(r#"{"command":"shutdown"}"#));
        assert!(!is_shutdown_command("shutdown"));
    }
}
