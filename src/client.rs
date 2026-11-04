use woothee::parser::Parser;

#[derive(Clone, Debug)]
pub struct ClientInfo {
    pub os: Option<String>,
    pub browser: Option<String>,
    pub device: Option<String>,
    pub device_type: Option<String>,
}

impl ClientInfo {
    pub fn from_user_agent(user_agent: Option<&str>) -> Self {
        let Some(user_agent) = user_agent else {
            return Self {
                os: None,
                browser: None,
                device: None,
                device_type: None,
            };
        };

        let parser = Parser::new();

        let Some(result) = parser.parse(user_agent) else { return Self { os: None, browser: None, device: None, device_type: None, }; };

        Self {
            os: normalize(result.os),
            browser: normalize(result.name),
            device: normalize(result.vendor),
            device_type: normalize(result.category),
        }
    }
}

fn normalize(value: &str) -> Option<String> {
    if value.is_empty() || value == "UNKNOWN" {
        None
    } else {
        Some(value.to_owned())
    }
}