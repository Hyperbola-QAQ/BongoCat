//! Independent random values for room keys and device identities.

/// 32 bytes from the OS entropy pool, rendered as lowercase hex.
pub fn generate_token() -> std::io::Result<String> {
    random_hex::<32>()
}

/// Windows has no /etc/machine-id. Persist this value once per new profile.
#[cfg(target_os = "windows")]
pub fn generate_device_id() -> std::io::Result<String> {
    random_hex::<8>()
}

fn random_hex<const N: usize>() -> std::io::Result<String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_hex_and_unique() {
        let first = generate_token().unwrap();
        let second = generate_token().unwrap();
        assert_eq!(first.len(), 64, "32 bytes render as 64 hex characters");
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(first, second, "two calls must not collide");
    }
}
