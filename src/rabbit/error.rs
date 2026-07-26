use std::fmt;

/// Domain errors from the RabbitMQ backends, classified so callers can show an
/// actionable message.
#[derive(Debug)]
#[allow(dead_code)]
pub enum RabbitError {
    ManagementUnavailable,
    Unauthorized,
    ConnectionRefused,
    PreconditionFailed(String),
    NotFound(String),
    Http(String),
    Amqp(String),
}

impl fmt::Display for RabbitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RabbitError::ManagementUnavailable => write!(
                formatter,
                "management API unavailable - enable it with `rabbitmq-plugins enable rabbitmq_management`"
            ),
            RabbitError::Unauthorized => {
                write!(
                    formatter,
                    "unauthorized - check the username and RMQTUI_PASSWORD"
                )
            }
            RabbitError::ConnectionRefused => {
                write!(formatter, "connection refused - is the broker running?")
            }
            RabbitError::PreconditionFailed(message) => {
                write!(formatter, "precondition failed: {message}")
            }
            RabbitError::NotFound(resource) => write!(formatter, "not found: {resource}"),
            RabbitError::Http(message) => write!(formatter, "http error: {message}"),
            RabbitError::Amqp(message) => write!(formatter, "amqp error: {message}"),
        }
    }
}

impl std::error::Error for RabbitError {}

impl From<reqwest::Error> for RabbitError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_connect() {
            return RabbitError::ConnectionRefused;
        }

        match error.status().map(|status| status.as_u16()) {
            Some(401) => RabbitError::Unauthorized,
            Some(404) => RabbitError::ManagementUnavailable,
            _ => RabbitError::Http(error.to_string()),
        }
    }
}

impl From<lapin::Error> for RabbitError {
    fn from(error: lapin::Error) -> Self {
        let message = error.to_string();
        if message.contains("PRECONDITION_FAILED") || message.contains("406") {
            RabbitError::PreconditionFailed(message)
        } else if message.contains("Connection refused") || message.contains("ConnectionRefused") {
            RabbitError::ConnectionRefused
        } else {
            RabbitError::Amqp(message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_messages_are_actionable() {
        assert!(
            RabbitError::ManagementUnavailable
                .to_string()
                .contains("rabbitmq_management")
        );
        assert!(
            RabbitError::Unauthorized
                .to_string()
                .contains("RMQTUI_PASSWORD")
        );
        assert_eq!(
            RabbitError::PreconditionFailed("inequivalent arg 'x-max-length'".into()).to_string(),
            "precondition failed: inequivalent arg 'x-max-length'"
        );
    }

    #[test]
    fn is_a_std_error() {
        fn assert_error<E: std::error::Error>() {}
        assert_error::<RabbitError>();
    }
}
