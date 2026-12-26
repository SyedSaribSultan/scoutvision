//! The invite: who the host is and a secret, as one line to copy.

use anyhow::{bail, Result};
use iroh::EndpointId;

/// Without letters that look alike.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const START: &str = "scoutvision party";
const LENGTH: usize = 32 + 16 + 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Invite {
    pub host: EndpointId,
    pub secret: [u8; 16],
}

impl Invite {
    pub fn new(host: EndpointId) -> Self {
        Self { host, secret: rand::random() }
    }

    pub fn parse(text: &str) -> Result<Self> {
        // A friend may have written something before it.
        let code = text.to_ascii_lowercase().find(START).map_or(text, |at| &text[at + START.len()..]);
        let mut bytes = Vec::with_capacity(LENGTH);
        let (mut held, mut bits) = (0u32, 0);
        for letter in code.bytes().filter(u8::is_ascii_alphanumeric) {
            let letter = match letter.to_ascii_uppercase() {
                b'O' => b'0',
                b'I' | b'L' => b'1',
                other => other,
            };
            let Some(value) = LETTERS.iter().position(|l| *l == letter) else { bail!("This is not an invite") };
            held = (held << 5 | value as u32) & 0xfff;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                bytes.push((held >> bits) as u8);
            }
        }
        if bytes.len() != LENGTH || check(&bytes[..LENGTH - 1]) != bytes[LENGTH - 1] {
            bail!("The invite is not complete. Copy the whole line");
        }
        Ok(Self { host: EndpointId::from_bytes(bytes[..32].try_into()?)?, secret: bytes[32..48].try_into()? })
    }
}

/// Finds a line that was cut short or mistyped.
fn check(bytes: &[u8]) -> u8 {
    blake3::hash(bytes).as_bytes()[0]
}

impl std::fmt::Display for Invite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut bytes = [self.host.as_bytes().as_slice(), &self.secret].concat();
        bytes.push(check(&bytes));
        write!(f, "{START}")?;
        let bit = |at: usize| bytes.get(at / 8).map_or(0, |byte| byte >> (7 - at % 8) & 1);
        for (index, start) in (0..bytes.len() * 8).step_by(5).enumerate() {
            if index % 4 == 0 {
                write!(f, " ")?;
            }
            let value = (start..start + 5).fold(0, |value, at| value << 1 | bit(at));
            write!(f, "{}", LETTERS[value as usize] as char)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_copying() {
        let invite = Invite::new(iroh::SecretKey::generate().public());
        let text = invite.to_string();
        assert_eq!(Invite::parse(&text).unwrap(), invite);
        assert_eq!(Invite::parse(&format!("  {}\n", text.to_lowercase())).unwrap(), invite);
        assert_eq!(Invite::parse(&text.replace(' ', "").replace("scoutvisionparty", "")).unwrap(), invite);
    }

    #[test]
    fn says_no_to_anything_else() {
        let text = Invite::new(iroh::SecretKey::generate().public()).to_string();
        assert!(Invite::parse(&text[..text.len() - 4]).is_err());
        let last = if text.ends_with('0') { "G" } else { "0" };
        assert!(Invite::parse(&format!("{}{last}", &text[..text.len() - 6])).is_err());
        assert!(Invite::parse("https://example.com").is_err());
        assert!(Invite::parse("").is_err());
        assert!(Invite::parse("scoutvision party ü").is_err());
    }
}
