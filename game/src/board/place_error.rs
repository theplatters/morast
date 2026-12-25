use std::fmt::Display;

#[derive(Debug)]
pub enum BoardError {
    Index,
    TileOccupied,
    TileNotFound,
}

impl Display for BoardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BoardError::Index => write!(f, "index"),
            BoardError::TileOccupied => write!(f, "tileoccupied"),
            BoardError::TileNotFound => write!(f, "tilenotfound"),
        }
    }
}

impl std::error::Error for BoardError {}
