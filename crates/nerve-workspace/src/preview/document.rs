//! The draft as a browser parses it, without navigation, serialized as `parse5`
//! serializes it.

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

const HTML: &str = "http://www.w3.org/1999/xhtml";
const VOID: [&str; 18] = [
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input",
    "keygen", "link", "meta", "param", "source", "track", "wbr",
];
const UNESCAPED: [&str; 8] = [
    "style",
    "script",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
    "noscript",
];
const NAVIGATION: [&str; 4] = ["href", "target", "download", "ping"];

/// Tells the client about blocked resources and keeps links from navigating.
const BOOTSTRAP: &str = r#"(() => {
  addEventListener('securitypolicyviolation', (event) => {
    const category = ({'script-src':'script','script-src-elem':'script','style-src':'style','style-src-elem':'style','img-src':'image','font-src':'font'})[event.effectiveDirective];
    if (category && /^https?:\/\//.test(event.blockedURI)) parent.postMessage({type:'nerve:html-preview-resource', category, url:event.blockedURI}, '*');
  });
  addEventListener('click', (event) => { if (event.composedPath().some(node => node?.localName === 'a' || node?.localName === 'area')) event.preventDefault(); }, true);
})();"#;

fn escape(out: &mut String, text: &str, attribute: bool) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            other => out.push(other),
        }
    }
}

/// Whether the preview drops the element.
fn removed(node: &Handle) -> bool {
    let NodeData::Element { name, attrs, .. } = &node.data else {
        return false;
    };
    match &*name.local {
        "base" => true,
        "meta" => attrs.borrow().iter().any(|attr| {
            &*attr.name.local == "http-equiv"
                && nerve_compat::text::trim(&attr.value.to_lowercase()) == "refresh"
        }),
        _ => false,
    }
}

enum Step {
    Node(Handle, Option<String>),
    Close(String),
}

/// The document with `<base>` and the bootstrap script first in its head.
pub fn prepare_document(text: &str, base: &str) -> String {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(text);
    let mut out = String::new();
    let mut injected = false;
    // A stack of work, as drafts may nest deeper than a thread's stack allows.
    let mut steps: Vec<Step> = Vec::new();
    let push = |steps: &mut Vec<Step>, node: &Handle, raw: Option<String>| {
        for child in node.children.borrow().iter().rev() {
            steps.push(Step::Node(child.clone(), raw.clone()));
        }
    };
    push(&mut steps, &dom.document, None);
    while let Some(step) = steps.pop() {
        let (node, parent) = match step {
            Step::Close(tag) => {
                out.push_str("</");
                out.push_str(&tag);
                out.push('>');
                continue;
            }
            Step::Node(node, parent) => (node, parent),
        };
        match &node.data {
            NodeData::Doctype { name, .. } => {
                out.push_str("<!DOCTYPE ");
                out.push_str(name);
                out.push('>');
            }
            NodeData::Comment { contents } => {
                out.push_str("<!--");
                out.push_str(contents);
                out.push_str("-->");
            }
            NodeData::Text { contents } => {
                let raw = parent
                    .as_deref()
                    .is_some_and(|parent| UNESCAPED.contains(&parent));
                match raw {
                    true => out.push_str(&contents.borrow()),
                    false => escape(&mut out, &contents.borrow(), false),
                }
            }
            NodeData::Element {
                name,
                attrs,
                template_contents,
                ..
            } => {
                if removed(&node) {
                    continue;
                }
                let tag = name.local.to_string();
                let html = &*name.ns == HTML;
                out.push('<');
                out.push_str(&tag);
                let link = matches!(tag.as_str(), "a" | "area");
                for attr in attrs.borrow().iter() {
                    let local = &*attr.name.local;
                    if link && NAVIGATION.contains(&local) {
                        continue;
                    }
                    out.push(' ');
                    match &*attr.name.ns {
                        "" => {}
                        "http://www.w3.org/XML/1998/namespace" => out.push_str("xml:"),
                        "http://www.w3.org/2000/xmlns/" if local != "xmlns" => {
                            out.push_str("xmlns:");
                        }
                        "http://www.w3.org/2000/xmlns/" => {}
                        "http://www.w3.org/1999/xlink" => out.push_str("xlink:"),
                        _ => {
                            if let Some(prefix) = &attr.name.prefix {
                                out.push_str(prefix);
                                out.push(':');
                            }
                        }
                    }
                    out.push_str(local);
                    out.push_str("=\"");
                    escape(&mut out, &attr.value, true);
                    out.push('"');
                }
                out.push('>');
                if !injected && html && tag == "head" {
                    injected = true;
                    out.push_str("<base href=\"");
                    escape(&mut out, base, true);
                    out.push_str("\"><script>");
                    out.push_str(BOOTSTRAP);
                    out.push_str("</script>");
                }
                if html && VOID.contains(&tag.as_str()) {
                    continue;
                }
                steps.push(Step::Close(tag.clone()));
                let raw = html.then_some(tag);
                match template_contents.borrow().as_ref() {
                    Some(content) => push(&mut steps, content, raw),
                    None => push(&mut steps, &node, raw),
                }
            }
            NodeData::Document | NodeData::ProcessingInstruction { .. } => {}
        }
    }
    out
}
