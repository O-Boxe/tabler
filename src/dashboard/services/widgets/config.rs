use crate::error::AppError;

pub fn scope_for_widget_type(kind: &str) -> Result<&'static str, AppError> {
    match kind {
        "kpi" => Ok("global"),
        "chart" | "bar_chart" | "area_chart" => Ok("period"),
        _ => Err(AppError::Validation("widget_type must be 'kpi', 'chart', 'bar_chart' or 'area_chart'".into())),
    }
}

pub fn validate_widget(kind: &str, frequency: &str, scope: &str, name: &str) -> Result<(), AppError> {
    if name.trim().is_empty() {
        return Err(AppError::Validation("widget name is required".into()));
    }
    if !matches!(kind, "kpi" | "chart" | "bar_chart" | "area_chart") {
        return Err(AppError::Validation("widget_type must be 'kpi' or 'chart'".into()));
    }
    if !matches!(frequency, "day" | "month" | "year") {
        return Err(AppError::Validation("frequency must be 'day', 'month' or 'year'".into()));
    }
    if !matches!(scope, "period" | "global") {
        return Err(AppError::Validation("calculation_scope must be 'period' or 'global'".into()));
    }
    Ok(())
}
