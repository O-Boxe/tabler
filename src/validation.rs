use crate::error::AppError;

pub fn validate_user(name: &str, email: &str) -> Result<(), AppError> {
    if name.trim().is_empty() {
        return Err(AppError::Validation(
            "name cannot be empty".to_string(),
        ));
    }

    if !email.contains('@') {
        return Err(AppError::Validation(
            "invalid email".to_string(),
        ));
    }

    Ok(())
}