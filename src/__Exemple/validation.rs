use crate::error::AppError;

pub fn validate_{{entity}}(name: &str) -> Result<(), AppError> {
    if name.trim().is_empty() {
        return Err(AppError::Validation(
            "name cannot be empty".to_string(),
        ));
    }

    Ok(())
}