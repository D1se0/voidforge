//! Hot-plug detection by snapshot diffing (portable; the GUI polls it on a timer).
use crate::device::{DeviceInfo, DeviceProvider};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DeviceEvent {
    Added { device: DeviceInfo },
    Removed { id: String, path: String },
    Changed { device: DeviceInfo },
}

pub fn diff(old: &[DeviceInfo], new: &[DeviceInfo]) -> Vec<DeviceEvent> {
    let mut ev = Vec::new();
    for n in new {
        match old.iter().find(|o| o.path == n.path) {
            None => ev.push(DeviceEvent::Added { device: n.clone() }),
            Some(o) if o != n => ev.push(DeviceEvent::Changed { device: n.clone() }),
            _ => {}
        }
    }
    for o in old {
        if !new.iter().any(|n| n.path == o.path) {
            ev.push(DeviceEvent::Removed {
                id: o.id.clone(),
                path: o.path.clone(),
            });
        }
    }
    ev
}

pub struct Watcher<'a> {
    provider: &'a dyn DeviceProvider,
    last: Vec<DeviceInfo>,
}

impl<'a> Watcher<'a> {
    pub fn new(provider: &'a dyn DeviceProvider) -> Result<Self, crate::device::DeviceError> {
        Ok(Watcher {
            last: provider.list()?,
            provider,
        })
    }
    pub fn poll(&mut self) -> Result<Vec<DeviceEvent>, crate::device::DeviceError> {
        let now = self.provider.list()?;
        let ev = diff(&self.last, &now);
        self.last = now;
        Ok(ev)
    }
}
