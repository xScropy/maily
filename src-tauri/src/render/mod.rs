//! Turns an email body into a page that is safe to show.
//!
//! Three layers: the HTML is cleaned here, the page carries its own content policy
//! (no scripts, no network unless images are allowed), and the interface shows it
//! in a sandboxed frame with scripts turned off.

use ammonia::{Builder, UrlRelative};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static LINKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^\s<>"']+[^\s<>"'.,;:!?)\]]"#).unwrap());
static REMOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)(src|background)\s*=\s*["']?\s*https?:|url\(\s*(&quot;|["'])?\s*https?:"#).unwrap());

static CLEANER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut b = Builder::default();
    b.add_tags(["font", "center", "u", "main", "section", "address", "big", "small", "s"])
        .add_generic_attributes(["style", "align", "valign", "bgcolor", "width", "height", "dir", "color", "border", "class"])
        .add_tag_attributes("table", ["cellpadding", "cellspacing", "role", "background"])
        .add_tag_attributes("td", ["background", "colspan", "rowspan", "nowrap"])
        .add_tag_attributes("font", ["face", "size"])
        .rm_generic_attributes(["title"])
        .url_schemes(HashSet::from(["http", "https", "mailto", "tel", "cid", "data"]))
        .url_relative(UrlRelative::Deny)
        .link_rel(Some("noopener noreferrer"))
        .strip_comments(true)
        // data: is for inline pictures only, never for links.
        .attribute_filter(|element, attribute, value| {
            let v = value.trim_start().to_ascii_lowercase();
            if v.starts_with("data:") && !(element == "img" && attribute == "src" && v.starts_with("data:image/") && !v.starts_with("data:image/svg")) {
                return None;
            }
            Some(value.into())
        });
    b
});

pub struct Document {
    pub html: String,
    pub has_remote_images: bool,
}

pub fn clean(html: &str) -> String {
    CLEANER.clean(html).to_string()
}

pub fn document(html: &str, text: &str, allow_images: bool, inline: &HashMap<String, String>) -> Document {
    let mut body = if html.trim().is_empty() { from_text(text) } else { clean(html) };
    let has_remote_images = REMOTE.is_match(&body);
    for (cid, data) in inline {
        body = body.replace(&format!("cid:{}", html_escape::encode_double_quoted_attribute(cid)), data);
    }
    let images = if allow_images { "data: https: http:" } else { "data:" };
    Document {
        html: format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'none'; img-src {images}; style-src 'unsafe-inline'\">\
             <meta name=\"referrer\" content=\"no-referrer\"><style>{BASE}</style></head><body dir=\"auto\">{body}</body></html>"
        ),
        has_remote_images,
    }
}

const BASE: &str = "html{color-scheme:light}body{margin:0;padding:20px 22px;font:15px/1.6 'Rubik Variable','Segoe UI',system-ui,sans-serif;color:#33262b;background:#fffdfa;overflow-wrap:anywhere;overflow-y:hidden}\
img{max-width:100%;height:auto}table{max-width:100%}pre{white-space:pre-wrap}a{color:#8f3459}blockquote{margin:12px 0;padding-inline-start:14px;border-inline-start:3px solid #ecd9cf;color:#6d5960}p{margin:0 0 .9em}";

/// Plain text with paragraphs, links and per-paragraph direction for mixed languages.
fn from_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let mut out = String::new();
            let mut last = 0;
            for m in LINKS.find_iter(p) {
                out.push_str(&html_escape::encode_text(&p[last..m.start()]));
                out.push_str(&format!(
                    "<a href=\"{}\" rel=\"noopener noreferrer\">{}</a>",
                    html_escape::encode_double_quoted_attribute(m.as_str()),
                    html_escape::encode_text(m.as_str())
                ));
                last = m.end();
            }
            out.push_str(&html_escape::encode_text(&p[last..]));
            format!("<p dir=\"auto\">{}</p>", out.trim().replace('\n', "<br>"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(html: &str) -> Document {
        document(html, "", false, &HashMap::new())
    }

    #[test]
    fn removes_everything_that_can_run() {
        let nasty = [
            "<script>alert(1)</script>",
            "<img src=x onerror=alert(1)>",
            "<svg onload=alert(1)><script>alert(1)</script></svg>",
            "<a href=\"javascript:alert(1)\">x</a>",
            "<a href=\"data:text/html,<script>alert(1)</script>\">x</a>",
            "<iframe src=\"https://evil.test\"></iframe>",
            "<form action=\"https://evil.test\"><input name=password></form>",
            "<object data=\"x\"></object><embed src=\"x\">",
            "<meta http-equiv=refresh content=\"0;url=https://evil.test\">",
            "<base href=\"https://evil.test/\">",
            "<link rel=stylesheet href=\"https://evil.test/a.css\">",
            "<img src=\"data:image/svg+xml,<svg onload=alert(1)>\">",
            "<div onclick=alert(1)>x</div>",
            "<math><mtext><table><mglyph><style><img src=x onerror=alert(1)>",
        ];
        for n in nasty {
            let out = clean(n).to_lowercase();
            for bad in ["<script", "onerror=", "onload=", "onclick=", "javascript:", "data:text", "data:image/svg", "<iframe", "<form", "<input", "<object", "<embed", "<meta", "<base", "<link"] {
                assert!(!out.contains(bad), "{bad} survived in {out}");
            }
        }
    }

    #[test]
    fn blocks_trackers_until_allowed() {
        let d = page("<p>Hi</p><img src=\"https://track.test/o.gif\" width=1 height=1>");
        assert!(d.has_remote_images && d.html.contains("img-src data:;"));
        assert!(document("<img src=\"https://a.test/x.png\">", "", true, &HashMap::new()).html.contains("img-src data: https:"));
        assert!(page("<div style=\"background:url(https://t.test/x)\">a</div>").has_remote_images);
        assert!(!page("<p>Plain</p>").has_remote_images);
    }

    #[test]
    fn plain_text_is_escaped_and_linked() {
        let d = document("", "See <b>https://example.com/a?b=1&c=2</b>.\n\nمرحبا", false, &HashMap::new());
        assert!(d.html.contains("href=\"https://example.com/a?b=1&amp;c=2\""), "{}", d.html);
        assert!(d.html.contains("&lt;b&gt;") && d.html.contains("<p dir=\"auto\">مرحبا</p>"));
    }

    #[test]
    fn fills_in_inline_pictures() {
        let inline = HashMap::from([("logo@x".to_string(), "data:image/png;base64,AAAA".to_string())]);
        let d = document("<img src=\"cid:logo@x\">", "", false, &inline);
        assert!(d.html.contains("src=\"data:image/png;base64,AAAA\""), "{}", d.html);
    }
}
