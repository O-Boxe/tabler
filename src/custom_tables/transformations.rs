use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldTransformationDefinition {
    pub name: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub arguments: Vec<TransformationArgumentDefinition>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformationArgumentDefinition {
    pub name: &'static str,
    pub label: &'static str,
    pub required: bool,
}
pub fn definitions_for(field_type: &str) -> Vec<FieldTransformationDefinition> {
    let mut result = Vec::new();
    if matches!(field_type, "date" | "date_time" | "created_at" | "updated_at") {
        result.push(FieldTransformationDefinition { name: "date-format", label: "Format de date", description: "Formate une date.", arguments: vec![TransformationArgumentDefinition { name: "format", label: "Format", required: true }] });
    }
    if field_type == "boolean" {
        result.push(FieldTransformationDefinition { name: "bool-to-text", label: "Booléen vers texte", description: "Remplace true et false par deux libellés.", arguments: vec![
            TransformationArgumentDefinition { name: "true_text", label: "Texte si vrai", required: true },
            TransformationArgumentDefinition { name: "false_text", label: "Texte si faux", required: true },
        ]});
    }
    if matches!(field_type, "number" | "decimal" | "id") {
        result.push(FieldTransformationDefinition { name: "number-format", label: "Format numérique", description: "Nombre fixe de décimales.", arguments: vec![TransformationArgumentDefinition { name: "decimals", label: "Décimales", required: true }] });
    }
    result
}
pub fn apply(value: Value, expression: &str) -> Result<Value, String> {
    if value.is_null() { return Ok(value); }
    let (name, raw_args) = expression.split_once(':').unwrap_or((expression, ""));
    let args = parse_args(raw_args)?;
    match name.trim() {
        "date-format" => {
            let format = args.first().ok_or("date-format attend un format")?;
            let raw = value.as_str().ok_or("date-format attend une date texte")?;
            let fmt = to_chrono_format(format);
            let result = if let Ok(date) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") { date.format(&fmt).to_string() }
                else if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) { dt.format(&fmt).to_string() }
                else if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") { dt.format(&fmt).to_string() }
                else { return Err(format!("date invalide pour date-format: {raw}")); };
            Ok(Value::String(result))
        }
        "bool-to-text" => {
            let yes = args.first().ok_or("bool-to-text attend le texte true")?;
            let no = args.get(1).ok_or("bool-to-text attend le texte false")?;
            let flag = value.as_bool().ok_or("bool-to-text attend une valeur booléenne")?;
            Ok(Value::String(if flag { yes.clone() } else { no.clone() }))
        }
        "number-format" => {
            let decimals: usize = args.first().ok_or("number-format attend les décimales")?.parse().map_err(|_| "décimales invalides")?;
            if decimals > 12 { return Err("maximum 12 décimales".into()); }
            let number = value.as_f64().ok_or("number-format attend un nombre")?;
            Ok(Value::String(format!("{number:.decimals$}")))
        }
        other => Err(format!("transformation inconnue: {other}")),
    }
}
fn parse_args(input: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new(); let mut current = String::new(); let mut quote: Option<char> = None; let mut escaped = false;
    for ch in input.chars() {
        if escaped { current.push(ch); escaped = false; continue; }
        if ch == '\\' { escaped = true; continue; }
        if let Some(q) = quote { if ch == q { quote = None; } else { current.push(ch); } }
        else if ch == '"' || ch == '\'' { quote = Some(ch); }
        else if ch == '|' { args.push(current.trim().to_string()); current.clear(); }
        else { current.push(ch); }
    }
    if quote.is_some() { return Err("guillemet non fermé dans les paramètres".into()); }
    if escaped { current.push('\\'); }
    if !input.is_empty() { args.push(current.trim().to_string()); }
    Ok(args)
}
fn to_chrono_format(input: &str) -> String {
    let mut result = input.to_string();
    for (from, to) in [("yyyy", "%Y"), ("yy", "%y"), ("mm", "%m"), ("dd", "%d"), ("hh", "%H"), ("ii", "%M"), ("ss", "%S")] { result = result.replace(from, to); }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn bool_labels() {
        assert_eq!(apply(Value::Bool(true), r#"bool-to-text:"Payé"|"Non payé""#).unwrap(), Value::String("Payé".into()));
        assert_eq!(apply(Value::Bool(false), r#"bool-to-text:"Payé"|"Non payé""#).unwrap(), Value::String("Non payé".into()));
    }
    #[test] fn date_format() {
        assert_eq!(apply(Value::String("2027-01-01".into()), "date-format:dd/mm/yyyy").unwrap(), Value::String("01/01/2027".into()));
    }
}