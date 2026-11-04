use crate::error::AppError;

pub fn validate_user(firstname: &str, lastname: &str, email: Option<&str>) -> Result<(), AppError> {
    if firstname.trim().is_empty() {
        return Err(AppError::Validation(
            "firstname cannot be empty".to_string(),
        ));
    }
    if lastname.trim().is_empty() {
        return Err(AppError::Validation(
            "lastname cannot be empty".to_string(),
        ));
    }

    if let Some(email) = email {
        if !email.contains('@') {
            return Err(AppError::Validation(
                "invalid email".to_string(),
            ));
        }
    }

    Ok(())
}