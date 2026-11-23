//! Host-side unit tests for alignment-aware BumpAllocator and KernelAllocator.

use utkarsh_micro_os::memory::{align_up, AllocError, BumpAllocator};

#[test]
fn align_up_rounds_correctly_and_rejects_invalid_alignments() {
    assert_eq!(align_up(0, 8), Some(0));
    assert_eq!(align_up(1, 8), Some(8));
    assert_eq!(align_up(8, 8), Some(8));
    assert_eq!(align_up(9, 16), Some(16));
    assert_eq!(align_up(100, 0), None);
    assert_eq!(align_up(100, 3), None);
    assert_eq!(align_up(usize::MAX, 16), None);
}

#[test]
fn bump_allocator_allocates_aligned_blocks_and_reclaims_on_zero_active() {
    let mut backing = vec![0u8; 512];
    let mut alloc = BumpAllocator::new_uninit();
    // SAFETY: `backing` is an exclusively owned 512-byte heap allocation.
    unsafe {
        alloc
            .init(backing.as_mut_ptr() as usize, backing.len())
            .unwrap();
    }

    let p1 = alloc.allocate(17, 16).expect("first alloc");
    assert_eq!((p1 as usize) % 16, 0);

    let p2 = alloc.allocate(64, 64).expect("second alloc");
    assert_eq!((p2 as usize) % 64, 0);
    assert!((p2 as usize) >= (p1 as usize) + 17);

    let st_mid = alloc.stats();
    assert_eq!(st_mid.active_allocations, 2);
    assert_eq!(st_mid.total_allocations, 2);
    assert!(st_mid.bytes_used >= 81);
    assert_eq!(st_mid.arena_resets, 0);

    // Freeing only one block keeps active_allocations == 1 (no arena reset yet)
    assert!(alloc.deallocate(p1));
    assert_eq!(alloc.stats().arena_resets, 0);

    // Freeing the final active block triggers automatic arena reclamation!
    assert!(alloc.deallocate(p2));
    let st_after = alloc.stats();
    assert_eq!(st_after.active_allocations, 0);
    assert_eq!(st_after.bytes_used, 0);
    assert_eq!(st_after.arena_resets, 1);
    assert!(st_after.peak_bytes_used >= 81);
}

#[test]
fn bump_allocator_handles_oom_and_invalid_requests_safely() {
    let mut uninit = BumpAllocator::new_uninit();
    assert_eq!(uninit.allocate(16, 8), Err(AllocError::NotInitialized));

    let mut backing = vec![0u8; 128];
    let mut alloc = BumpAllocator::new_uninit();
    unsafe {
        alloc
            .init(backing.as_mut_ptr() as usize, backing.len())
            .unwrap();
    }

    assert_eq!(alloc.allocate(0, 8), Err(AllocError::ZeroSize));
    assert_eq!(alloc.allocate(16, 6), Err(AllocError::InvalidAlignment));
    assert_eq!(alloc.allocate(256, 8), Err(AllocError::OutOfMemory));
    assert_eq!(alloc.stats().failed_allocations, 3);
    assert!(!alloc.deallocate(core::ptr::null_mut()));
}
