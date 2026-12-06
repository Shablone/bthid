use std::error::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetLayout {
    Us,
    De,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Move { x: i8, y: i8, wheel: i8 },
    LeftClick,
    RightClick,
}

impl MouseAction {
    pub(crate) fn command(self) -> Result<String, Box<dyn Error>> {
        match self {
            Self::Move { x, y, wheel } if x != i8::MIN && y != i8::MIN && wheel != i8::MIN => {
                Ok(format!("M:{x},{y},{wheel}"))
            }
            Self::Move { .. } => Err("Mouse values must be between -127 and 127".into()),
            Self::LeftClick => Ok("CLICK:L".to_owned()),
            Self::RightClick => Ok("CLICK:R".to_owned()),
        }
    }
}

impl TargetLayout {
    pub fn command(self) -> &'static [u8] {
        match self {
            Self::Us => b"SETUS",
            Self::De => b"SETDE",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Us => "US",
            Self::De => "DE",
        }
    }

    pub(crate) fn ack(self) -> &'static str {
        match self {
            Self::Us => "LAYOUT_US",
            Self::De => "LAYOUT_DE",
        }
    }
}

pub(crate) fn parse_log_chunk(value: &[u8]) -> Result<(usize, &[u8]), Box<dyn Error>> {
    let newline = value
        .iter()
        .position(|byte| *byte == b'\n')
        .ok_or("Log chunk has no offset header")?;
    let start = std::str::from_utf8(&value[..newline])?.parse::<usize>()?;
    Ok((start, &value[newline + 1..]))
}

pub(crate) fn validate_response(value: &[u8], expected: &[&str]) -> Result<String, Box<dyn Error>> {
    let response = std::str::from_utf8(value)?;
    if expected.contains(&response) {
        Ok(response.to_owned())
    } else {
        Err(format!("Unexpected device response: {response}").into())
    }
}

#[cfg(test)]
mod tests {
    use super::{MouseAction, parse_log_chunk, validate_response};

    #[test]
    fn log_chunk_splits_offset_header_from_text() {
        let (start, chunk) = parse_log_chunk(b"1200\nboot\n").unwrap();
        assert_eq!(start, 1200);
        assert_eq!(chunk, b"boot\n");
        assert!(parse_log_chunk(b"no header").is_err());
    }

    #[test]
    fn mouse_commands_encode_values_and_reject_out_of_range() {
        assert_eq!(
            MouseAction::Move {
                x: -127,
                y: 127,
                wheel: 1
            }
            .command()
            .unwrap(),
            "M:-127,127,1"
        );
        assert_eq!(MouseAction::LeftClick.command().unwrap(), "CLICK:L");
        assert_eq!(MouseAction::RightClick.command().unwrap(), "CLICK:R");
        assert!(
            MouseAction::Move {
                x: -128,
                y: 0,
                wheel: 0
            }
            .command()
            .is_err()
        );
    }

    #[test]
    fn response_must_match_expected_acknowledgement() {
        assert_eq!(
            validate_response(b"ACK_KEY", &["ACK_KEY"]).unwrap(),
            "ACK_KEY"
        );
        assert!(validate_response(b"ERR_KEY", &["ACK_KEY"]).is_err());
        assert!(validate_response(b"ACK_COMBO", &["ACK_KEY"]).is_err());
        assert!(validate_response(&[0xff], &["ACK_KEY"]).is_err());
    }
}
