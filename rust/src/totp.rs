//! TOTP (Time-based One-Time Password) manager complying with RFC 6238 / RFC 4226.

use data_encoding::BASE32;
use hmac::{Hmac, Mac};
use regex::Regex;
use sha1::Sha1;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

#[derive(Debug, Clone)]
pub struct ParsedTotp {
    pub issuer: String,
    pub account_name: String,
    pub secret: String,
    pub digits: u32,
    pub period: u32,
    pub algorithm: String,
}

#[derive(Debug, Clone)]
pub struct TotpCode {
    pub raw_code: String,
    pub formatted_code: String,
    pub time_remaining: u32,
    pub progress: f32,
}

/// Remove whitespace/dashes, uppercase, and pad to a multiple of 8 with '='.
pub fn clean_secret(raw: &str) -> String {
    let mut clean: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if clean.is_empty() {
        return clean;
    }
    let rem = clean.len() % 8;
    if rem != 0 {
        for _ in 0..(8 - rem) {
            clean.push('=');
        }
    }
    clean
}

/// Validate whether a string is a valid Base32 TOTP secret.
pub fn validate_secret(secret: &str) -> bool {
    let cleaned = clean_secret(secret);
    if cleaned.is_empty() {
        return false;
    }
    BASE32.decode(cleaned.as_bytes()).is_ok()
}

/// Parse an `otpauth://totp/...` URI.
pub fn parse_otpauth_uri(uri: &str) -> Result<ParsedTotp, String> {
    let parsed = Url::parse(uri.trim()).map_err(|e| format!("Invalid URI: {e}"))?;
    if !parsed.scheme().eq_ignore_ascii_case("otpauth") {
        return Err("URI scheme must be 'otpauth'".to_string());
    }

    let raw_path = parsed.path().trim_start_matches('/');
    let decoded_path = percent_decode(raw_path);
    let (path_issuer, account_name) = if let Some((i, a)) = decoded_path.split_once(':') {
        (i.to_string(), a.to_string())
    } else {
        (String::new(), decoded_path)
    };

    let mut secret = String::new();
    let mut issuer = path_issuer.clone();
    let mut digits = 6u32;
    let mut period = 30u32;
    let mut algorithm = "SHA1".to_string();

    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "secret" => secret = v.into_owned(),
            "issuer" => issuer = v.into_owned(),
            "digits" => {
                if let Ok(d) = v.parse::<u32>() {
                    digits = d;
                }
            }
            "period" => {
                if let Ok(p) = v.parse::<u32>() {
                    if p > 0 {
                        period = p;
                    }
                }
            }
            "algorithm" => algorithm = v.to_ascii_uppercase(),
            _ => {}
        }
    }

    if secret.is_empty() {
        return Err("Secret key missing from otpauth URI".to_string());
    }

    Ok(ParsedTotp {
        issuer: if !issuer.is_empty() {
            issuer
        } else if !path_issuer.is_empty() {
            path_issuer
        } else {
            "Unknown".to_string()
        },
        account_name: if !account_name.is_empty() {
            account_name
        } else {
            "Account".to_string()
        },
        secret: clean_secret(&secret),
        digits,
        period,
        algorithm,
    })
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Generate the current RFC 6238 TOTP code (SHA1).
pub fn generate_code(secret: &str, digits: u32, period: u32) -> Result<TotpCode, String> {
    let period = if period == 0 { 30 } else { period };
    let digits = if digits == 0 { 6 } else { digits };
    let cleaned = clean_secret(secret);
    let key = BASE32
        .decode(cleaned.as_bytes())
        .map_err(|e| format!("Invalid Base32 secret: {e}"))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs_f64();

    let counter = (now / period as f64).floor() as u64;
    let counter_bytes = counter.to_be_bytes();

    type HmacSha1 = Hmac<Sha1>;
    let mut mac = HmacSha1::new_from_slice(&key).map_err(|e| e.to_string())?;
    mac.update(&counter_bytes);
    let result = mac.finalize().into_bytes();

    let offset = (result[result.len() - 1] & 0x0f) as usize;
    let binary = ((result[offset] & 0x7f) as u32) << 24
        | (result[offset + 1] as u32) << 16
        | (result[offset + 2] as u32) << 8
        | (result[offset + 3] as u32);

    let modulo = 10u32.pow(digits);
    let code_num = binary % modulo;
    let raw_code = format!("{:0width$}", code_num, width = digits as usize);

    let formatted_code = match raw_code.len() {
        6 => format!("{} {}", &raw_code[..3], &raw_code[3..]),
        8 => format!("{} {}", &raw_code[..4], &raw_code[4..]),
        _ => raw_code.clone(),
    };

    let elapsed = now % period as f64;
    let time_remaining = (period as f64 - elapsed).floor() as u32;
    let progress = time_remaining as f32 / period as f32;

    Ok(TotpCode {
        raw_code,
        formatted_code,
        time_remaining,
        progress,
    })
}

/// Auto-detect if copied text is a 2FA TOTP secret key or `otpauth://` URI.
pub fn detect_totp_key(text: &str) -> Option<ParsedTotp> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 1. otpauth:// URI
    if trimmed.len() > 10 && trimmed[..10].eq_ignore_ascii_case("otpauth://") {
        if let Ok(parsed) = parse_otpauth_uri(trimmed) {
            return Some(parsed);
        }
    }

    static BASE32_RE: OnceLock<Regex> = OnceLock::new();
    let re = BASE32_RE.get_or_init(|| Regex::new(r"^[A-Z2-7]+$").unwrap());

    // 2. Chunked 4-char groups (4, 6, or 8 groups)
    if trimmed.contains(' ') {
        let chunks: Vec<&str> = trimmed.split_whitespace().collect();
        if matches!(chunks.len(), 4 | 6 | 8) && chunks.iter().all(|c| c.len() == 4) {
            let combined: String = chunks.concat().to_ascii_uppercase();
            if re.is_match(&combined) && validate_secret(&combined) {
                return Some(ParsedTotp {
                    issuer: "Auto-Detected".to_string(),
                    account_name: "Live Key".to_string(),
                    secret: combined,
                    digits: 6,
                    period: 30,
                    algorithm: "SHA1".to_string(),
                });
            }
        }
    }

    // 3. Continuous Base32 string (with optional spaces/dashes)
    let continuous: String = trimmed
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if matches!(continuous.len(), 16 | 20 | 24 | 26 | 32 | 40 | 64)
        && re.is_match(&continuous)
        && validate_secret(&continuous)
    {
        return Some(ParsedTotp {
            issuer: "Auto-Detected".to_string(),
            account_name: "Live Key".to_string(),
            secret: continuous,
            digits: 6,
            period: 30,
            algorithm: "SHA1".to_string(),
        });
    }

    None
}

/// Format a secret for display like `JBSW •••••• 3PXP`.
pub fn mask_secret(secret: &str) -> String {
    let cleaned = clean_secret(secret).replace('=', "");
    if cleaned.len() <= 8 {
        return cleaned;
    }
    format!(
        "{} {} {}",
        &cleaned[..4],
        "••••••",
        &cleaned[cleaned.len() - 4..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_and_validate() {
        assert_eq!(clean_secret("jbsw y3dp ehp k3pxp"), "JBSWY3DPEHPK3PXP");
        assert!(validate_secret("JBSWY3DPEHPK3PXP"));
        assert!(!validate_secret("NOT!VALID@BASE32"));
    }

    #[test]
    fn test_detect_chunked() {
        let detected = detect_totp_key("HXDM VJEC JJWS RB3H WIZR 4IFU GFTM XBOZ");
        assert!(detected.is_some());
        assert_eq!(detected.unwrap().secret, "HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ");
    }

    #[test]
    fn test_generate_code_shape() {
        let code = generate_code("JBSWY3DPEHPK3PXP", 6, 30).unwrap();
        assert_eq!(code.raw_code.len(), 6);
        assert_eq!(code.formatted_code.len(), 7);
        assert!(code.time_remaining <= 30);
    }
}
