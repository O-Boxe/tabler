use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct PdfComponent {
    #[serde(rename = "type")]
    pub component_type: PdfComponentType,
    #[serde(default = "empty_object")]
    pub props: Value,
    #[serde(default)]
    pub children: Vec<PdfComponent>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PdfComponentType {
    Page,
    Box,
    Text,
}

fn empty_object() -> Value { Value::Object(Default::default()) }

#[derive(Debug, Deserialize)]
pub struct PdfDocumentRequest {
    pub document: PdfComponent,
    #[serde(default)]
    pub css: Option<String>,
}
