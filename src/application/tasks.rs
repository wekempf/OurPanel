use crate::tasks::{Invalid, Task};
use jiff::civil::Date;
use uuid::Uuid;

pub struct Open {
    pub revision: Uuid,
    pub task: Task,
}
pub struct Done {
    pub revision: Uuid,
    pub task: Task,
    pub at: i64,
    pub can_undo: bool,
}
pub struct Board {
    pub open: Vec<Open>,
    pub done: Vec<Done>,
}

pub enum Change {
    Add(Task),
    Edit {
        revision: Uuid,
        task: Task,
    },
    Complete {
        revision: Uuid,
        today: Date,
        at: i64,
    },
    Undo(Uuid),
    Delete(Uuid),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid(Invalid),
    Conflict,
    Full,
    Unavailable,
}

pub trait Tasks {
    fn board(&self) -> impl Future<Output = Result<Board, Error>> + Send;
    fn change_task(&self, change: Change) -> impl Future<Output = Result<(), Error>> + Send;
}
