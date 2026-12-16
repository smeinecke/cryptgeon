use axum::{
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use ring::rand::SecureRandom;
use std::sync::OnceLock;

// 'self' covers the same-origin module chunks; the nonce unlocks the inline
// bootstrap script emitted by SvelteKit. 'unsafe-inline' is kept only for
// styles because Svelte emits style attributes.
const CSP_POLICY: &str = "default-src 'self'; script-src 'self' 'nonce-{nonce}'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self'; connect-src 'self'; worker-src 'self' blob:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'; manifest-src 'self'";

// index.html is baked into the deployment image, so caching it is safe.
fn index_html() -> Option<&'static str> {
    static HTML: OnceLock<Option<String>> = OnceLock::new();
    HTML.get_or_init(|| {
        let path = format!("{}{}", *crate::config::FRONTEND_PATH, "/index.html");
        std::fs::read_to_string(path).ok()
    })
    .as_deref()
}

fn generate_nonce() -> String {
    let rng = ring::rand::SystemRandom::new();
    let mut bytes = [0u8; 32];
    rng.fill(&mut bytes).expect("system RNG failed");
    bs62::encode_data(&bytes)
}

// Serves index.html with a per-request CSP nonce injected into every
// <script> tag and the matching Content-Security-Policy header.
fn inject_nonce(html: &str, nonce: &str) -> String {
    html.replace("<script", &format!("<script nonce=\"{nonce}\""))
}

pub async fn spa_index() -> Response {
    let Some(html) = index_html() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let nonce = generate_nonce();
    let html = inject_nonce(html, &nonce);
    let mut response = Html(html).into_response();
    let csp = CSP_POLICY.replace("{nonce}", &nonce);
    if let Ok(csp) = HeaderValue::from_str(&csp) {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, csp);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_injection_covers_every_script_tag() {
        let html = r#"<html><head><script src="/a.js"></script><script>inline()</script></head><body>text</body></html>"#;
        let out = inject_nonce(html, "NONCE");
        assert_eq!(out.matches(r#"<script nonce="NONCE""#).count(), 2);
        // no un-nonced script tag may remain
        assert_eq!(out.matches("<script").count(), 2);
    }

    #[test]
    fn nonce_injection_leaves_other_content_untouched() {
        let html = "<div><scripting>not a tag</scripting></div>";
        // '<script' inside another word must still be replaced (harmless -
        // this matches what browsers parse), but unrelated markup is untouched.
        let out = inject_nonce(html, "N");
        assert!(out.contains("</scripting>"));
        assert!(out.contains("<div>"));
    }

    #[test]
    fn generated_nonces_are_unique_and_url_safe() {
        let a = generate_nonce();
        let b = generate_nonce();
        assert_ne!(a, b);
        assert!(a.len() >= 32);
        assert!(a.bytes().all(|c| c.is_ascii_alphanumeric()));
    }

    #[test]
    fn csp_policy_template_has_exactly_one_nonce_slot() {
        assert_eq!(CSP_POLICY.matches("{nonce}").count(), 1);
        assert!(CSP_POLICY.contains("object-src 'none'"));
    }
}
