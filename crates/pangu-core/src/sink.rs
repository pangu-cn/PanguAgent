use crate::{Event, PanguError};
use std::sync::{Arc, Mutex};

pub trait EventSink: Send + Sync {
    fn emit(&self, event: Event) -> Result<(), PanguError>;
}

impl<T: EventSink + ?Sized> EventSink for Arc<T> {
    fn emit(&self, event: Event) -> Result<(), PanguError> {
        (**self).emit(event)
    }
}

#[derive(Default)]
pub struct NullEventSink;
impl EventSink for NullEventSink {
    fn emit(&self, _event: Event) -> Result<(), PanguError> {
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryEventSink {
    events: Mutex<Vec<Event>>,
}
impl MemoryEventSink {
    pub fn events(&self) -> Vec<Event> {
        self.events.lock().map(|v| v.clone()).unwrap_or_default()
    }
}
impl EventSink for MemoryEventSink {
    fn emit(&self, event: Event) -> Result<(), PanguError> {
        self.events
            .lock()
            .map_err(|_| PanguError::Integrity("event sink poisoned".into()))?
            .push(event);
        Ok(())
    }
}
