//! Replayable task notifications. Snapshots remain authoritative after reconnect or gaps.
use crate::separation_service::SeparationService;
use miaobb_contracts::playback::{EventBatch, EventRequest, ResourceEvent};
use miaobb_native_core::application::separation::TaskError;
use std::collections::VecDeque;

pub struct SeparationEvents {
    epoch: String,
    sequence: u64,
    preparation_cursor: i64,
    inference_cursor: i64,
    events: VecDeque<ResourceEvent>,
    artifact_sequence: u64,
    artifact_events: VecDeque<ResourceEvent>,
}
impl Default for SeparationEvents {
    fn default() -> Self {
        Self {
            epoch: uuid::Uuid::new_v4().to_string(),
            sequence: 0,
            preparation_cursor: 0,
            inference_cursor: 0,
            events: VecDeque::new(),
            artifact_sequence: 0,
            artifact_events: VecDeque::new(),
        }
    }
}
impl SeparationEvents {
    pub fn read(
        &mut self,
        service: &SeparationService,
        request: EventRequest,
    ) -> Result<EventBatch, TaskError> {
        if request.topic != "separation" && request.topic != "artifact" {
            return Err(TaskError::Invalid("unsupported event topic".into()));
        }
        let prepared = service.preparation.changes(self.preparation_cursor)?;
        let inferred = service.queue.changes(self.inference_cursor)?;
        if prepared.gap || inferred.gap {
            self.epoch = uuid::Uuid::new_v4().to_string();
            self.sequence = 0;
            self.events.clear();
            self.artifact_sequence = 0;
            self.artifact_events.clear();
        }
        for row in prepared.rows {
            self.publish(service, &row.id)?;
            self.preparation_cursor = row.sequence;
        }
        for row in inferred.rows {
            for id in service.preparation.parents_of(&row.id)? {
                self.publish(service, &id)?;
            }
            self.inference_cursor = row.sequence;
        }
        let (sequence, feed) = if request.topic == "artifact" {
            (self.artifact_sequence, &self.artifact_events)
        } else {
            (self.sequence, &self.events)
        };
        let oldest = feed.front().map_or(sequence + 1, |e| e.sequence);
        let resync = request.epoch != self.epoch
            || request.cursor > sequence
            || request.cursor.saturating_add(1) < oldest;
        let events = if resync {
            vec![]
        } else {
            feed.iter()
                .filter(|e| e.sequence > request.cursor)
                .take(256)
                .cloned()
                .collect::<Vec<_>>()
        };
        let cursor = events.last().map_or(sequence, |e| e.sequence);
        Ok(EventBatch {
            epoch: self.epoch.clone(),
            cursor,
            resync_required: resync,
            events,
        })
    }
    fn publish(&mut self, service: &SeparationService, id: &str) -> Result<(), TaskError> {
        let task = service.snapshot(id)?;
        self.sequence = self.sequence.checked_add(1).ok_or(TaskError::Conflict)?;
        self.events.push_back(ResourceEvent {
            sequence: self.sequence,
            topic: "separation".into(),
            object_id: id.into(),
            revision: task.revision,
            generation: task.generation.to_string(),
        });
        while self.events.len() > 4096 {
            self.events.pop_front();
        }
        // The queue journal is committed after worker manifest publication. Read
        // only that immutable generation; a missing initial manifest is not ready.
        if let Some(key) = task.artifact_key.as_deref().filter(|_| task.generation > 0) {
            let row = service.queue.get_by_artifact(key)?;
            let directory = service
                .worker
                .generation_directory(&row)?
                .join("instrumental");
            match miaobb_native_core::infrastructure::fragmented_media::FragmentManifest::read(
                &directory,
            ) {
                Ok(manifest) => self.publish_artifact(key, &manifest)?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(TaskError::Storage(error.to_string())),
            }
        }
        Ok(())
    }
    fn publish_artifact(
        &mut self,
        key: &str,
        manifest: &miaobb_native_core::infrastructure::fragmented_media::FragmentManifest,
    ) -> Result<(), TaskError> {
        if self
            .artifact_events
            .iter()
            .rev()
            .find(|e| e.object_id == key)
            .is_some_and(|e| e.generation == manifest.generation && e.revision == manifest.revision)
        {
            return Ok(());
        }
        self.artifact_sequence = self
            .artifact_sequence
            .checked_add(1)
            .ok_or(TaskError::Conflict)?;
        self.artifact_events.push_back(ResourceEvent {
            sequence: self.artifact_sequence,
            topic: "artifact".into(),
            object_id: key.into(),
            generation: manifest.generation.clone(),
            revision: manifest.revision,
        });
        while self.artifact_events.len() > 4096 {
            self.artifact_events.pop_front();
        }
        Ok(())
    }
}
