//! Host-side unit tests for the circular FIFO ReadyQueue.

use utkarsh_micro_os::scheduler::{QueueError, ReadyQueue};
use utkarsh_micro_os::task::TaskId;

#[test]
fn ready_queue_preserves_strict_fifo_order() {
    let mut q: ReadyQueue<4> = ReadyQueue::new();
    assert!(q.is_empty());
    assert_eq!(q.capacity(), 4);

    q.enqueue(TaskId(10)).unwrap();
    q.enqueue(TaskId(20)).unwrap();
    q.enqueue(TaskId(30)).unwrap();

    assert_eq!(q.len(), 3);
    assert_eq!(q.peek(), Some(TaskId(10)));
    assert_eq!(q.dequeue(), Ok(TaskId(10)));
    assert_eq!(q.dequeue(), Ok(TaskId(20)));
    assert_eq!(q.dequeue(), Ok(TaskId(30)));
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), Err(QueueError::Empty));
}

#[test]
fn ready_queue_handles_circular_wraparound_correctly() {
    let mut q: ReadyQueue<3> = ReadyQueue::new();
    for round in 0..10u32 {
        let base = round * 10;
        q.enqueue(TaskId(base + 1)).unwrap();
        q.enqueue(TaskId(base + 2)).unwrap();
        assert_eq!(q.dequeue(), Ok(TaskId(base + 1)));
        q.enqueue(TaskId(base + 3)).unwrap();
        assert_eq!(q.dequeue(), Ok(TaskId(base + 2)));
        assert_eq!(q.dequeue(), Ok(TaskId(base + 3)));
        assert!(q.is_empty());
    }
}

#[test]
fn ready_queue_rejects_full_and_duplicate_entries() {
    let mut q: ReadyQueue<2> = ReadyQueue::new();
    q.enqueue(TaskId(1)).unwrap();
    assert_eq!(q.enqueue(TaskId(1)), Err(QueueError::DuplicateTask(TaskId(1))));
    q.enqueue(TaskId(2)).unwrap();
    assert!(q.is_full());
    assert_eq!(q.enqueue(TaskId(3)), Err(QueueError::Full));
}

#[test]
fn ready_queue_remove_middle_preserves_order() {
    let mut q: ReadyQueue<5> = ReadyQueue::new();
    for i in 1..=4 {
        q.enqueue(TaskId(i)).unwrap();
    }
    q.remove(TaskId(2)).unwrap();
    assert_eq!(q.len(), 3);
    assert!(!q.contains(TaskId(2)));

    let mut snap = [TaskId(0); 4];
    let n = q.snapshot(&mut snap);
    assert_eq!(n, 3);
    assert_eq!(&snap[..n], &[TaskId(1), TaskId(3), TaskId(4)]);
    assert_eq!(q.remove(TaskId(99)), Err(QueueError::NotFound(TaskId(99))));
}
