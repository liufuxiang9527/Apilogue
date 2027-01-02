//! Standard XML parsing / validation built on `roxmltree`.
//!
//! Supports XML declarations, namespace prefix resolution, attributes, text /
//! CDATA nodes, comments / processing instructions and internal DTD entity
//! declarations (with entity-loop protection from `roxmltree`). External
//! entities are not resolved.

use crate::format::FormatError;
use roxmltree::{Document, Node, ParsingOptions};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlAttribute {
    pub name: String,
    pub namespace: Option<String>,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlElement {
    /// Local element name (namespace prefix stripped after resolution).
    pub name: String,
    pub namespace: Option<String>,
    pub attributes: Vec<XmlAttribute>,
    /// Concatenated direct text children (including CDATA / expanded entities).
    pub text: String,
    pub children: Vec<XmlElement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlDocument {
    pub root: XmlElement,
}

fn format_error(row: u32, col: u32, message: impl Into<String>) -> FormatError {
    FormatError {
        kind: "XML",
        message: format!("标准 XML 解析失败：{}", message.into()),
        line: (row.max(1)) as usize,
        column: (col.max(1)) as usize,
    }
}

fn map_parse_error(error: roxmltree::Error) -> FormatError {
    let pos = error.pos();
    let message = match &error {
        roxmltree::Error::UnknownNamespace(name, _) => {
            format!("未绑定的命名空间前缀 `{name}`")
        }
        roxmltree::Error::UnknownEntityReference(name, _) => {
            format!("未定义的实体引用 `&{name};`")
        }
        roxmltree::Error::EntityReferenceLoop(_) => "实体引用存在循环".to_string(),
        roxmltree::Error::MalformedEntityReference(_) => "实体引用格式无效".to_string(),
        roxmltree::Error::UnexpectedEntityCloseTag(_) => {
            "实体展开产生了意外的闭合标签".to_string()
        }
        roxmltree::Error::DuplicatedAttribute(name, _) => format!("属性 `{name}` 重复"),
        roxmltree::Error::DuplicatedNamespace(name, _) if name.is_empty() => {
            "默认命名空间重复声明".to_string()
        }
        roxmltree::Error::DuplicatedNamespace(name, _) => {
            format!("命名空间前缀 `{name}` 重复声明")
        }
        roxmltree::Error::UnexpectedCloseTag(expected, actual, _) => {
            format!("期望闭合标签 `</{expected}>`，实际为 `</{actual}>`")
        }
        roxmltree::Error::NoRootNode => "缺少根元素".to_string(),
        roxmltree::Error::UnclosedRootNode => "根元素未闭合".to_string(),
        roxmltree::Error::InvalidElementNamePrefix(_) => {
            "元素不可以使用 `xmlns` 作为命名空间前缀".to_string()
        }
        roxmltree::Error::InvalidXmlPrefixUri(_) => {
            "`xml` 命名空间前缀绑定到了错误的 URI".to_string()
        }
        roxmltree::Error::UnexpectedXmlUri(_) => "`xml` 命名空间 URI 只能绑定到 `xml` 前缀".to_string(),
        roxmltree::Error::UnexpectedXmlnsUri(_) => {
            "`xmlns` 命名空间 URI 不能显式绑定".to_string()
        }
        roxmltree::Error::InvalidAttributeValue(_) => "属性值无效".to_string(),
        roxmltree::Error::InvalidComment(_) => "XML 注释格式无效".to_string(),
        roxmltree::Error::UnexpectedDeclaration(_) => "XML 声明位置无效".to_string(),
        roxmltree::Error::EntityResolver(_, detail) => {
            format!("未解析外部实体：{detail}")
        }
        roxmltree::Error::NonXmlChar(ch, _) => {
            format!("包含 XML 不允许的字符 U+{:04X}", *ch as u32)
        }
        other => format!("{other}"),
    };
    format_error(pos.row, pos.col, message)
}

fn element_from_node(node: Node<'_, '_>) -> XmlElement {
    let tag = node.tag_name();
    let attributes = node
        .attributes()
        .map(|attr| XmlAttribute {
            name: attr.name().to_string(),
            namespace: attr.namespace().map(str::to_string),
            value: attr.value().to_string(),
        })
        .collect();
    let mut text = String::new();
    let mut children = Vec::new();
    for child in node.children() {
        if child.is_text() {
            if let Some(value) = child.text() {
                text.push_str(value);
            }
        } else if child.is_element() {
            children.push(element_from_node(child));
        }
    }
    XmlElement {
        name: tag.name().to_string(),
        namespace: tag.namespace().map(str::to_string),
        attributes,
        text,
        children,
    }
}

/// Parse an XML document with standard namespace resolution and internal DTD
/// entity expansion. Returns a positioned [`FormatError`] on invalid XML.
pub fn parse_xml_document(text: &str) -> Result<XmlDocument, FormatError> {
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options).map_err(map_parse_error)?;
    Ok(XmlDocument {
        root: element_from_node(document.root_element()),
    })
}

/// Validate that `text` is well-formed standard XML (namespaces, attributes,
/// entity references and internal DTD rules).
pub fn validate_xml_document(text: &str) -> Result<(), FormatError> {
    parse_xml_document(text).map(|_| ())
}
