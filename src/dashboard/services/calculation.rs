use super::super::repository::DashboardRepository;
use crate::{
    dashboard::{CreateCalculation, UpdateCalculation},
    error::AppError,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct DashboardCalculationService {
    repository: DashboardRepository,
}
impl DashboardCalculationService {
    pub fn new(repository: DashboardRepository) -> Self {
        Self { repository }
    }
    pub async fn list(
        &self,
        widget_id: Uuid,
    ) -> Result<Vec<crate::entities::dashboard_calculations::Model>, AppError> {
        Ok(self.repository.list_calculations(widget_id).await?)
    }
    pub async fn get(
        &self,
        id: Uuid,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        self.repository
            .find_calculation(id)
            .await?
            .ok_or_else(|| AppError::Validation(format!("dashboard calculation {id} not found")))
    }
    pub async fn create(
        &self,
        widget_id: Uuid,
        p: CreateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        if self.repository.find_widget(widget_id).await?.is_none() {
            return Err(AppError::Validation(format!(
                "dashboard widget {widget_id} not found"
            )));
        }
        validate_shape(
            &p.search_uuid,
            &p.field_uuid,
            &p.operation,
            p.left_calculation_uuid,
            p.right_calculation_uuid,
        )?;
        if let Some(id) = p.search_uuid {
            let s = self
                .repository
                .find_search(id)
                .await?
                .ok_or_else(|| AppError::Validation(format!("search {id} not found")))?;
            if s.widget_uuid != widget_id {
                return Err(AppError::Validation(
                    "calculation search must belong to the same widget".into(),
                ));
            }
            if let Some(field_id) = p.field_uuid {
                let field =
                    self.repository.find_field(field_id).await?.ok_or_else(|| {
                        AppError::Validation(format!("field {field_id} not found"))
                    })?;
                if field.table_uuid != s.table_uuid {
                    return Err(AppError::Validation(
                        "calculation field must belong to the selected search table".into(),
                    ));
                }
            }
        }
        for id in [p.left_calculation_uuid, p.right_calculation_uuid]
            .into_iter()
            .flatten()
        {
            let c = self
                .repository
                .find_calculation(id)
                .await?
                .ok_or_else(|| AppError::Validation(format!("calculation {id} not found")))?;
            if c.widget_uuid != widget_id {
                return Err(AppError::Validation(
                    "combined calculations must belong to the same widget".into(),
                ));
            }
        }
        Ok(self.repository.create_calculation(widget_id, p).await?)
    }
    pub async fn update(
        &self,
        id: Uuid,
        p: UpdateCalculation,
    ) -> Result<crate::entities::dashboard_calculations::Model, AppError> {
        let model = self.get(id).await?;
        let search = p.search_uuid.or(model.search_uuid);
        let field = p.field_uuid.or(model.field_uuid);
        let op = p.operation.as_deref().unwrap_or(&model.operation);
        let left = p.left_calculation_uuid.or(model.left_calculation_uuid);
        let right = p.right_calculation_uuid.or(model.right_calculation_uuid);
        validate_shape(&search, &field, op, left, right)?;
        for ref_id in [left, right].into_iter().flatten() {
            if ref_id == id {
                return Err(AppError::Validation(
                    "a calculation cannot reference itself".into(),
                ));
            }
            let child = self
                .repository
                .find_calculation(ref_id)
                .await?
                .ok_or_else(|| AppError::Validation(format!("calculation {ref_id} not found")))?;
            if child.widget_uuid != model.widget_uuid {
                return Err(AppError::Validation(
                    "combined calculations must belong to the same widget".into(),
                ));
            }
        }
        if let Some(search_id) = search {
            let s = self
                .repository
                .find_search(search_id)
                .await?
                .ok_or_else(|| AppError::Validation(format!("search {search_id} not found")))?;
            if s.widget_uuid != model.widget_uuid {
                return Err(AppError::Validation(
                    "calculation search must belong to the same widget".into(),
                ));
            }
        }
        Ok(self.repository.save_calculation(model, p).await?)
    }
    pub async fn delete(&self, id: Uuid) -> Result<(), AppError> {
        self.get(id).await?;
        self.repository.delete_calculation(id).await?;
        Ok(())
    }
}
fn validate_shape(
    search: &Option<Uuid>,
    field: &Option<Uuid>,
    op: &str,
    left: Option<Uuid>,
    right: Option<Uuid>,
) -> Result<(), AppError> {
    let source = matches!(op, "sum" | "average" | "count");
    let binary = matches!(op, "add" | "subtract" | "multiply" | "divide");
    if !source && !binary {
        return Err(AppError::Validation(format!(
            "unsupported calculation operation '{op}'"
        )));
    }
    let valid_source = match op {
        "sum" | "average" => search.is_some() && field.is_some(),
        "count" => search.is_some() && field.is_none(),
        _ => false,
    };
    if source && (!valid_source || left.is_some() || right.is_some()) {
        return Err(AppError::Validation(
            "sum/average require search_uuid and field_uuid; count requires search_uuid only".into(),
        ));
    }
    if binary && (search.is_some() || field.is_some() || left.is_none() || right.is_none()) {
        return Err(AppError::Validation(
            "combined calculations require left and right calculation UUIDs only".into(),
        ));
    }
    Ok(())
}
