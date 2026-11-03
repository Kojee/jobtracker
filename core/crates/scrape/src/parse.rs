//! HTML parsing through scraper's tree sink with declarative shadow roots turned off.
//!
//! html5ever 0.29 asks the sink before treating `<template shadowrootmode="open">` as a shadow root, and when
//! the sink cannot attach one it inserts no template element at all, so the template's contents land in the
//! host element as visible content. BeautifulSoup/lxml (the Python reference) kept a plain `<template>` that
//! `html_to_text` dropped; refusing declarative shadow roots gives the same tree here.

use std::borrow::Cow;

use html5ever::interface::{ElementFlags, NextParserState, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{Attribute, QualName};
use scraper::{Html, HtmlTreeSink};

struct NoShadowSink(HtmlTreeSink);

impl TreeSink for NoShadowSink {
    type Handle = <HtmlTreeSink as TreeSink>::Handle;
    type Output = Html;
    type ElemName<'a> = <HtmlTreeSink as TreeSink>::ElemName<'a>;

    fn finish(self) -> Html {
        self.0.finish()
    }
    fn parse_error(&self, msg: Cow<'static, str>) {
        self.0.parse_error(msg)
    }
    fn get_document(&self) -> Self::Handle {
        self.0.get_document()
    }
    fn elem_name<'a>(&'a self, target: &'a Self::Handle) -> Self::ElemName<'a> {
        self.0.elem_name(target)
    }
    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> Self::Handle {
        self.0.create_element(name, attrs, flags)
    }
    fn create_comment(&self, text: StrTendril) -> Self::Handle {
        self.0.create_comment(text)
    }
    fn create_pi(&self, target: StrTendril, data: StrTendril) -> Self::Handle {
        self.0.create_pi(target, data)
    }
    fn append(&self, parent: &Self::Handle, child: NodeOrText<Self::Handle>) {
        self.0.append(parent, child)
    }
    fn append_based_on_parent_node(
        &self,
        element: &Self::Handle,
        prev_element: &Self::Handle,
        child: NodeOrText<Self::Handle>,
    ) {
        self.0.append_based_on_parent_node(element, prev_element, child)
    }
    fn append_doctype_to_document(&self, name: StrTendril, public_id: StrTendril, system_id: StrTendril) {
        self.0.append_doctype_to_document(name, public_id, system_id)
    }
    fn mark_script_already_started(&self, node: &Self::Handle) {
        self.0.mark_script_already_started(node)
    }
    fn pop(&self, node: &Self::Handle) {
        self.0.pop(node)
    }
    fn get_template_contents(&self, target: &Self::Handle) -> Self::Handle {
        self.0.get_template_contents(target)
    }
    fn same_node(&self, x: &Self::Handle, y: &Self::Handle) -> bool {
        self.0.same_node(x, y)
    }
    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.0.set_quirks_mode(mode)
    }
    fn append_before_sibling(&self, sibling: &Self::Handle, new_node: NodeOrText<Self::Handle>) {
        self.0.append_before_sibling(sibling, new_node)
    }
    fn add_attrs_if_missing(&self, target: &Self::Handle, attrs: Vec<Attribute>) {
        self.0.add_attrs_if_missing(target, attrs)
    }
    fn associate_with_form(
        &self,
        target: &Self::Handle,
        form: &Self::Handle,
        nodes: (&Self::Handle, Option<&Self::Handle>),
    ) {
        self.0.associate_with_form(target, form, nodes)
    }
    fn remove_from_parent(&self, target: &Self::Handle) {
        self.0.remove_from_parent(target)
    }
    fn reparent_children(&self, node: &Self::Handle, new_parent: &Self::Handle) {
        self.0.reparent_children(node, new_parent)
    }
    fn is_mathml_annotation_xml_integration_point(&self, handle: &Self::Handle) -> bool {
        self.0.is_mathml_annotation_xml_integration_point(handle)
    }
    fn set_current_line(&self, line_number: u64) {
        self.0.set_current_line(line_number)
    }
    fn complete_script(&self, node: &Self::Handle) -> NextParserState {
        self.0.complete_script(node)
    }
    fn allow_declarative_shadow_roots(&self, _intended_parent: &Self::Handle) -> bool {
        false
    }
}

/// `Html::parse_document` without declarative shadow roots.
pub(crate) fn parse_document(html: &str) -> Html {
    let sink = NoShadowSink(HtmlTreeSink::new(Html::new_document()));
    html5ever::driver::parse_document(sink, Default::default()).one(html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_root_template_stays_a_template() {
        let doc = parse_document(
            r#"<body><x-host><template shadowrootmode="open"><p>inside</p></template></x-host><p>out</p></body>"#,
        );
        let template = doc
            .tree
            .root()
            .descendants()
            .find(|n| n.value().as_element().is_some_and(|e| e.name() == "template"));
        assert!(template.is_some());
    }
}
