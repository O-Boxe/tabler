use serde_json::Value;

use crate::{error::AppError, pdf::dto::{PdfComponent, PdfComponentType}};

#[derive(Clone, Default)]
pub struct PdfService;

impl PdfService {
    pub fn new() -> Self { Self }

    pub fn render_html(&self, document: &PdfComponent, global_css: Option<&str>) -> Result<String, AppError> {
        if document.component_type != PdfComponentType::Page {
            return Err(AppError::Validation("the PDF document root must be a page component".into()));
        }
        let mut body = String::new();
        self.render_component(document, None, &mut body)?;
        let page_format = match string(&document.props, "format", "A4").as_str() {
            "A5" => "A5",
            "Letter" => "Letter",
            _ => "A4",
        };
        let orientation = if string(&document.props, "orientation", "portrait") == "landscape" { "landscape" } else { "portrait" };
        let page_margin = page_margin_css(&document.props);
        let global_css = global_css.unwrap_or_default();
        let html = format!(r#"<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
* {{ box-sizing: border-box; }}
html, body {{ margin: 0; padding: 0; width: 100%; }}
body {{ background: #fff; color: #111827; font-family: Arial, Helvetica, sans-serif; font-size: 14px; font-weight: 400; font-style: normal; font-kerning: normal; font-synthesis: none; }}
.pdf-page {{ position: relative; display: flex; flex-direction: column; width: 100%; min-height: {page_content_height}; margin: 0 auto; box-sizing: border-box; background: #fff; }}
.pdf-box {{ display: flex; box-sizing: border-box; min-width: 0; min-height: 0; }}
.pdf-text {{ margin: 0; font-family: Arial, Helvetica, sans-serif; font-weight: 400; font-style: normal; font-synthesis: none; font-kerning: normal; font-size: 14px; line-height: 1.2; letter-spacing: 0px; white-space: pre-wrap; overflow-wrap: anywhere; }}
@page {{ size: {page_format} {orientation}; margin: {page_margin}; }}
{global_css}
@media screen {{ body {{ padding: 24px 0; background: #e5e7eb; }} .pdf-page {{ width: {screen_width}; min-height: {screen_height}; box-shadow: 0 8px 24px rgb(0 0 0 / .12); }} }}
@media print {{ .pdf-page {{ width: 100%; margin: 0; }} }}
</style>
</head>
<body>{}</body>
</html>"#, body, page_margin = page_margin, global_css = global_css, page_format = page_format, orientation = orientation, page_content_height = page_content_height_css(&document.props), screen_width = page_dimensions(&document.props).0, screen_height = page_dimensions(&document.props).1);
        Ok(html)
    }

    fn render_component(&self, component: &PdfComponent, parent_direction: Option<&str>, output: &mut String) -> Result<(), AppError> {
        match component.component_type {
            PdfComponentType::Page => self.render_page(component, output)?,
            PdfComponentType::Box => self.render_box(component, parent_direction, output)?,
            PdfComponentType::Text => {
                if !component.children.is_empty() {
                    return Err(AppError::Validation("text components cannot contain children".into()));
                }
                self.render_text(component, output);
            },
        }
        Ok(())
    }

    fn render_page(&self, component: &PdfComponent, output: &mut String) -> Result<(), AppError> {
        let p = &component.props;
        let format = string(p, "format", "A4");
        let orientation = string(p, "orientation", "portrait");
        let (mut width, mut height) = match format.as_str() {
            "A5" => ("148mm", "210mm"),
            "Letter" => ("8.5in", "11in"),
            _ => ("210mm", "297mm"),
        };
        if orientation == "landscape" { std::mem::swap(&mut width, &mut height); }
        let mut styles = Vec::new();
        styles.extend(box_model_styles(p, true));
        output.push_str(&format!("<section class='pdf-page' style='{}'>", styles.join(";")));
        for child in &component.children { self.render_component(child, Some("column"), output)?; }
        output.push_str("</section>");
        Ok(())
    }

    fn render_box(&self, component: &PdfComponent, parent_direction: Option<&str>, output: &mut String) -> Result<(), AppError> {
        let p = &component.props;
        let direction = string(p, "direction", "column");
        let mut styles = vec![format!("flex-direction:{}", if direction == "row" { "row" } else { "column" }), "display:flex".into()];
        styles.extend(dimension_styles(p, "width", "height", parent_direction));
        styles.extend(box_model_styles(p, false));
        styles.push(format!("align-items:{}", safe_choice(p, "alignItems", "stretch", &["stretch", "flex-start", "flex-end", "center", "baseline"])));
        styles.push(format!("justify-content:{}", safe_choice(p, "justifyContent", "flex-start", &["flex-start", "flex-end", "center", "space-between", "space-around", "space-evenly"])));
        styles.push(format!("gap:{}px", number(p, "gap", 8.0)));
        output.push_str(&format!("<div class='pdf-box' style='{}'>", styles.join(";")));
        for child in &component.children { self.render_component(child, Some(&direction), output)?; }
        output.push_str("</div>");
        Ok(())
    }

    fn render_text(&self, component: &PdfComponent, output: &mut String) {
        let p = &component.props;
        let segments = p.get("textSegments").and_then(Value::as_array);
        let base_font_size = segments
            .into_iter()
            .flatten()
            .filter_map(|segment| segment.get("style")?.get("fontSize")?.as_f64())
            .filter(|size| size.is_finite() && *size > 0.0)
            .fold(14.0_f64, f64::max);

        let mut styles = vec![
            "font-family:Arial, Helvetica, sans-serif".into(),
            format!("font-size:{}px", base_font_size),
            "font-weight:400".into(),
            "font-style:normal".into(),
            "font-synthesis:none".into(),
            "font-kerning:normal".into(),
            "letter-spacing:0px".into(),
            "white-space:pre-wrap".into(),
            "overflow-wrap:anywhere".into(),
            format!("text-align:{}", safe_choice(p, "textAlign", "left", &["left", "center", "right", "justify"])),
            format!("color:{}", safe_color(p, "color", "#111827")),
        ];
        styles.extend(box_model_styles(p, false));
        output.push_str(&format!("<div class='pdf-text' style='{}'>", styles.join(";")));

        let mut line_html = String::new();
        let mut line_height = 0.0_f64;
        if let Some(segments) = p.get("textSegments").and_then(Value::as_array) {
            for segment in segments {
                let segment_type = segment.get("type").and_then(Value::as_str);
                if !matches!(segment_type, Some("text" | "variable")) {
                    continue;
                }
                let content = segment.get("content").and_then(Value::as_str).unwrap_or_default();
                let style = segment.get("style").and_then(Value::as_object);
                let segment_line_height = style
                    .and_then(|style| effective_text_line_height(style, base_font_size))
                    .unwrap_or(base_font_size);
                let inline_styles = style.map(inline_text_styles).unwrap_or_default();
                let link = style
                    .and_then(|style| style.get("link"))
                    .and_then(Value::as_str)
                    .filter(|url| is_safe_link(url));

                // A logical line gets one shared line-height: the maximum
                // effective height of all segments on that line. This mirrors
                // the editor and avoids overlapping baselines in the PDF.
                let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
                let parts: Vec<&str> = normalized.split('\n').collect();
                for (index, part) in parts.iter().enumerate() {
                    line_height = line_height.max(segment_line_height);
                    if !part.is_empty() {
                        let escaped = escape_html(part);
                        let span = if inline_styles.is_empty() {
                            escaped
                        } else {
                            format!("<span style=\"{}\">{}</span>", inline_styles, escaped)
                        };
                        if let Some(url) = link {
                            line_html.push_str(&format!("<a href=\"{}\">{}</a>", escape_html_attribute(url), span));
                        } else {
                            line_html.push_str(&span);
                        }
                    }
                    if index + 1 < parts.len() {
                        append_pdf_text_line(output, &mut line_html, &mut line_height, base_font_size);
                    }
                }
            }
        } else {
            let content = string(p, "content", "Texte");
            let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
            let parts: Vec<&str> = normalized.split('\n').collect();
            for (index, part) in parts.iter().enumerate() {
                line_height = base_font_size;
                line_html.push_str(&escape_html(part));
                if index + 1 < parts.len() {
                    append_pdf_text_line(output, &mut line_html, &mut line_height, base_font_size);
                }
            }
        }
        append_pdf_text_line(output, &mut line_html, &mut line_height, base_font_size);
        output.push_str("</div>");
    }
}

fn effective_text_line_height(style: &serde_json::Map<String, Value>, default_line_height: f64) -> Option<f64> {
    style.get("lineHeight").and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1000.0)
        .or_else(|| style.get("fontSize").and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0 && *v <= 1000.0))
        .or(Some(default_line_height))
}

fn inline_text_styles(style: &serde_json::Map<String, Value>) -> String {
    let mut declarations = Vec::new();

    if let Some(value) = style.get("fontWeight").and_then(css_string) {
        let weight = if value == "bold" { "700".to_string() } else { value };
        if ["100", "200", "300", "400", "500", "600", "700", "800", "900", "normal", "bold"].contains(&weight.as_str()) {
            declarations.push(format!("font-weight:{weight}"));
        }
    }
    if let Some(value) = style.get("fontStyle").and_then(css_string) {
        if ["normal", "italic", "oblique"].contains(&value.as_str()) {
            declarations.push(format!("font-style:{value}"));
        }
    }
    if let Some(value) = style.get("textDecoration").and_then(css_string) {
        if ["none", "underline", "line-through", "overline", "underline line-through"].contains(&value.as_str()) {
            declarations.push(format!("text-decoration:{value}"));
        }
    }
    if let Some(value) = style.get("fontSize").and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0 && *v <= 1000.0) {
        declarations.push(format!("font-size:{value}px"));
    }
    if let Some(value) = style.get("fontFamily").and_then(css_font_family) {
        declarations.push(format!("font-family:{value}"));
    }
    for (key, property) in [("color", "color"), ("backgroundColor", "background-color")] {
        if let Some(value) = style.get(key).and_then(css_color) {
            declarations.push(format!("{property}:{value}"));
        }
    }
    declarations.join(";")
}

fn append_pdf_text_line(output: &mut String, line_html: &mut String, line_height: &mut f64, fallback: f64) {
    let height = if *line_height > 0.0 { *line_height } else { fallback };
    output.push_str(&format!("<div class='pdf-text-line' style='line-height:{height}px'>{}</div>", std::mem::take(line_html)));
    *line_height = 0.0;
}

fn css_string(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn css_font_family(value: &Value) -> Option<String> {
    let value = value.as_str()?;
    if value.len() <= 128 && value.chars().all(|c| c.is_ascii_alphanumeric() || " ,'-_".contains(c)) {
        Some(value.to_string())
    } else {
        None
    }
}

fn css_color(value: &Value) -> Option<String> {
    let value = value.as_str()?;
    if value.len() <= 64 && value.chars().all(|c| c.is_ascii_alphanumeric() || "#(),.% -".contains(c)) {
        Some(value.to_string())
    } else {
        None
    }
}

fn is_safe_link(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

fn escape_html_attribute(value: &str) -> String {
    escape_html(value).replace('\'', "&#39;")
}

fn string(p: &Value, key: &str, default: &str) -> String { p.get(key).and_then(Value::as_str).unwrap_or(default).to_string() }
fn number(p: &Value, key: &str, default: f64) -> f64 { p.get(key).and_then(Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0 && *v <= 100_000.0).unwrap_or(default) }
fn safe_choice(p: &Value, key: &str, default: &str, choices: &[&str]) -> String { let value = string(p, key, default); if choices.contains(&value.as_str()) { value } else { default.into() } }
fn safe_color(p: &Value, key: &str, default: &str) -> String { let value = string(p, key, default); if value.len() <= 64 && value.chars().all(|c| c.is_ascii_alphanumeric() || "#(),.% -".contains(c)) { value } else { default.into() } }
fn css_dimension(p: &Value, key: &str, zero: &str) -> String {
    let unit = string(p, &format!("{key}Unit"), "px");
    if unit == "max-content" { return "max-content".into(); }
    if unit == "fill" { return "auto".into(); }
    let value = number(p, key, 0.0);
    if value == 0.0 { zero.into() } else if unit == "%" { format!("{value}%") } else { format!("{value}px") }
}
fn dimension_styles(p: &Value, width_key: &str, height_key: &str, parent_direction: Option<&str>) -> Vec<String> {
    let width_fill = string(p, "widthUnit", "px") == "fill";
    let height_fill = string(p, "heightUnit", "px") == "fill";
    let main_fill = match parent_direction { Some("row") => width_fill, Some("column") => height_fill, _ => false };
    let cross_fill = match parent_direction { Some("row") => height_fill, Some("column") => width_fill, _ => false };
    let mut styles = vec![format!("width:{}", css_dimension(p, width_key, "auto")), format!("height:{}", css_dimension(p, height_key, "auto"))];
    for (key, css) in [("minWidth", "min-width"), ("maxWidth", "max-width"), ("minHeight", "min-height"), ("maxHeight", "max-height")] {
        if p.get(key).is_some() { let value = css_dimension(p, key, if key.starts_with("max") { "none" } else { "0px" }); styles.push(format!("{css}:{value}")); }
    }
    if main_fill { styles.push("flex-grow:1".into()); styles.push("flex-basis:0px".into()); }
    if cross_fill { styles.push("align-self:stretch".into()); }
    styles
}
fn box_model_styles(p: &Value, page: bool) -> Vec<String> {
    let mut styles = Vec::new();
    if !page {
        for (key, css) in [("paddingBlockStart", "padding-block-start"), ("paddingBlockEnd", "padding-block-end"), ("paddingInlineStart", "padding-inline-start"), ("paddingInlineEnd", "padding-inline-end")] {
            let value = p.get(key).and_then(Value::as_f64).unwrap_or_else(|| number(p, "padding", 0.0));
            styles.push(format!("{css}:{value}px"));
        }
    }
    styles.push(format!("background-color:{}", safe_color(p, "background", if page { "#ffffff" } else { "transparent" })));
    for (key, css) in [("borderBlockStartWidth", "border-block-start-width"), ("borderBlockEndWidth", "border-block-end-width"), ("borderInlineStartWidth", "border-inline-start-width"), ("borderInlineEndWidth", "border-inline-end-width")] {
        let value = p.get(key).and_then(Value::as_f64).unwrap_or_else(|| number(p, "borderWidth", 0.0));
        styles.push(format!("{css}:{value}px"));
    }
    styles.push(format!("border-style:{}", safe_choice(p, "borderStyle", "solid", &["none", "solid", "dashed", "dotted", "double"])));
    styles.push(format!("border-color:{}", safe_color(p, "borderColor", "#d1d5db")));
    for (key, css) in [("borderStartStartRadius", "border-start-start-radius"), ("borderStartEndRadius", "border-start-end-radius"), ("borderEndStartRadius", "border-end-start-radius"), ("borderEndEndRadius", "border-end-end-radius")] {
        let value = p.get(key).and_then(Value::as_f64).unwrap_or_else(|| number(p, "borderRadius", 0.0));
        styles.push(format!("{css}:{value}px"));
    }
    styles
}
fn escape_html(value: &str) -> String { value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// Escape text content and convert every newline convention to an HTML line break.
/// Some HTML-to-PDF engines do not consistently honor white-space: pre-wrap.
fn escape_html_with_line_breaks(value: &str) -> String {
    escape_html(value)
        .replace("\r\n", "<br>")
        .replace("\n", "<br>")
        .replace("\r", "<br>")
}
impl PdfService {
    pub async fn render_pdf(&self, html: String) -> Result<Vec<u8>, AppError> {
        tokio::task::spawn_blocking(move || {
            use std::io::Cursor;
            let converter = sghtmltopdf::Converter::from_args(std::iter::empty::<&str>())
                .map_err(|error| AppError::Validation(format!("PDF configuration error: {error}")))?;
            sghtmltopdf::with_render_stack(|| converter.render_to_vec(Cursor::new(html)))
                .map_err(|error| AppError::Validation(format!("PDF rendering failed: {error}")))
        }).await.map_err(|error| AppError::Validation(format!("PDF rendering task failed: {error}")))?
    }
}

fn page_dimensions(p: &Value) -> (String, String) {
    let (mut width, mut height) = match string(p, "format", "A4").as_str() {
        "A5" => ("148mm".to_string(), "210mm".to_string()),
        "Letter" => ("8.5in".to_string(), "11in".to_string()),
        _ => ("210mm".to_string(), "297mm".to_string()),
    };
    if string(p, "orientation", "portrait") == "landscape" {
        std::mem::swap(&mut width, &mut height);
    }
    (width, height)
}

fn page_content_height_css(p: &Value) -> String {
    let (_, height) = page_dimensions(p);
    let page_height_mm = match height.as_str() {
        "210mm" => 210.0,
        "11in" => 279.4,
        _ => 297.0,
    };
    let fallback = number(p, "padding", 40.0);
    let top = p.get("paddingBlockStart").and_then(Value::as_f64).unwrap_or(fallback);
    let bottom = p.get("paddingBlockEnd").and_then(Value::as_f64).unwrap_or(fallback);
    let px_to_mm = 25.4 / 96.0;
    format!("calc({page_height_mm}mm - {:.4}mm - {:.4}mm)", top * px_to_mm, bottom * px_to_mm)
}

fn page_margin_css(p: &Value) -> String {
    let fallback = number(p, "padding", 40.0);
    let top = p.get("paddingBlockStart").and_then(Value::as_f64).unwrap_or(fallback);
    let right = p.get("paddingInlineEnd").and_then(Value::as_f64).unwrap_or(fallback);
    let bottom = p.get("paddingBlockEnd").and_then(Value::as_f64).unwrap_or(fallback);
    let left = p.get("paddingInlineStart").and_then(Value::as_f64).unwrap_or(fallback);
    format!("{top}px {right}px {bottom}px {left}px")
}
