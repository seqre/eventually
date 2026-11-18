//! A task's description (T17): GitHub-flavoured Markdown turned into HTML for its page, and into
//! a plain excerpt for a glance from its row. What one member writes is read by the others, so
//! nothing in it can run on the page: HTML typed into it shows as text, links go only to web and
//! email addresses or within the app, and images only to web addresses. Web addresses written out
//! are linked, and links to them open in a new tab. Styles: `style/components/description.css`.

use pulldown_cmark::{
    CowStr, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd, TextMergeStream, html,
};
use pulldown_cmark_escape::{escape_href, escape_html};

/// GitHub's extras to `CommonMark`.
fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM
}

/// The HTML of a description.
pub(crate) fn to_html(text: &str) -> String {
    let mut filter = Filter::default();
    let events = TextMergeStream::new(Parser::new_ext(text, options()))
        .flat_map(|event| filter.event(event));
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

/// The start of a description as plain text: what it says without the Markdown, a heading
/// followed by a colon, cut at a word with "…" after `limit` characters. Footnotes are left out.
pub(crate) fn excerpt(text: &str, limit: usize) -> String {
    let mut plain = String::new();
    let mut in_footnote = false;
    for event in Parser::new_ext(text, options()) {
        match event {
            Event::Start(Tag::FootnoteDefinition(_)) => in_footnote = true,
            Event::End(TagEnd::FootnoteDefinition) => in_footnote = false,
            _ if in_footnote => {}
            Event::Text(text) | Event::Code(text) | Event::Html(text) | Event::InlineHtml(text) => {
                plain.push_str(&text);
            }
            Event::End(TagEnd::Heading(_)) => plain.push_str(": "),
            // the end of a block, a cell or a line, not of a run of bold or a link
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Item
                | TagEnd::TableCell
                | TagEnd::CodeBlock
                | TagEnd::HtmlBlock
                | TagEnd::BlockQuote(_),
            )
            | Event::SoftBreak
            | Event::HardBreak => plain.push(' '),
            _ => {}
        }
    }
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if plain.chars().count() <= limit {
        return plain;
    }
    let cut: String = plain.chars().take(limit).collect();
    let cut = cut
        .rsplit_once(' ')
        .map_or(cut.as_str(), |(words, _)| words);
    format!("{}…", cut.trim_end_matches([',', ';', ':', '.', ' ']))
}

/// Where the events so far have left the text.
#[derive(Default)]
struct Filter {
    /// For each link or image open now, whether its tags are left out, being unsafe.
    open: Vec<bool>,
    in_code_block: bool,
}

impl Filter {
    fn event<'a>(&mut self, event: Event<'a>) -> Vec<Event<'a>> {
        match event {
            // HTML shows as what was typed: a block of it as a paragraph
            Event::Start(Tag::HtmlBlock) => vec![Event::Start(Tag::Paragraph)],
            Event::End(TagEnd::HtmlBlock) => vec![Event::End(TagEnd::Paragraph)],
            Event::Html(text) | Event::InlineHtml(text) => vec![Event::Text(text)],
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            }) => {
                let url = match link_type {
                    LinkType::Email => Some(format!("mailto:{dest_url}")),
                    _ => safe_url(&dest_url, LINK_SCHEMES),
                };
                self.open.push(url.is_none());
                url.map(|url| link_start(&url, &title))
                    .into_iter()
                    .collect()
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let url = safe_url(&dest_url, IMAGE_SCHEMES).filter(|url| has_scheme(url));
                // without one, its alt text stays
                self.open.push(url.is_none());
                url.map(|url| {
                    Event::Start(Tag::Image {
                        link_type,
                        dest_url: url.into(),
                        title,
                        id,
                    })
                })
                .into_iter()
                .collect()
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                if self.open.pop().unwrap_or(false) {
                    Vec::new()
                } else {
                    vec![event]
                }
            }
            // the description sits under its page's title and its own section head, so its
            // headings start two levels down: `#` is an h3
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) => vec![Event::Start(Tag::Heading {
                level: under_section(level),
                id,
                classes,
                attrs,
            })],
            Event::End(TagEnd::Heading(level)) => {
                vec![Event::End(TagEnd::Heading(under_section(level)))]
            }
            Event::Start(Tag::CodeBlock(_)) => {
                self.in_code_block = true;
                vec![event]
            }
            Event::End(TagEnd::CodeBlock) => {
                self.in_code_block = false;
                vec![event]
            }
            Event::Text(text) if self.open.is_empty() && !self.in_code_block => autolink(text),
            event => vec![event],
        }
    }
}

/// A heading's level two levels down, as far as h6.
fn under_section(level: HeadingLevel) -> HeadingLevel {
    match level {
        HeadingLevel::H1 => HeadingLevel::H3,
        HeadingLevel::H2 => HeadingLevel::H4,
        HeadingLevel::H3 => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}

/// The schemes a link can have; a link without one stays within the app.
const LINK_SCHEMES: &[&str] = &["http", "https", "mailto"];
/// The schemes an image can have.
const IMAGE_SCHEMES: &[&str] = &["http", "https"];

/// The address as the link or image gets it, or `None` when its scheme isn't one of `schemes`.
/// Browsers skip control characters and the spaces around an address, so those don't hide a
/// scheme here either.
fn safe_url(url: &str, schemes: &[&str]) -> Option<String> {
    let url: String = url.chars().filter(|c| !c.is_control()).collect();
    let url = url.trim();
    let scheme = url
        .find([':', '/', '?', '#'])
        .filter(|&end| url[end..].starts_with(':'))
        .map(|end| &url[..end]);
    match scheme {
        Some(scheme) if !schemes.iter().any(|s| s.eq_ignore_ascii_case(scheme)) => None,
        _ => Some(url.to_owned()),
    }
}

fn has_scheme(url: &str) -> bool {
    url.find([':', '/', '?', '#'])
        .is_some_and(|end| url[end..].starts_with(':'))
}

/// The opening tag of a link: one to a web address opens in a new tab.
fn link_start(url: &str, title: &str) -> Event<'static> {
    let mut tag = String::from("<a href=\"");
    escape_href(&mut tag, url).expect("writing to a string can't fail");
    tag.push('"');
    if !title.is_empty() {
        tag.push_str(" title=\"");
        escape_html(&mut tag, title).expect("writing to a string can't fail");
        tag.push('"');
    }
    if ["http:", "https:"]
        .iter()
        .any(|scheme| starts_with_ignore_case(url, scheme))
    {
        tag.push_str(" target=\"_blank\" rel=\"noopener noreferrer\"");
    }
    tag.push('>');
    Event::InlineHtml(tag.into())
}

/// Text with the web addresses in it written out as links, as GitHub does: from `http://`,
/// `https://` or `www.` to the next space, without the punctuation that ends a sentence after it.
fn autolink(text: CowStr<'_>) -> Vec<Event<'_>> {
    let mut events = Vec::new();
    let mut rest = &*text;
    let mut start_of_word = true;
    let mut plain = String::new();
    while let Some(ch) = rest.chars().next() {
        let found = start_of_word
            .then(|| {
                ["https://", "http://", "www."]
                    .into_iter()
                    .find(|p| starts_with_ignore_case(rest, p))
            })
            .flatten()
            .map(|prefix| (prefix, address_length(rest)))
            .filter(|(prefix, length)| *length > prefix.len());
        if let Some((prefix, length)) = found {
            if !plain.is_empty() {
                events.push(Event::Text(std::mem::take(&mut plain).into()));
            }
            let address = &rest[..length];
            let url = if prefix == "www." {
                format!("https://{address}")
            } else {
                address.to_owned()
            };
            events.push(link_start(&url, ""));
            events.push(Event::Text(address.to_owned().into()));
            events.push(Event::End(TagEnd::Link));
            rest = &rest[length..];
            start_of_word = false;
            continue;
        }
        plain.push(ch);
        start_of_word = !ch.is_alphanumeric();
        rest = &rest[ch.len_utf8()..];
    }
    if events.is_empty() {
        return vec![Event::Text(text)];
    }
    if !plain.is_empty() {
        events.push(Event::Text(plain.into()));
    }
    events
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// How long the address at the start of `text` is: up to a space or `<`, less the punctuation
/// after it, and a closing bracket that doesn't close one in it.
fn address_length(text: &str) -> usize {
    let mut address = &text[..text
        .find(|c: char| c.is_whitespace() || c == '<')
        .unwrap_or(text.len())];
    loop {
        let trimmed =
            address.trim_end_matches(['?', '!', '.', ',', ':', ';', '*', '_', '~', '"', '\'']);
        let trimmed = match trimmed.strip_suffix(')') {
            Some(inner) if trimmed.matches(')').count() > trimmed.matches('(').count() => inner,
            _ => trimmed,
        };
        if trimmed.len() == address.len() {
            return address.len();
        }
        address = trimmed;
    }
}

#[cfg(test)]
mod tests {
    use super::{excerpt, to_html};

    #[test]
    fn an_excerpt_is_the_plain_text_cut_at_a_word() {
        let text = "Buy **two tins**, then `tape`.\n\n## Steps\n\n1. Tape the skirting\n2. Fill <b>it</b>\n\nSee[^1].\n\n[^1]: Not this.";
        assert_eq!(
            excerpt(text, 200),
            "Buy two tins, then tape. Steps: Tape the skirting Fill <b>it</b> See."
        );
        assert_eq!(excerpt(text, 32), "Buy two tins, then tape. Steps…");
        assert_eq!(excerpt(text, 14), "Buy two tins…");
    }

    #[test]
    fn markdown_with_the_github_extras() {
        assert_eq!(
            to_html(
                "# Steps\n\n- [x] **tape**\n- [ ] ~~old~~ new\n\n| a | b |\n|---|--:|\n| 1 | 2 |"
            ),
            "<h3>Steps</h3>\n<ul>\n<li><input disabled=\"\" type=\"checkbox\" checked=\"\"/>\n<strong>tape</strong></li>\n<li><input disabled=\"\" type=\"checkbox\"/>\n<del>old</del> new</li>\n</ul>\n<table><thead><tr><th>a</th><th style=\"text-align: right\">b</th></tr></thead><tbody>\n<tr><td>1</td><td style=\"text-align: right\">2</td></tr>\n</tbody></table>\n"
        );
    }

    #[test]
    fn headings_start_under_the_section_head() {
        assert_eq!(to_html("## Steps"), "<h4>Steps</h4>\n");
        assert_eq!(
            to_html("### Paint\n\n#### Brushes"),
            "<h5>Paint</h5>\n<h6>Brushes</h6>\n"
        );
    }

    #[test]
    fn html_shows_as_text() {
        assert_eq!(
            to_html("<script>alert(1)</script>\n\nhi <img src=x onerror=alert(1)>"),
            "<p>&lt;script&gt;alert(1)&lt;/script&gt;\n</p>\n<p>hi &lt;img src=x onerror=alert(1)&gt;</p>\n"
        );
    }

    #[test]
    fn links_go_only_to_safe_places() {
        assert_eq!(
            to_html("[shop](https://example.com/a?b=1&c \"Paint\")"),
            "<p><a href=\"https://example.com/a?b=1&amp;c\" title=\"Paint\" target=\"_blank\" rel=\"noopener noreferrer\">shop</a></p>\n"
        );
        assert_eq!(
            to_html("[task](/tasks/3) and <ben@example.com>"),
            "<p><a href=\"/tasks/3\">task</a> and <a href=\"mailto:ben@example.com\">ben@example.com</a></p>\n"
        );
        for unsafe_link in [
            "[x](javascript:alert(1))",
            "[x](JavaScript:alert(1))",
            "[x](java&#9;script:alert(1))",
            "[x]( &#1;javascript:alert(1))",
            "[x](data:text/html,hi)",
            "[x](vbscript:hi)",
        ] {
            assert_eq!(to_html(unsafe_link), "<p>x</p>\n", "{unsafe_link}");
        }
    }

    #[test]
    fn images_only_from_the_web() {
        assert_eq!(
            to_html("![wall](https://example.com/wall.png)"),
            "<p><img src=\"https://example.com/wall.png\" alt=\"wall\" /></p>\n"
        );
        assert_eq!(to_html("![wall](javascript:x)"), "<p>wall</p>\n");
        assert_eq!(to_html("![wall](/api/v1/me)"), "<p>wall</p>\n");
    }

    #[test]
    fn addresses_written_out_are_linked() {
        let link = |url: &str, text: &str| {
            format!("<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer\">{text}</a>")
        };
        assert_eq!(
            to_html("See https://example.com/a_b. Or (www.example.org), then http://x.io/f(1))."),
            format!(
                "<p>See {}. Or ({}), then {}).</p>\n",
                link("https://example.com/a_b", "https://example.com/a_b"),
                link("https://www.example.org", "www.example.org"),
                link("http://x.io/f(1)", "http://x.io/f(1)"),
            )
        );
        // not inside a word, a link or code, and not a bare prefix
        assert_eq!(
            to_html(
                "xhttps://a.b [https://a.b](https://c.d) `https://a.b` https://\n\n    https://a.b"
            ),
            format!(
                "<p>xhttps://a.b {} <code>https://a.b</code> https://</p>\n<pre><code>https://a.b</code></pre>\n",
                link("https://c.d", "https://a.b"),
            )
        );
    }
}
