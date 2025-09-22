//! Order book backends.

/// `BTreeMap` backend.
pub mod btree;

/// Vec-by-tick backend (best for narrow, dense price ranges).
pub mod array_tick;

/// `HashMap` + `BinaryHeap` backend (kept as an anti-pattern reference).
pub mod hash_heap;

// A `slab` + linked-list backend supporting per-order queue position will be
// added once the matching engine requires it.
// pub mod slab_linked;

pub use array_tick::ArrayTickBook;
pub use btree::BTreeBook;
pub use hash_heap::HashHeapBook;
