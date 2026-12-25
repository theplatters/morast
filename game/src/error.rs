use std::fmt::Display;

#[derive(Debug)]
pub enum GameError {
    Cast(String),
    InsufficientGold,
    DefError(String),
    ActionError(&'static str),
}

impl Display for GameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GameError::Cast(s) => write!(f, "Cast error: {}", s),
            GameError::InsufficientGold => write!(f, "InsufficientGold"),
            GameError::DefError(msg) => write!(f, "DefError: {}", msg),
            GameError::ActionError(s) => write!(f, "Error when performing action: {}", s),
        }
    }
}

impl std::error::Error for GameError {}
