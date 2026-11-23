//! Fixed-capacity circular FIFO Ready Queue (`no_std`, zero heap allocation).

use core::fmt;

use crate::task::TaskId;

/// Errors returned by [`ReadyQueue`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    /// Queue has reached its compile-time capacity.
    Full,
    /// Queue has no runnable tasks.
    Empty,
    /// Task is already present in the ready queue.
    DuplicateTask(TaskId),
    /// Specified task was not found in the ready queue.
    NotFound(TaskId),
}

impl fmt::Display for QueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QueueError::Full => write!(f, "ready queue is full"),
            QueueError::Empty => write!(f, "ready queue is empty"),
            QueueError::DuplicateTask(id) => write!(f, "task {} is already in ready queue", id),
            QueueError::NotFound(id) => write!(f, "task {} not found in ready queue", id),
        }
    }
}

/// Circular FIFO ready queue storing runnable [`TaskId`]s in deterministic order.
#[derive(Debug, Clone)]
pub struct ReadyQueue<const CAPACITY: usize> {
    slots: [Option<TaskId>; CAPACITY],
    head: usize,
    tail: usize,
    len: usize,
}

impl<const CAPACITY: usize> ReadyQueue<CAPACITY> {
    /// Creates an empty ready queue.
    pub const fn new() -> Self {
        Self {
            slots: [None; CAPACITY],
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    /// Maximum number of tasks the queue can hold.
    pub const fn capacity(&self) -> usize {
        CAPACITY
    }

    /// Current number of runnable tasks waiting in the queue.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if no tasks are waiting.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns `true` if the queue is at maximum capacity.
    pub const fn is_full(&self) -> bool {
        self.len == CAPACITY
    }

    /// Checks whether `id` is currently queued.
    pub fn contains(&self, id: TaskId) -> bool {
        for i in 0..self.len {
            let idx = (self.head + i) % CAPACITY;
            if self.slots[idx] == Some(id) {
                return true;
            }
        }
        false
    }

    /// Appends `id` to the back of the FIFO queue.
    /// Rejects duplicate task IDs and overflow beyond `CAPACITY`.
    pub fn enqueue(&mut self, id: TaskId) -> Result<(), QueueError> {
        if self.is_full() {
            return Err(QueueError::Full);
        }
        if self.contains(id) {
            return Err(QueueError::DuplicateTask(id));
        }
        self.slots[self.tail] = Some(id);
        self.tail = (self.tail + 1) % CAPACITY;
        self.len += 1;
        Ok(())
    }

    /// Removes and returns the front (oldest waiting) task ID.
    pub fn dequeue(&mut self) -> Result<TaskId, QueueError> {
        if self.is_empty() {
            return Err(QueueError::Empty);
        }
        let id = self.slots[self.head].take().ok_or(QueueError::Empty)?;
        self.head = (self.head + 1) % CAPACITY;
        self.len -= 1;
        Ok(id)
    }

    /// Peeks at the front task ID without removing it.
    pub fn peek(&self) -> Option<TaskId> {
        if self.is_empty() {
            None
        } else {
            self.slots[self.head]
        }
    }

    /// Removes a specific `id` from anywhere in the queue while preserving FIFO
    /// order of all remaining elements.
    pub fn remove(&mut self, id: TaskId) -> Result<(), QueueError> {
        let mut found_offset: Option<usize> = None;
        for i in 0..self.len {
            let idx = (self.head + i) % CAPACITY;
            if self.slots[idx] == Some(id) {
                found_offset = Some(i);
                break;
            }
        }
        let offset = found_offset.ok_or(QueueError::NotFound(id))?;
        for i in offset..(self.len - 1) {
            let dst = (self.head + i) % CAPACITY;
            let src = (self.head + i + 1) % CAPACITY;
            self.slots[dst] = self.slots[src];
        }
        let last = (self.head + self.len - 1) % CAPACITY;
        self.slots[last] = None;
        self.len -= 1;
        self.tail = (self.head + self.len) % CAPACITY;
        Ok(())
    }

    /// Empties the ready queue completely.
    pub fn clear(&mut self) {
        self.slots.fill(None);
        self.head = 0;
        self.tail = 0;
        self.len = 0;
    }

    /// Copies the current FIFO ordering into `out` and returns the number of items written.
    pub fn snapshot(&self, out: &mut [TaskId]) -> usize {
        let count = self.len.min(out.len());
        for (i, dest) in out.iter_mut().enumerate().take(count) {
            let idx = (self.head + i) % CAPACITY;
            if let Some(id) = self.slots[idx] {
                *dest = id;
            }
        }
        count
    }
}

impl<const CAPACITY: usize> Default for ReadyQueue<CAPACITY> {
    fn default() -> Self {
        Self::new()
    }
}
