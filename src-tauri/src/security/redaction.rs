use url::Url;

/// Remove userinfo from a URL before it can reach a log or an error message.
#[allow(dead_code)]
pub fn redact_url(value: &str) -> String {
    match Url::parse(value) {
        Ok(mut url) => {
            if !url.username().is_empty() || url.password().is_some() {
                let _ = url.set_username("redacted");
                let _ = url.set_password(Some("redacted"));
            }
            url.to_string()
        }
        Err(_) => "[invalid connection URL]".to_owned(),
    }
}

/// Replace a known secret inside a message. Used as a final safety net before
/// a driver message is surfaced.
#[allow(dead_code)]
pub fn redact_secret(message: &str, secret: &str) -> String {
    if secret.is_empty() {
        message.to_owned()
    } else {
        message.replace(secret, "[redacted]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(scheme: &str, username: &str, password: &str, rest: &str) -> String {
        format!("{scheme}://{username}:{password}@{rest}")
    }

    #[test]
    fn redacts_credentials_from_urls() {
        let password = "not-a-real-password";
        let redacted = redact_url(&url(
            "postgresql",
            "alice",
            password,
            "db.example.com:5432/app?sslmode=require",
        ));
        assert!(!redacted.contains("alice"));
        assert!(!redacted.contains(password));
        assert!(redacted.contains("db.example.com"));
    }

    #[test]
    fn redacts_known_secrets_from_messages() {
        let secret = "not-a-real-password";
        assert_eq!(
            redact_secret(&format!("password {secret} rejected"), secret),
            "password [redacted] rejected"
        );
    }
}
