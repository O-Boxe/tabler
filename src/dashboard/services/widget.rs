use std::collections::{HashMap, HashSet};
use chrono::Datelike;

use super::super::repository::DashboardRepository;
use super::{calculation::DashboardCalculationService, search::DashboardSearchService};
use crate::{
    custom_tables::{
        records::CustomTableRecordService,
        repository::SeaOrmCustomTableRepository,
    },
    dashboard::{
        CalculationTestResult, CalculationTestValue, CreateWidget, SearchTestBucket,
        SearchTestResult, UpdateWidget, WidgetPayload, WidgetDetails, WidgetTestResult,
    },
    entities::dashboard_calculations,
    error::AppError,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct DashboardWidgetService {
    repository: DashboardRepository,
    search_service: DashboardSearchService,
    calculation_service: DashboardCalculationService,
    record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
}
impl DashboardWidgetService {
    pub fn new(
        repository: DashboardRepository,
        search_service: DashboardSearchService,
        calculation_service: DashboardCalculationService,
        record_service: CustomTableRecordService<SeaOrmCustomTableRepository>,
    ) -> Self {
        Self {
            repository,
            search_service,
            calculation_service,
            record_service,
        }
    }
    pub async fn list(
        &self,
        row_id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_widgets::Model>, AppError> {
        Ok(self.repository.list_widgets(row_id).await?)
    }
    pub async fn get_model(
        &self,
        id: Uuid,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        self.repository
            .find_widget(id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard widget {id} not found")))
    }
    pub async fn create(
        &self,
        row_id: Uuid,
        mut p: CreateWidget,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        let row = self
            .repository
            .find_row(row_id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets(row_id).await?;
        if widgets.len() >= row.columns_count as usize {
            return Err(AppError::Validation(
                "this row has no available widget cell".into(),
            ));
        }
        p.calculation_scope = scope_for_widget_type(&p.widget_type)?.to_string();
        validate_widget(&p.widget_type, &p.frequency, &p.calculation_scope, &p.name)?;
        Ok(self.repository.create_widget(row_id, p).await?)
    }
    pub async fn update(
        &self,
        id: Uuid,
        mut p: UpdateWidget,
    ) -> Result<crate::entities::dashboard_widgets::Model, AppError> {
        let model = self.get_model(id).await?;
        let widget_type = p.widget_type.as_deref().unwrap_or(&model.widget_type);
        p.calculation_scope = Some(scope_for_widget_type(widget_type)?.to_string());
        validate_widget(
            widget_type,
            p.frequency.as_deref().unwrap_or(&model.frequency),
            p.calculation_scope.as_deref().unwrap(),
            p.name.as_deref().unwrap_or(&model.name),
        )?;
        Ok(self.repository.save_widget(model, p).await?)
    }
    pub async fn move_to_row(
        &self,
        id: Uuid,
        payload: crate::dashboard::MoveWidget,
    ) -> Result<(), AppError> {
        let source = self.get_model(id).await?;
        let target_row = self.repository.find_row(payload.row_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {} not found", payload.row_uuid)))?;
        let source_row = self.repository.find_row(source.row_uuid).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {} not found", source.row_uuid)))?;
        if source_row.sheet_uuid != target_row.sheet_uuid {
            return Err(AppError::Validation("a widget can only be moved within the same dashboard sheet".into()));
        }
        if payload.position < 0 || payload.position >= target_row.columns_count {
            return Err(AppError::Validation("target widget position is outside the row columns".into()));
        }
        if let Some(other_id) = payload.swap_widget_uuid {
            let other = self.get_model(other_id).await?;
            if other.row_uuid != target_row.uuid {
                return Err(AppError::Validation("target widget does not belong to the destination row".into()));
            }
        } else if source.row_uuid != target_row.uuid {
            let widgets = self.repository.list_widgets(target_row.uuid).await?;
            if widgets.len() >= target_row.columns_count as usize {
                return Err(AppError::Validation("destination row has no free widget slot".into()));
            }
        }
        self.repository.move_widget(id, target_row.uuid, payload.position, payload.swap_widget_uuid).await?;
        Ok(())
    }

    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        self.repository.delete_widget_full(id).await?;
        Ok(())
    }

    pub async fn get(&self, id: Uuid) -> Result<WidgetDetails, AppError> {
        let widget = self.get_model(id).await?;
        let searches = self.search_service.list(id).await?;
        let calculations = self.calculation_service.list(id).await?;
        Ok(WidgetDetails { widget, searches, calculations })
    }

    /// Compte les enregistrements correspondant à une recherche sans charger les lignes.
    pub async fn count_search(&self, search_id: Uuid) -> Result<crate::dashboard::SearchCountResult, AppError> {
        let search = self.search_service.get(search_id).await?;
        let widget = self.get_model(search.widget_uuid).await?;
        let matching_records = self.record_service.for_each_dashboard_record(
            search.table_uuid,
            Some(search.filter.clone()),
            search.date_field_uuid,
            &[],
            &widget.frequency,
            false,
            |_, _| Ok(()),
        ).await?;

        Ok(crate::dashboard::SearchCountResult {
            search_uuid: search.uuid,
            name: search.name,
            matching_records,
        })
    }

    /// Exécute toutes les recherches et calculs du widget sans modifier sa configuration.
    /// Les lignes des tables personnalisées sont lues une par une via un curseur SQL.
    pub async fn test(&self, id: Uuid) -> Result<WidgetTestResult, AppError> {
        let details = self.get(id).await?;
        let calculation_scope = scope_for_widget_type(&details.widget.widget_type)?;
        let source_calculations = details.calculations.iter()
            .filter(|calculation| matches!(calculation.operation.as_str(), "sum" | "average"))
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
            let field_id = calculation.field_uuid.ok_or_else(|| {
                AppError::Validation(format!("calculation '{}' has no numeric field", calculation.name))
            })?;
            let search = searches_by_id.get(&search_id).ok_or_else(|| {
                AppError::Validation(format!("search {search_id} referenced by calculation '{}' not found", calculation.name))
            })?;
            let field = self.repository.find_field(field_id).await?
                .ok_or_else(|| AppError::Validation(format!("field {field_id} referenced by calculation '{}' not found", calculation.name)))?;
            if field.table_uuid != search.table_uuid {
                return Err(AppError::Validation(format!(
                    "field '{}' does not belong to search '{}'", field.name, search.name
                )));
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

            let processed_records = self.record_service.for_each_dashboard_record(
                search.table_uuid,
                Some(search.filter.clone()),
                search.date_field_uuid,
                &field_ids,
                &details.widget.frequency,
                calculation_scope == "period",
                |period, values| {
                    let period = period.unwrap_or_else(|| "global".to_string());
                    *bucket_counts.entry(period.clone()).or_insert(0) += 1;

                    for calculation in &source_for_search {
                        let field_id = calculation.field_uuid.ok_or_else(|| {
                            AppError::Validation(format!("calculation '{}' has no numeric field", calculation.name))
                        })?;
                        let accumulator = bucket_accumulators
                            .entry(calculation.uuid)
                            .or_default()
                            .entry(period.clone())
                            .or_insert((0.0, 0));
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

            if !search.hidden {
                search_results.push(SearchTestResult {
                    search_uuid: search.uuid,
                    name: search.name.clone(),
                    processed_records,
                    buckets,
                });
            }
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

        // Hide source aggregations belonging to hidden searches, and formulas
        // depending on hidden calculations. Values remain available internally.
        let mut hidden_calculation_ids = details.calculations.iter()
            .filter(|calculation| matches!(calculation.operation.as_str(), "sum" | "average"))
            .filter(|calculation| calculation.search_uuid
                .and_then(|search_id| searches_by_id.get(&search_id))
                .is_some_and(|search| search.hidden))
            .map(|calculation| calculation.uuid)
            .collect::<HashSet<_>>();
        loop {
            let previous_len = hidden_calculation_ids.len();
            for calculation in &details.calculations {
                if calculation.left_calculation_uuid.is_some_and(|id| hidden_calculation_ids.contains(&id))
                    || calculation.right_calculation_uuid.is_some_and(|id| hidden_calculation_ids.contains(&id))
                {
                    hidden_calculation_ids.insert(calculation.uuid);
                }
            }
            if hidden_calculation_ids.len() == previous_len { break; }
        }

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

    pub async fn create_full(&self, row_id: Uuid, mut payload: WidgetPayload) -> Result<WidgetDetails, AppError> {
        let row = self.repository.find_row(row_id).await?
            .ok_or_else(|| AppError::Validation(format!("dashboard row {row_id} not found")))?;
        let widgets = self.repository.list_widgets(row_id).await?;
        if widgets.len() >= row.columns_count as usize {
            return Err(AppError::Validation("this row has no available widget cell".into()));
        }
        payload.widget.calculation_scope = scope_for_widget_type(&payload.widget.widget_type)?.to_string();
        validate_widget(
            &payload.widget.widget_type,
            &payload.widget.frequency,
            &payload.widget.calculation_scope,
            &payload.widget.name,
        )?;
        Ok(self.repository.create_widget_full(row_id, payload).await?)
    }

    pub async fn update_full(&self, id: Uuid, mut payload: WidgetPayload) -> Result<WidgetDetails, AppError> {
        let current = self.get_model(id).await?;
        payload.widget.calculation_scope = scope_for_widget_type(&payload.widget.widget_type)?.to_string();
        validate_widget(
            &payload.widget.widget_type,
            &payload.widget.frequency,
            &payload.widget.calculation_scope,
            &payload.widget.name,
        )?;
        // Validate nested payload references before opening the write transaction.
        for search in &payload.searches {
            if search.name.trim().is_empty() {
                return Err(AppError::Validation("search name is required".into()));
            }
            if self.repository.find_table(search.table_uuid).await?.is_none() {
                return Err(AppError::Validation(format!("custom table {} not found", search.table_uuid)));
            }
            let field = self.repository.find_field(search.date_field_uuid).await?
                .ok_or_else(|| AppError::Validation(format!("date field {} not found", search.date_field_uuid)))?;
            if field.table_uuid != search.table_uuid {
                return Err(AppError::Validation("date field must belong to the selected custom table".into()));
            }
            if payload.widget.frequency == "day" && field.r#type != "date_time" {
                return Err(AppError::Validation("daily dashboard searches require a date_time field".into()));
            }
            if payload.widget.frequency != "day" && !matches!(field.r#type.as_str(), "date" | "date_time" | "created_at" | "updated_at") {
                return Err(AppError::Validation("dashboard date field must be a date or datetime field".into()));
            }
        }
        for calculation in &payload.calculations {
            let source = matches!(calculation.operation.as_str(), "sum" | "average");
            let binary = matches!(calculation.operation.as_str(), "add" | "subtract" | "multiply" | "divide");
            if !source && !binary {
                return Err(AppError::Validation(format!("unsupported calculation operation '{}'", calculation.operation)));
            }
            if source && (calculation.search_uuid.is_none() || calculation.field_uuid.is_none() || calculation.left_calculation_uuid.is_some() || calculation.right_calculation_uuid.is_some()) {
                return Err(AppError::Validation("sum/average calculations require search_uuid and field_uuid only".into()));
            }
            if binary && (calculation.search_uuid.is_some() || calculation.field_uuid.is_some() || calculation.left_calculation_uuid.is_none() || calculation.right_calculation_uuid.is_none()) {
                return Err(AppError::Validation("combined calculations require left and right calculation UUIDs only".into()));
            }
        }
        let _ = current;
        self.repository.update_widget_full(id, payload).await.map_err(AppError::from)
    }

    pub async fn create_search(
        &self,
        id: Uuid,
        p: crate::dashboard::CreateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        self.get(id).await?;
        self.search_service.create(id, p).await
    }
    pub async fn update_search(
        &self,
        id: Uuid,
        search_id: Uuid,
        p: crate::dashboard::UpdateSearch,
    ) -> Result<crate::entities::dashboard_searches::Model, AppError> {
        self.get(id).await?;
        let search = self.search_service.get(search_id).await?;
        if search.widget_uuid != id {
            return Err(AppError::Validation(
                "search does not belong to this widget".into(),
            ));
        }
        self.search_service.update(search_id, p).await
    }
    pub async fn delete_search(&self, id: Uuid, search_id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        let search = self.search_service.get(search_id).await?;
        if search.widget_uuid != id {
            return Err(AppError::Validation(
                "search does not belong to this widget".into(),
            ));
        }
        self.search_service.delete(search_id).await
    }
    pub async fn create_calculation(
        &self,
        id: Uuid,
        p: crate::dashboard::CreateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        self.get(id).await?;
        self.calculation_service.create(id, p).await
    }
    pub async fn update_calculation(
        &self,
        id: Uuid,
        calculation_id: Uuid,
        p: crate::dashboard::UpdateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        self.get(id).await?;
        let calculation = self.calculation_service.get(calculation_id).await?;
        if calculation.widget_uuid != id {
            return Err(AppError::Validation(
                "calculation does not belong to this widget".into(),
            ));
        }
        self.calculation_service.update(calculation_id, p).await
    }
    pub async fn delete_calculation(&self, id: Uuid, calculation_id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        let calculation = self.calculation_service.get(calculation_id).await?;
        if calculation.widget_uuid != id {
            return Err(AppError::Validation(
                "calculation does not belong to this widget".into(),
            ));
        }
        self.calculation_service.delete(calculation_id).await
    }
    pub async fn searches(
        &self,
        id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_searches::Model>, AppError> {
        self.get(id).await?;
        self.search_service.list(id).await
    }
    pub async fn calculations(
        &self,
        id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_calculations::Model>, AppError> {
        self.get(id).await?;
        self.calculation_service.list(id).await
    }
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

fn scope_for_widget_type(kind: &str) -> Result<&'static str, AppError> {
    match kind {
        "kpi" => Ok("global"),
        "chart" | "bar_chart" | "area_chart" => Ok("period"),
        _ => Err(AppError::Validation("widget_type must be 'kpi', 'chart', 'bar_chart' or 'area_chart'".into())),
    }
}

fn validate_widget(kind: &str, frequency: &str, scope: &str, name: &str) -> Result<(), AppError> {
    if name.trim().is_empty() {
        return Err(AppError::Validation("widget name is required".into()));
    }
    if !matches!(kind, "kpi" | "chart" | "bar_chart" | "area_chart") {
        return Err(AppError::Validation(
            "widget_type must be 'kpi' or 'chart'".into(),
        ));
    }
    if !matches!(frequency, "day" | "month" | "year") {
        return Err(AppError::Validation(
            "frequency must be 'day', 'month' or 'year'".into(),
        ));
    }
    if !matches!(scope, "period" | "global") {
        return Err(AppError::Validation(
            "calculation_scope must be 'period' or 'global'".into(),
        ));
    }
    Ok(())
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
