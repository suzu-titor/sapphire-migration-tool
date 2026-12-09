use crate::storage;
use serde::Deserialize;
use std::io::{self, BufReader, Read, Write};
use std::path::Path;

const MAX_BOOKMARK_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Deserialize)]
struct Bookmarks {
    roots: Roots,
}

#[derive(Deserialize)]
struct Roots {
    bookmark_bar: Option<Node>,
    other: Option<Node>,
    synced: Option<Node>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Node {
    Folder {
        #[serde(default)]
        name: String,
        #[serde(default)]
        children: Vec<Node>,
    },
    Url {
        #[serde(default)]
        name: String,
        url: String,
    },
    #[serde(other)]
    Unsupported,
}

/// Converts a Chromium-family Bookmarks file to HTML for manual browser import.
pub fn export_bookmarks(source: &Path, output: &Path) -> io::Result<usize> {
    let input = storage::open_regular(source)?;
    let metadata = input.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_BOOKMARK_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a regular Bookmarks file under 32 MiB.",
        ));
    }
    let mut json = Vec::new();
    BufReader::new(input)
        .take(MAX_BOOKMARK_BYTES + 1)
        .read_to_end(&mut json)?;
    if json.len() as u64 > MAX_BOOKMARK_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The Bookmarks file exceeded 32 MiB.",
        ));
    }
    let json = json.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&json);
    let bookmarks: Bookmarks = serde_json::from_slice(json)?;
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut html = tempfile::NamedTempFile::new_in(parent)?;
    writeln!(html, "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>")?;
    let mut exported = 0;
    for node in [
        bookmarks.roots.bookmark_bar,
        bookmarks.roots.other,
        bookmarks.roots.synced,
    ]
    .iter()
    .flatten()
    {
        exported += write_node(&mut html, node)?;
    }
    writeln!(html, "</DL><p>")?;
    html.as_file().sync_all()?;
    html.persist_noclobber(output)
        .map_err(|error| error.error)?;
    Ok(exported)
}

fn write_node(out: &mut impl Write, node: &Node) -> io::Result<usize> {
    match node {
        Node::Folder { name, children } => {
            writeln!(out, "<DT><H3>{}</H3>\n<DL><p>", escape(name))?;
            let mut exported = 0;
            for child in children {
                exported += write_node(out, child)?;
            }
            writeln!(out, "</DL><p>")?;
            Ok(exported)
        }
        Node::Url { name, url } if valid_web_url(url) => {
            writeln!(out, "<DT><A HREF=\"{}\">{}</A>", escape(url), escape(name))?;
            Ok(1)
        }
        Node::Url { .. } | Node::Unsupported => Ok(0),
    }
}

fn valid_web_url(value: &str) -> bool {
    value.split_once("://").is_some_and(|(scheme, rest)| {
        (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
            && !rest.is_empty()
            && !value
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
    })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_web_bookmarks_and_preserves_existing_output() -> io::Result<()> {
        let fixture = tempfile::tempdir()?;
        let source = fixture.path().join("Bookmarks");
        let output = fixture.path().join("bookmarks.html");
        std::fs::write(&source, br#"{"roots":{"bookmark_bar":{"type":"folder","name":"A & B","children":[{"type":"url","name":"one < two","url":"https://example.com?a=1&b=2"},{"type":"url","name":"local","url":"file:///home/me/private"}]}}}"#)?;
        assert_eq!(export_bookmarks(&source, &output)?, 1);
        let html = std::fs::read_to_string(&output)?;
        assert!(html.contains("one &lt; two") && html.contains("a=1&amp;b=2"));
        assert!(!html.contains("file:"));
        assert_eq!(
            export_bookmarks(&source, &output).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read_to_string(output)?, html);

        let bom_source = fixture.path().join("BookmarksBom");
        let bom_output = fixture.path().join("bookmarks-bom.html");
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice(
            br#"{"roots":{"bookmark_bar":{"type":"folder","name":"Empty"},"other":{"type":"folder","children":[{"type":"url","name":"Safe","url":"https://example.org"},{"type":"url","name":"Script","url":"javascript:alert(1)"}]}}}"#,
        );
        std::fs::write(&bom_source, with_bom)?;
        assert_eq!(export_bookmarks(&bom_source, &bom_output)?, 1);
        let bom_html = std::fs::read_to_string(&bom_output)?;
        assert!(bom_html.contains("https://example.org"));
        assert!(!bom_html.contains("javascript:"));
        Ok(())
    }
}
