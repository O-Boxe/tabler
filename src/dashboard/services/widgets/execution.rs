use std::collections::{HashMap, HashSet};
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;
use chrono::Datelike;
use uuid::Uuid;
use std::collections::HashMap;
use serde_json::Value;
use crate::custom_tables::records::CustomTableRecordResponse;

use crate::{
    custom_tables::{records::CustomTableRecordService, repository::SeaOrmCustomTableRepository},
    dashboard::{
        CalculationTestResult, CalculationTestValue, SearchTestBucket, SearchTestResult,
        WidgetDetails, WidgetTestResult,
    },
    dashboard::repository::DashboardRepository,
    dashboard::services::{calculation::DashboardCalculationService, search::DashboardSearchService},
    entities::dashboard_calculations,
    error::AppError,
};

pub async fn execute_widget_data(
    id: Uuid,
    repository: &DashboardRepository,
    search_service: &DashboardSearchService,
    calculation_service: &DashboardCalculationService,
    record_service: &CustomTableRecordService<SeaOrmCustomTableRepository>,
    calculation_scope: &str,
    role_filters: HashMap<Uuid, Value>,
    portal_record: Option<&CustomTableRecordResponse>,
    is_portal: bool,
) -> Result<WidgetTestResult, AppError> {
        let widget = repository.find_widget(id).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard widget {id} not found")))?;
        let searches = search_service.list(id).await?;
        let calculations = calculation_service.list(id).await?;
        let details = WidgetDetails { widget, searches, calculations };
        let source_calculations = details.calculations.iter()
            .filter(|calculation| matches!(calculation.operation.as_str(), "sum" | "average" | "count"))
            .cloned()
            .collect::<Vec<_>>();

        let searches_by_id = details.searches.iter()
            .map(|search| (search.uuid, search))
            .collect::<HashMap<_, _>>();

        let mut calculations_by_search: HashMap<Uuid, Vec<dashboard_calculations::Model>> = HashMap::new();
        for calculation in &source_calculations {
            let search_id = calculation.search_uuid.ok_or_else(|| {
                AppError::Validation(format!("calculation '{}' has no search", calculation.name))
            })?;
            let search = searches_by_id.get(&search_id).ok_or_else(|| {
                AppError::Validation(format!("search {search_id} referenced by calculation '{}' not found", calculation.name))
            })?;
            if matches!(calculation.operation.as_str(), "sum" | "average") {
                let field_id = calculation.field_uuid.ok_or_else(|| {
                    AppError::Validation(format!("calculation '{}' has no numeric field", calculation.name))
                })?;
                let field = repository.find_field(field_id).await?
                    .ok_or_else(|| AppError::Validation(format!("field {field_id} referenced by calculation '{}' not found", calculation.name)))?;
                if field.table_uuid != search.table_uuid {
                    return Err(AppError::Validation(format!(
                        "field '{}' does not belong to search '{}'", field.name, search.name
                    )));
                }
            }
            calculations_by_search.entry(search_id).or_default().push(calculation.clone());
        }

        let mut source_accumulators: HashMap<Uuid, HashMap<String, (f64, i64)>> = HashMap::new();
        let mut search_bucket_counts: HashMap<Uuid, HashMap<String, i64>> = HashMap::new();
        let mut search_results = Vec::with_capacity(details.searches.len());

        for search in &details.searches {
            let source_for_search = calculations_by_search.get(&search.uuid).cloned().unwrap_or_default();
            let field_ids = source_for_search.iter()
                .filter_map(|calculation| calculation.field_uuid)
                .collect::<Vec<_>>();
            let mut bucket_counts: HashMap<String, i64> = HashMap::new();
            let mut bucket_accumulators: HashMap<Uuid, HashMap<String, (f64, i64)>> = HashMap::new();

            if is_portal && !role_filters.contains_key(&search.table_uuid) {
                return Err(AppError::RecordRestricted);
            }
            let role_filter = if is_portal {
                let filter = role_filters.get(&search.table_uuid).cloned().unwrap_or_default();
                if filter.as_object().is_some_and(|object| object.is_empty()) { None } else { Some(filter) }
            } else {
                None
            };
            if is_portal && !role_filters.contains_key(&search.table_uuid) {
                return Err(AppError::RecordRestricted);
            }
            let role_filter = if is_portal {
                let filter = role_filters.get(&search.table_uuid).cloned().unwrap_or_default();
                if filter.as_object().is_some_and(|object| object.is_empty()) { None } else { Some(filter) }
            } else {
                None
            };
            let processed_records = record_service.for_each_dashboard_record(
                search.table_uuid,
                Some(search.filter.clone()),
                search.date_field_uuid,
                &field_ids,
                &details.widget.frequency,
                calculation_scope == "period",
                role_filter,
                portal_record,
                |period, values| {
                    let period = period.unwrap_or_else(|| "global".to_string());
                    *bucket_counts.entry(period.clone()).or_insert(0) += 1;

                    for calculation in &source_for_search {
                        let accumulator = bucket_accumulators
                            .entry(calculation.uuid)
                            .or_default()
                            .entry(period.clone())
                            .or_insert((0.0, 0));
                        if calculation.operation == "count" {
                            accumulator.1 += 1;
                            continue;
                        }
                        let field_id = calculation.field_uuid.ok_or_else(|| {
                            AppError::Validation(format!("calculation '{}' has no numeric field", calculation.name))
                        })?;
                        if let Some(value) = values.get(&field_id).and_then(json_number) {
                            accumulator.0 += value;
                            accumulator.1 += 1;
                        }
                    }
                    Ok(())
                },
            ).await?;

            for (calculation_id, buckets) in bucket_accumulators {
                source_accumulators.insert(calculation_id, buckets);
            }

            let mut buckets = bucket_counts.iter()
                .map(|(period, count)| SearchTestBucket {
                    period: period.clone(),
                    record_count: *count,
                })
                .collect::<Vec<_>>();
            buckets.sort_by(|left, right| left.period.cmp(&right.period));
            search_bucket_counts.insert(search.uuid, bucket_counts);

            search_results.push(SearchTestResult {
                search_uuid: search.uuid,
                name: search.name.clone(),
                processed_records,
                buckets,
            });
        }

        let calculations_by_id = details.calculations.iter()
            .map(|calculation| (calculation.uuid, calculation))
            .collect::<HashMap<_, _>>();
        let mut periods = search_bucket_counts.values()
            .flat_map(|buckets| buckets.keys().cloned())
            .collect::<HashSet<_>>();
        if calculation_scope == "global" {
            periods.insert("global".to_string());
        } else {
            complete_dashboard_periods(&mut periods, &details.widget.frequency);
        }
        let mut periods = periods.into_iter().collect::<Vec<_>>();
        periods.sort();

        // Les recherches exposent elles aussi toutes les périodes, avec un compteur à zéro
        // lorsqu'aucun enregistrement ne correspond à cette période.
        if calculation_scope == "period" {
            for search_result in &mut search_results {
                for period in &periods {
                    if !search_result.buckets.iter().any(|bucket| bucket.period == *period) {
                        search_result.buckets.push(SearchTestBucket {
                            period: period.clone(),
                            record_count: 0,
                        });
                    }
                }
                search_result.buckets.sort_by(|left, right| left.period.cmp(&right.period));
            }
        }

        // Hidden calculations are still evaluated when another formula depends on them,
        // but are omitted from the widget's public result.
        let hidden_calculation_ids = details.calculations.iter()
            .filter(|calculation| calculation.hidden)
            .map(|calculation| calculation.uuid)
            .collect::<HashSet<_>>();

        let mut calculation_results = Vec::with_capacity(details.calculations.len());
        for calculation in &details.calculations {
            if hidden_calculation_ids.contains(&calculation.uuid) {
                continue;
            }
            let mut values = Vec::with_capacity(periods.len());
            for period in &periods {
                let value = evaluate_dashboard_calculation(
                    calculation.uuid,
                    period,
                    &calculations_by_id,
                    &source_accumulators,
                    &mut HashSet::new(),
                )?;
                let count = calculation.search_uuid
                    .and_then(|search_id| search_bucket_counts.get(&search_id))
                    .and_then(|buckets| buckets.get(period))
                    .copied()
                    .unwrap_or(0);
                values.push(CalculationTestValue {
                    period: period.clone(),
                    value,
                    count,
                });
            }
            calculation_results.push(CalculationTestResult {
                calculation_uuid: calculation.uuid,
                name: calculation.name.clone(),
                operation: calculation.operation.clone(),
                values,
            });
        }

        Ok(WidgetTestResult {
            widget_uuid: details.widget.uuid,
            searches: search_results,
            calculations: calculation_results,
        })
    
}

/// Génère les périodes attendues selon la fréquence du widget :
/// - jour : tous les jours du mois courant ;
/// - mois : les douze mois de l'année courante ;
/// - année : toutes les années entre la première et la dernière année observées.
fn complete_dashboard_periods(periods: &mut HashSet<String>, frequency: &str) {
    let today = chrono::Utc::now().date_naive();

    match frequency {
        "day" => {
            periods.clear();
            let Some(mut current) = chrono::NaiveDate::from_ymd_opt(today.year(), today.month(), 1) else {
                return;
            };
            while current.month() == today.month() && current.year() == today.year() {
                periods.insert(current.format("%Y-%m-%d").to_string());
                let Some(next) = current.checked_add_days(chrono::Days::new(1)) else {
                    break;
                };
                current = next;
            }
        }
        "month" => {
            periods.clear();
            for month in 1..=12 {
                periods.insert(format!("{:04}-{:02}", today.year(), month));
            }
        }
        "year" => {
            let years = periods.iter()
                .filter_map(|period| chrono::NaiveDate::parse_from_str(
                    &format!("{period}-01-01"),
                    "%Y-%m-%d",
                ).ok())
                .map(|date| date.year())
                .collect::<Vec<_>>();
            let (Some(first), Some(last)) = (years.iter().min(), years.iter().max()) else {
                return;
            };
            for year in *first..=*last {
                periods.insert(year.to_string());
            }
        }
        _ => {}
    }
}
fn json_number(value: &serde_json::Value) -> Option<f64> {
    value.as_f64()
        .or_else(|| value.as_str().and_then(|value| value.parse::<f64>().ok()))
        .filter(|value| value.is_finite())
}
fn evaluate_dashboard_calculation(
    calculation_id: Uuid,
    period: &str,
    calculations: &HashMap<Uuid, &dashboard_calculations::Model>,
    source_values: &HashMap<Uuid, HashMap<String, (f64, i64)>>,
    visiting: &mut HashSet<Uuid>,
) -> Result<Option<f64>, AppError> {
    let calculation = calculations.get(&calculation_id).ok_or_else(|| {
        AppError::Validation(format!("calculation {calculation_id} not found"))
    })?;
    if !visiting.insert(calculation_id) {
        return Err(AppError::Validation(format!(
            "circular dashboard calculation dependency involving '{}'", calculation.name
        )));
    }

    // Une période peut exister dans une recherche sans exister dans une autre.
    // L'absence de valeur dans cette période représente alors zéro, pas NULL.
    let value = match calculation.operation.as_str() {
        "sum" => Some(
            source_values.get(&calculation_id)
                .and_then(|buckets| buckets.get(period))
                .map(|(sum, _)| *sum)
                .unwrap_or(0.0)
        ),
        "count" => Some(
            source_values.get(&calculation_id)
                .and_then(|buckets| buckets.get(period))
                .map(|(_, count)| *count as f64)
                .unwrap_or(0.0)
        ),
        "average" => Some(
            source_values.get(&calculation_id)
                .and_then(|buckets| buckets.get(period))
                .and_then(|(sum, count)| (*count > 0).then_some(*sum / *count as f64))
                .unwrap_or(0.0)
        ),
        "add" | "subtract" | "multiply" | "divide" => {
            let left_id = calculation.left_calculation_uuid.ok_or_else(|| {
                AppError::Validation(format!("calculation '{}' has no left operand", calculation.name))
            })?;
            let right_id = calculation.right_calculation_uuid.ok_or_else(|| {
                AppError::Validation(format!("calculation '{}' has no right operand", calculation.name))
            })?;
            let left = evaluate_dashboard_calculation(left_id, period, calculations, source_values, visiting)?
                .unwrap_or(0.0);
            let right = evaluate_dashboard_calculation(right_id, period, calculations, source_values, visiting)?
                .unwrap_or(0.0);
            Some(match calculation.operation.as_str() {
                "add" => left + right,
                "subtract" => left - right,
                "multiply" => left * right,
                // Une division par zéro n'a pas de résultat mathématique défini.
                // Dans les séries du dashboard, on représente ce résultat par zéro.
                "divide" if right != 0.0 => left / right,
                "divide" => 0.0,
                _ => unreachable!(),
            })
        }
        operation => return Err(AppError::Validation(format!(
            "unsupported dashboard calculation operation '{operation}'"
        ))),
    };

    visiting.remove(&calculation_id);
    Ok(value.filter(|value| value.is_finite()))
}
