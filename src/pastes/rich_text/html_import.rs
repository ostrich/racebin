use htmd::{
    element_handler::{Context, Element, Handlers},
    options::{BulletListMarker, Options},
    HtmlToMarkdown,
};
use html5ever::{local_name, ns, parse_fragment, tendril::TendrilSink, QualName};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::collections::{HashMap, HashSet};

const MAX_DOCUMENT_BYTES: usize = 2 * 1024 * 1024;
const MAX_HTML_DEPTH: usize = 64;
const MAX_HTML_NODES: usize = 100_000;

pub fn html_to_markdown(input: &str) -> Result<String, String> {
    if input.len() > MAX_DOCUMENT_BYTES {
        return Err("Rich-text HTML exceeds 2 MiB".into());
    }
    // Reject pathological trees before sanitization and recursive conversion.
    // RcDom's destructor is iterative, including when this check rejects a tree.
    let original = parse_html(input);
    validate_html_tree(&original.document)?;
    drop(original);
    let tags = [
        "p",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "div",
        "table",
        "thead",
        "tbody",
        "tr",
        "td",
        "th",
        "input",
        "strike",
        "strong",
        "b",
        "em",
        "i",
        "s",
        "del",
        "code",
        "pre",
        "blockquote",
        "ul",
        "ol",
        "li",
        "hr",
        "br",
        "a",
    ]
    .into_iter()
    .collect::<HashSet<_>>();
    let attributes = HashMap::from([
        ("input", HashSet::from(["type", "checked"])),
        ("a", HashSet::from(["href", "title"])),
        ("ol", HashSet::from(["start"])),
        ("code", HashSet::from(["class"])),
    ]);
    let cleaned = ammonia::Builder::new()
        .tags(tags)
        .tag_attributes(attributes)
        .clean_content_tags(HashSet::from([
            "script", "style", "iframe", "object", "embed",
        ]))
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .url_relative(ammonia::UrlRelative::PassThrough)
        .link_rel(Some("noopener noreferrer nofollow"))
        .attribute_filter(|element, attribute, value| match (element, attribute) {
            ("input", "type") if value.eq_ignore_ascii_case("checkbox") => Some("checkbox".into()),
            ("input", "checked") => Some(value.into()),
            ("code", "class") => normalize_language_class(value),
            ("ol", "start") if value.parse::<u32>().is_ok_and(|n| n <= 999_999_999) => {
                Some(value.into())
            }
            (_, "href" | "title") => Some(value.into()),
            _ => None,
        })
        .clean(input)
        .to_string();
    let dom = parse_html(&cleaned);
    validate_html_tree(&dom.document)?;
    drop(dom);
    HtmlToMarkdown::builder()
        .options(Options {
            bullet_list_marker: BulletListMarker::Dash,
            ul_bullet_spacing: 1,
            ol_number_spacing: 1,
            pad_table_cells: false,
            bare_pre_as_code_block: true,
            ..Options::default()
        })
        .add_handler(
            vec!["s", "strike", "del"],
            |handlers: &dyn Handlers, el: &Element| {
                let text = handlers.walk_children_content(el.node, Context::INLINE);
                Some(format!("~~{text}~~").into())
            },
        )
        .add_handler(vec!["input"], |_: &dyn Handlers, el: &Element| {
            let attrs = el.node.attrs();
            if attrs.get("type") != Some("checkbox") {
                return None;
            }
            Some(
                if attrs.get("checked").is_some() {
                    "[x] "
                } else {
                    "[ ] "
                }
                .into(),
            )
        })
        .add_handler(vec!["br"], |handlers: &dyn Handlers, el: &Element| {
            let mut parent = el.node.parent();
            while let Some(node) = parent {
                if matches!(node.tag_name(), Some("th" | "td")) {
                    return Some("<br>".into());
                }
                parent = node.parent();
            }
            handlers.fallback(el)
        })
        .add_handler(vec!["ol"], |handlers: &dyn Handlers, el: &Element| {
            // htmd clamps ordered lists to one; GFM takes its start from the first marker.
            let mut result = handlers.fallback(el)?;
            if el.node.attrs().get("start") == Some("0") {
                result.content = result.content.replacen("1. ", "0. ", 1);
            }
            Some(result)
        })
        .build()
        .convert(cleaned.as_str())
        .map_err(|e| e.to_string())
}

fn parse_html(input: &str) -> RcDom {
    parse_fragment(
        RcDom::default(),
        Default::default(),
        QualName::new(None, ns!(html), local_name!("div")),
        Vec::new(),
        false,
    )
    .one(input)
}

fn validate_html_tree(root: &Handle) -> Result<(), String> {
    let mut pending = vec![(root.clone(), 0)];
    let mut nodes = 0;
    while let Some((node, depth)) = pending.pop() {
        nodes += 1;
        if depth > MAX_HTML_DEPTH {
            return Err("Rich-text HTML is nested too deeply".into());
        }
        if nodes > MAX_HTML_NODES {
            return Err("Rich-text HTML contains too many nodes".into());
        }
        if let NodeData::Element {
            template_contents, ..
        } = &node.data
        {
            if let Some(contents) = template_contents.borrow().as_ref() {
                pending.push((contents.clone(), depth + 1));
            }
        }
        pending.extend(
            node.children
                .borrow()
                .iter()
                .map(|child| (child.clone(), depth + 1)),
        );
    }
    Ok(())
}

fn normalize_language_class(value: &str) -> Option<std::borrow::Cow<'_, str>> {
    let language = value.strip_prefix("language-")?;
    (!language.is_empty()
        && language.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '+')
        }))
    .then(|| std::borrow::Cow::Owned(format!("language-{language}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_rejects_deep_markup_before_recursive_conversion() {
        for tag in ["strong", "div", "blockquote", "template"] {
            let source = format!(
                "{}text{}",
                format!("<{tag}>").repeat(256),
                format!("</{tag}>").repeat(256)
            );
            assert!(
                html_to_markdown(&source)
                    .unwrap_err()
                    .contains("nested too deeply"),
                "{tag}"
            );
        }
    }

    #[test]
    fn import_rejects_excessive_nodes() {
        let source = "<br>".repeat(MAX_HTML_NODES + 1);
        assert!(html_to_markdown(&source)
            .unwrap_err()
            .contains("too many nodes"));
    }

    #[test]
    fn repeated_inline_marks_are_normalized() {
        let source = html_to_markdown("<p><strong><b>bold</b></strong></p>").unwrap();
        assert!(super::super::render_markdown(&source)
            .unwrap()
            .html
            .contains("<strong>bold</strong>"));
    }
    use super::super::render_markdown;
    proptest::proptest! {
        #[test]
        fn arbitrary_import_never_bypasses_markdown_validation(input in ".{0,4096}") {
            if let Ok(md)=html_to_markdown(&input) {
                if let Ok(output)=render_markdown(&md) {
                    proptest::prop_assert!(!output.html.contains("<script"));
                }
            }
        }
    }
    #[test]
    fn import_shared_examples() {
        let examples: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../web/e2e/rich-text-fixtures.json")).unwrap();
        for case in examples {
            let source = html_to_markdown(case["html"].as_str().unwrap()).unwrap();
            let html = render_markdown(&source).unwrap().html;
            assert!(
                html.contains(case["expected"].as_str().unwrap()),
                "{source} -> {html}"
            );
        }
    }
    #[test]
    fn html_import_produces_portable_markdown() {
        let html = "<h1>Episode title</h1><p><strong>INT. LAB - NIGHT</strong></p><p style=\"text-align:center\"><em>Quietly</em><br>We should go.</p><ol start=\"0\"><li><p>First beat</p></li></ol>";
        let document = html_to_markdown(html).unwrap();
        let output = document;
        assert!(output.contains("# Episode title"), "{output}");
        assert!(output.contains("**INT. LAB - NIGHT**"));
        assert!(!output.contains("align"));
        assert!(output.contains("0. First beat"));
        assert!(crate::pastes::render_markdown(&output).is_ok());
    }

    #[test]
    fn html_import_excludes_foreign_namespace_mutation_xss() {
        // Namespace-switching cases from Ammonia's RUSTSEC-2026-0533 fix.
        // Racebin must never opt these foreign/raw-text elements into its
        // allowlist, even when sanitizer dependencies change.
        for input in [
            "<svg><foreignObject><math><iframe><!--</iframe><img src onerror=alert(1)>",
            "<math><mi><svg><iframe><!--</iframe><img src onerror=alert(1)>",
        ] {
            let document = html_to_markdown(input).unwrap();
            let output = render_markdown(&document).unwrap().html;
            for forbidden in ["<svg", "<math", "<iframe", "<img", "onerror="] {
                assert!(
                    !output.contains(forbidden),
                    "unexpected {forbidden}: {output}"
                );
            }
        }
    }

    #[test]
    fn html_import_removes_active_content_and_normalizes_links() {
        let document = html_to_markdown(
            "<script>alert(1)</script><p onclick=\"bad()\"><a href=\"javascript:alert(2)\">bad</a><a href=\"/help\" target=\"popup\" class=\"foreign\">good</a></p>",
        )
        .unwrap();
        let output = render_markdown(&document).unwrap().html;
        assert!(!output.contains("script"));
        assert!(!output.contains("onclick"));
        assert!(!output.contains("javascript:"));
        assert!(!output.contains("foreign"));
        assert!(output.contains("href=\"/help\""));
        assert!(output.contains("noopener noreferrer nofollow"));
    }
}
