use std::time::Duration;

#[cfg(windows)]
use std::io::{BufRead, BufReader};

const PING: &[u8] = b"PING\n";
const MAX_STATUS_LINES: usize = 8;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(8);

fn is_pong_line(line: &[u8]) -> bool {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    line == b"PONG"
}

fn print_unexpected_line(line: &[u8]) {
    eprintln!(
        "Ignoring non-PONG device line: {}",
        String::from_utf8_lossy(line).trim()
    );
}

#[cfg(target_os = "linux")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use bluer::rfcomm::{SocketAddr, Stream};
    use std::env;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as AsyncBufReader};
    use tokio::time::timeout;

    let mut args = env::args().skip(1);
    let address = args
        .next()
        .ok_or("Usage on Linux: bthid-host-probe <Bluetooth-address> [RFCOMM-channel]")?;
    let channel = args
        .next()
        .map(|value| value.parse::<u8>())
        .transpose()?
        .unwrap_or(1);
    if args.next().is_some() {
        return Err("Too many arguments".into());
    }

    let address = address.parse()?;
    let mut stream = Stream::connect(SocketAddr::new(address, channel)).await?;
    stream.write_all(PING).await?;
    stream.flush().await?;

    let mut reader = AsyncBufReader::new(stream);
    for _ in 0..MAX_STATUS_LINES {
        let mut line = Vec::new();
        let count = timeout(RESPONSE_TIMEOUT, reader.read_until(b'\n', &mut line)).await??;
        if count == 0 {
            return Err("Bluetooth connection closed before PONG".into());
        }
        if is_pong_line(&line) {
            println!("Bluetooth SPP smoke test passed");
            return Ok(());
        }
        print_unexpected_line(&line);
    }

    Err("No PONG received after reading device status lines".into())
}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::env;
    use std::io::Write;

    let mut args = env::args().skip(1);
    let port_name = args
        .next()
        .ok_or("Usage on Windows: bthid-host-probe <Bluetooth COM-port>")?;
    if args.next().is_some() {
        return Err("Too many arguments".into());
    }

    let port = serialport::new(port_name, 9600)
        .timeout(RESPONSE_TIMEOUT)
        .open()?;
    let mut reader = BufReader::new(port);
    reader.get_mut().write_all(PING)?;
    reader.get_mut().flush()?;

    for _ in 0..MAX_STATUS_LINES {
        let mut line = Vec::new();
        reader.read_until(b'\n', &mut line)?;
        if is_pong_line(&line) {
            println!("Bluetooth SPP smoke test passed");
            return Ok(());
        }
        print_unexpected_line(&line);
    }

    Err("No PONG received after reading device status lines".into())
}

#[cfg(not(any(target_os = "linux", windows)))]
compile_error!("bthid-host-probe currently supports Linux and Windows only");

#[cfg(test)]
mod tests {
    use super::is_pong_line;

    #[test]
    fn accepts_pong_with_lf_or_crlf() {
        assert!(is_pong_line(b"PONG\n"));
        assert!(is_pong_line(b"PONG\r\n"));
    }

    #[test]
    fn rejects_other_or_partial_lines() {
        assert!(!is_pong_line(b"ERR\r\n"));
        assert!(!is_pong_line(b"PON"));
        assert!(!is_pong_line(b"PONG-extra\n"));
    }
}
