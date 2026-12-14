use alloc::{sync::Arc, vec::Vec};
use core::num::NonZeroU64;

use nt::FastHashMap;

use crate::{
    lock::RwLockReadGuard,
    resource::{Blas, BlasCompactState, Tlas, TlasIntersectionType, Trackable},
    track::TrackerIndex,
};

#[derive(Default)]
pub struct BlasBuildTracker {
    changed_states: FastHashMap<TrackerIndex, NonZeroU64>,
    built: Vec<Arc<Blas>>,
}

impl BlasBuildTracker {
    pub fn build_index<'a>(&'a self, blas: &'a Blas) -> Option<NonZeroU64> {
        if let Some(changed) = self.changed_states.get(&blas.tracker_index()) {
            return Some(*changed);
        }
        *blas.built_index.read()
    }
    pub fn track_build<'a>(&'a mut self, blas: &'a Arc<Blas>, build_idx: NonZeroU64) {
        // If there was no previous entry, the acceleration structure won't be in the updated list, otherwise it will be in the list.
        if self
            .changed_states
            .insert(blas.tracker_index(), build_idx)
            .is_none()
        {
            self.built.push(blas.clone());
        }
    }

    pub fn apply(mut self) {
        for blas in self.built {
            let mut state_lock = blas.compacted_state.lock();
            *state_lock = match *state_lock {
                BlasCompactState::Compacted => {
                    unreachable!("Should be validated out in build.")
                }
                // Reset the compacted state to idle. This means any prepares, before mapping their
                // internal buffer, will terminate.
                _ => BlasCompactState::Idle,
            };
            drop(state_lock);
            *blas.built_index.write() = Some(
                self.changed_states
                    .remove(&blas.tracker_index())
                    .expect("We only push to updated if we've inserted."),
            )
        }
    }
}

#[derive(Default)]
pub struct TlasBuildTracker {
    changed_states: FastHashMap<TrackerIndex, TlasBuildData>,
    built: Vec<Arc<Tlas>>,
}

struct TlasBuildData {
    build_index: NonZeroU64,
    dependencies: Vec<Arc<Blas>>,
    max_intersection_idx: Option<u32>,
    required_intersection_types: Vec<TlasIntersectionType>,
}

impl TlasBuildTracker {
    pub fn build_index<'a>(&'a self, tlas: &'a Tlas) -> Option<NonZeroU64> {
        if let Some(changed) = self.changed_states.get(&tlas.tracker_index()) {
            return Some(changed.build_index);
        }
        *tlas.built_index.read()
    }
    pub fn build_dependencies<'a, 'b>(
        &'a self,
        tlas: &'b Tlas,
        lock_store: &'a mut Option<RwLockReadGuard<'b, Vec<Arc<Blas>>>>,
    ) -> &'a [Arc<Blas>] {
        if let Some(changed) = self.changed_states.get(&tlas.tracker_index()) {
            return &changed.dependencies;
        }
        lock_store.insert(tlas.dependencies.read())
    }
    pub fn build_max_intersection_idx<'a>(&'a self, tlas: &'a Tlas) -> Option<u32> {
        if let Some(changed) = self.changed_states.get(&tlas.tracker_index()) {
            return changed.max_intersection_idx;
        }
        *tlas.max_intersection_index.read()
    }
    pub fn build_required_intersection_types<'a, 'b>(
        &'a self,
        tlas: &'b Tlas,
        lock_store: &'a mut Option<RwLockReadGuard<'b, Vec<TlasIntersectionType>>>,
    ) -> &'a [TlasIntersectionType] {
        if let Some(changed) = self.changed_states.get(&tlas.tracker_index()) {
            return &changed.required_intersection_types;
        }
        lock_store.insert(tlas.required_intersection_types.read())
    }
    pub fn track_build<'a>(
        &'a mut self,
        tlas: &'a Arc<Tlas>,
        build_idx: NonZeroU64,
        dependencies: &[Arc<Blas>],
        max_intersection_idx: Option<u32>,
        required_intersection_types: &[TlasIntersectionType],
    ) {
        // If there was no previous entry, the acceleration structure won't be in the updated list, otherwise it will be in the list.
        if self
            .changed_states
            .insert(
                tlas.tracker_index(),
                TlasBuildData {
                    build_index: build_idx,
                    dependencies: dependencies.to_vec(),
                    max_intersection_idx,
                    required_intersection_types: required_intersection_types.to_vec(),
                },
            )
            .is_none()
        {
            self.built.push(tlas.clone());
        }
    }

    pub fn apply(mut self) {
        for tlas in self.built {
            let state = self
                .changed_states
                .remove(&tlas.tracker_index())
                .expect("We only push to updated if we've inserted.");
            *tlas.built_index.write() = Some(state.build_index);
            *tlas.dependencies.write() = state.dependencies;
            *tlas.max_intersection_index.write() = state.max_intersection_idx;
            *tlas.required_intersection_types.write() = state.required_intersection_types;
        }
    }
}
